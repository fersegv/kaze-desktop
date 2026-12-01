//! Capturas de pantalla y copiar imágenes al portapapeles.
//!
//! - Impr Pant: la pantalla entera · Alt+Impr Pant: la ventana activa ·
//!   Windows+Mayús+S: recortar (una zona, una ventana o la pantalla).
//! - El compositor hace la foto de la pantalla (como la ve el usuario, sin el puntero)
//!   con la GPU, la guarda en un PNG temporal y se la pasa a la shell, que la recorta,
//!   la guarda en Imágenes › Capturas de pantalla y avisa con una notificación.
//! - El portapapeles de imágenes lo pone el propio compositor (así funciona aunque
//!   la shell no tenga el teclado), también para las apps X11.

use std::{
    io::Write,
    os::fd::OwnedFd,
    path::PathBuf,
    sync::Arc,
};

use kaze_ipc::{Evento, ModoCaptura, Zona};
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Bind, ExportMem, Offscreen,
            damage::OutputDamageTracker,
            gles::{GlesRenderer, GlesTexture},
        },
    },
    utils::{Rectangle, Transform},
    wayland::selection::{SelectionTarget, data_device::set_data_device_selection},
};

use crate::{
    Kaze,
    render::{KAZE_FONDO, KazeElemento},
    ventana::Ventana,
};

/// Lo que lleva el portapapeles cuando lo pone Kaze.
#[derive(Clone)]
pub enum Seleccion {
    /// Lo copiado en una app X11 (los datos los da su servidor X)
    X11,
    /// Una imagen PNG copiada por Kaze (una captura)
    Imagen(Arc<Vec<u8>>),
}

impl Kaze {
    /// Usa la GPU con el estado de Kaze a mano (la saca un momento de donde esté).
    pub fn con_renderer<R>(&mut self, funcion: impl FnOnce(&mut Kaze, &mut GlesRenderer) -> R) -> Option<R> {
        if let Some(mut backend) = self.backend.take() {
            let resultado = funcion(self, backend.renderer());
            self.backend = Some(backend);
            return Some(resultado);
        }
        if let Some(mut sesion) = self.sesion.take() {
            let resultado = funcion(self, sesion.renderer());
            self.sesion = Some(sesion);
            return Some(resultado);
        }
        None
    }

    /// La pantalla que se captura: donde está el ratón.
    fn salida_captura(&self) -> Option<smithay::output::Output> {
        match self.seat.get_pointer().map(|p| p.current_location()) {
            Some(raton) => self.salida_en(raton),
            None => self.principal(),
        }
    }

    /// Foto de una pantalla tal como se ve (sin el puntero): RGBA, ancho, alto.
    fn foto_pantalla(&mut self, salida: &smithay::output::Output) -> Option<(Vec<u8>, i32, i32)> {
        let salida = salida.clone();
        let modo = salida.current_mode()?;
        let escala = salida.current_scale().fractional_scale();
        let (ancho, alto) = (modo.size.w, modo.size.h);
        self.con_renderer(|kaze, renderer| {
            let elementos: Vec<KazeElemento> = kaze
                .elementos_salida(renderer, &salida)
                .into_iter()
                .filter(|e| !matches!(e, KazeElemento::Cursor(_) | KazeElemento::Repintar(_)))
                .collect();
            let mut textura: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, (ancho, alto).into()).ok()?;
            let mut lienzo = renderer.bind(&mut textura).ok()?;
            let mut pintor = OutputDamageTracker::new((ancho, alto), escala, Transform::Normal);
            pintor.render_output(renderer, &mut lienzo, 0, &elementos, KAZE_FONDO).ok()?;
            let copia = renderer
                .copy_framebuffer(&lienzo, Rectangle::from_size((ancho, alto).into()), Fourcc::Abgr8888)
                .ok()?;
            let bytes = renderer.map_texture(&copia).ok()?.to_vec();
            Some((bytes, ancho, alto))
        })
        .flatten()
    }

    /// Hace una captura y se la pasa a la shell.
    pub fn capturar(&mut self, modo: ModoCaptura) {
        // Con la pantalla bloqueada, nada de capturas
        if self.bloqueo.activo {
            return;
        }
        // Que se vea todo tal cual (sin el selector de Alt+Tab a medias)
        self.atajos.selector = None;
        let Some(salida) = self.salida_captura() else { return };
        self.captura_en = Some(salida.clone());
        let Some((bytes, ancho, alto)) = self.foto_pantalla(&salida) else {
            eprintln!("Kaze: no se pudo hacer la captura de pantalla");
            return;
        };
        let carpeta = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let ruta = carpeta.join("kaze-captura.png");
        if let Err(error) = guardar_png(&ruta, &bytes, ancho as u32, alto as u32) {
            eprintln!("Kaze: no se pudo guardar la captura: {error}");
            return;
        }
        let escala = salida.current_scale().fractional_scale();
        let evento = Evento::Captura {
            ruta: ruta.to_string_lossy().into_owned(),
            modo,
            escala,
            ventanas: self.zonas_ventanas(),
            activa: self.ventana_activa().and_then(|v| self.zona_ventana(&v)),
        };
        self.enviar_evento(&evento);
    }

    /// Dónde está cada ventana visible en la pantalla capturada (con su barra de
    /// título, si se la pone Kaze), de la de arriba a la de abajo.
    fn zonas_ventanas(&self) -> Vec<Zona> {
        self.space.elements().rev().filter(|v| !v.es_suelta()).filter_map(|v| self.zona_ventana(v)).collect()
    }

    fn zona_ventana(&self, ventana: &smithay::desktop::Window) -> Option<Zona> {
        let pantalla = self.space.output_geometry(self.captura_en.as_ref()?)?;
        let posicion = self.space.element_location(ventana)?;
        let tamano = ventana.geometry().size;
        let barra = self.alto_barra(ventana);
        let caja = Rectangle::new(
            posicion - smithay::utils::Point::from((0, barra)),
            tamano + smithay::utils::Size::from((0, barra)),
        )
        .intersection(pantalla)?;
        Some(Zona {
            x: caja.loc.x - pantalla.loc.x,
            y: caja.loc.y - pantalla.loc.y,
            ancho: caja.size.w,
            alto: caja.size.h,
        })
    }

    /// Pone una imagen PNG en el portapapeles (para apps Wayland y X11).
    pub fn copiar_imagen(&mut self, ruta: &str) {
        let Ok(bytes) = std::fs::read(ruta) else {
            eprintln!("Kaze: no se pudo leer la imagen para copiarla: {ruta}");
            return;
        };
        let tipos = vec!["image/png".to_string()];
        set_data_device_selection(&self.display_handle, &self.seat, tipos.clone(), Seleccion::Imagen(Arc::new(bytes)));
        if let Some(xwm) = self.xwm.as_mut()
            && let Err(error) = xwm.new_selection(SelectionTarget::Clipboard, Some(tipos))
        {
            eprintln!("Kaze: no se pudo pasar la imagen al portapapeles de X11: {error}");
        }
    }
}

/// Manda los bytes de una imagen copiada a la app que pega (en otro hilo: una app
/// lenta no debe parar a Kaze).
pub fn enviar_bytes(bytes: Arc<Vec<u8>>, fd: OwnedFd) {
    std::thread::spawn(move || {
        let mut destino = std::fs::File::from(fd);
        let _ = destino.write_all(&bytes);
    });
}

fn guardar_png(ruta: &std::path::Path, rgba: &[u8], ancho: u32, alto: u32) -> Result<(), String> {
    use image::{
        ImageEncoder,
        codecs::png::{CompressionType, FilterType, PngEncoder},
    };
    let archivo = std::fs::File::create(ruta).map_err(|e| e.to_string())?;
    // Compresión rápida: es un archivo de paso, lo importante es que tarde poco
    let codificador =
        PngEncoder::new_with_quality(std::io::BufWriter::new(archivo), CompressionType::Fast, FilterType::Adaptive);
    codificador
        .write_image(rgba, ancho, alto, image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())
}
