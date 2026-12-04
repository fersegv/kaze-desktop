//! Dejar que otros programas vean la pantalla: para grabarla (Windows+Alt+R) y
//! para compartirla en una llamada o en directo (Discord, Meet, OBS…).
//!
//! El programa pide una foto de una pantalla y dice dónde la quiere; Kaze pinta
//! esa pantalla aparte, tal como se ve, y le pasa la imagen. Para un vídeo, pide
//! una foto detrás de otra. Dos cuidados para que no se note mientras juegas:
//! como mucho se dan 60 fotos por segundo a cada programa, y si este pide "solo
//! cuando cambie algo", con la pantalla quieta no se hace nada.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Bind, ExportMem, Offscreen,
            damage::OutputDamageTracker,
            element::{Element, Id},
            gles::{GlesRenderer, GlesTexture},
        },
    },
    desktop::layer_map_for_output,
    output::Output,
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_protocols_wlr::screencopy::v1::server::{
            zwlr_screencopy_frame_v1::{self, Flags, ZwlrScreencopyFrameV1},
            zwlr_screencopy_manager_v1::{self, ZwlrScreencopyManagerV1},
        },
        wayland_server::{
            Client, DataInit, DisplayHandle, New, Resource,
            backend::ClientId,
            protocol::{wl_buffer::WlBuffer, wl_shm},
        },
    },
    utils::{Clock, Monotonic, Physical, Point, Rectangle, Size, Transform},
    wayland::{
        Dispatch2, GlobalDispatch2,
        shm::{BufferData, with_buffer_contents_mut},
    },
};

use crate::{
    Kaze,
    render::{KAZE_FONDO, KazeElemento},
};

/// La capa donde la shell enseña los avisos que van saliendo.
const AVISOS: &str = "kaze-avisos";

/// Entre foto y foto para un mismo programa pasa al menos esto (60 por segundo).
const ENTRE_FOTOS: Duration = Duration::from_micros(16_000);
/// El formato "C8" (un byte por píxel, con paleta): ninguna tarjeta gráfica lo
/// ofrece para compartir imágenes.
const SIN_GRAFICA: u32 = u32::from_le_bytes(*b"C8  ");
/// Una cámara que nadie usa en este tiempo se guarda.
const SIN_USAR: Duration = Duration::from_secs(5);

/// El servicio, tal como lo ven los programas.
pub struct Servicio;

/// El anuncio del servicio. Las apps de Flatpak no lo ven: para mirar la
/// pantalla tienen que pedirlo, y entonces Kaze te pregunta.
pub struct Anuncio;

/// Lo que se pidió al crear una foto.
pub struct Foto {
    salida: Option<Output>,
    con_puntero: bool,
    /// El trozo de la pantalla, en píxeles
    zona: Rectangle<i32, Physical>,
    usada: AtomicBool,
}

struct Pendiente {
    foto: ZwlrScreencopyFrameV1,
    destino: WlBuffer,
    /// Solo cuando cambie algo en la pantalla
    con_cambios: bool,
}

/// La "cámara" de un programa sobre una pantalla: se acuerda de lo último que
/// vio para saber si ha cambiado algo y repintar solo eso.
struct Camara {
    cliente: ClientId,
    salida: Output,
    con_puntero: bool,
    textura: GlesTexture,
    pintor: OutputDamageTracker,
    tamano: Size<i32, Physical>,
    ultima: Option<Instant>,
    usada: Instant,
}

#[derive(Default)]
pub struct Compartir {
    camaras: Vec<Camara>,
    pendientes: Vec<Pendiente>,
    /// Ya hay un aviso puesto para volver a mirar las fotos pendientes
    avisado: bool,
    /// El nombre de la pantalla del ratón que se dejó escrito por última vez
    pantalla_escrita: String,
}

pub fn iniciar(dh: &DisplayHandle) {
    dh.create_global::<Kaze, ZwlrScreencopyManagerV1, _>(3, Anuncio);
}

/// ¿Vive este proceso en la caja de una app de Flatpak?
pub fn en_caja(grupo: &str) -> bool {
    grupo.contains("/app-flatpak-")
}

impl GlobalDispatch2<ZwlrScreencopyManagerV1, Kaze> for Anuncio {
    fn can_view(&self, cliente: &Client) -> bool {
        // Se apuntó al conectarse (aquí no se le puede preguntar nada al sistema
        // de ventanas: está ocupado atendiendo a este mismo programa)
        cliente.get_data::<crate::state::ClientState>().and_then(|datos| datos.en_caja.get().copied()) != Some(true)
    }

    fn bind(
        &self,
        _kaze: &mut Kaze,
        _dh: &DisplayHandle,
        _cliente: &Client,
        servicio: New<ZwlrScreencopyManagerV1>,
        datos: &mut DataInit<'_, Kaze>,
    ) {
        datos.init(servicio, Servicio);
    }
}

impl Dispatch2<ZwlrScreencopyManagerV1, Kaze> for Servicio {
    fn request(
        &self,
        _kaze: &mut Kaze,
        _cliente: &Client,
        _servicio: &ZwlrScreencopyManagerV1,
        pedido: zwlr_screencopy_manager_v1::Request,
        _dh: &DisplayHandle,
        datos: &mut DataInit<'_, Kaze>,
    ) {
        use zwlr_screencopy_manager_v1::Request;
        let (foto, con_puntero, salida, trozo) = match pedido {
            Request::CaptureOutput { frame, overlay_cursor, output } => (frame, overlay_cursor, output, None),
            Request::CaptureOutputRegion { frame, overlay_cursor, output, x, y, width, height } => {
                (frame, overlay_cursor, output, Some((x, y, width, height)))
            }
            _ => return,
        };
        let salida = Output::from_resource(&salida);
        let entera = salida
            .as_ref()
            .and_then(|salida| salida.current_mode())
            .map(|modo| Rectangle::from_size(modo.size))
            .unwrap_or_default();
        let zona = match (trozo, &salida) {
            (Some((x, y, ancho, alto)), Some(salida)) => {
                let escala = salida.current_scale().fractional_scale();
                let pedida = Rectangle::new(
                    Point::from(((x as f64 * escala).round() as i32, (y as f64 * escala).round() as i32)),
                    Size::from(((ancho as f64 * escala).round() as i32, (alto as f64 * escala).round() as i32)),
                );
                pedida.intersection(entera).unwrap_or_default()
            }
            _ => entera,
        };
        let valida = salida.is_some() && !zona.is_empty();
        let foto = datos.init(
            foto,
            Foto { salida: salida.filter(|_| valida), con_puntero: con_puntero != 0, zona, usada: AtomicBool::new(false) },
        );
        if !valida {
            foto.failed();
            return;
        }
        foto.buffer(wl_shm::Format::Xbgr8888, zona.size.w as u32, zona.size.h as u32, zona.size.w as u32 * 4);
        if foto.version() >= 3 {
            // Hay programas que no siguen hasta saber también el formato "de tarjeta
            // gráfica". Kaze entrega las fotos por memoria compartida, así que se
            // dice uno que ninguna tarjeta ofrece: con él, todos eligen la memoria.
            foto.linux_dmabuf(SIN_GRAFICA, zona.size.w as u32, zona.size.h as u32);
            foto.buffer_done();
        }
    }
}

impl Dispatch2<ZwlrScreencopyFrameV1, Kaze> for Foto {
    fn request(
        &self,
        kaze: &mut Kaze,
        _cliente: &Client,
        foto: &ZwlrScreencopyFrameV1,
        pedido: zwlr_screencopy_frame_v1::Request,
        _dh: &DisplayHandle,
        _datos: &mut DataInit<'_, Kaze>,
    ) {
        use zwlr_screencopy_frame_v1::Request;
        let (destino, con_cambios) = match pedido {
            Request::Copy { buffer } => (buffer, false),
            Request::CopyWithDamage { buffer } => (buffer, true),
            _ => return,
        };
        if self.usada.swap(true, Ordering::Relaxed) {
            foto.post_error(zwlr_screencopy_frame_v1::Error::AlreadyUsed, "esta foto ya se ha pedido");
            return;
        }
        if self.salida.is_none() {
            foto.failed();
            return;
        }
        kaze.compartir.pendientes.push(Pendiente { foto: foto.clone(), destino, con_cambios });
        kaze.pedir_un_fotograma();
    }

    fn destroyed(&self, kaze: &mut Kaze, _cliente: ClientId, foto: &ZwlrScreencopyFrameV1) {
        kaze.compartir.pendientes.retain(|pendiente| &pendiente.foto != foto);
    }
}

/// ¿Sirve este sitio para dejar la foto? (el formato y el tamaño que se dijeron)
fn destino_valido(datos: &BufferData, zona: Size<i32, Physical>) -> bool {
    datos.format == wl_shm::Format::Xbgr8888
        && datos.width == zona.w
        && datos.height == zona.h
        && datos.stride == zona.w * 4
        && datos.offset >= 0
}

impl Kaze {
    /// ¿Hay algún programa viendo la pantalla ahora mismo?
    pub fn compartiendo(&self) -> bool {
        !self.compartir.camaras.is_empty()
    }

    /// Lo que se hace después de pintar: dar las fotos que estén pedidas.
    pub fn atender_fotos(&mut self) {
        self.compartir.camaras.retain(|camara| camara.usada.elapsed() < SIN_USAR);
        if self.compartir.pendientes.is_empty() {
            return;
        }
        let pendientes = std::mem::take(&mut self.compartir.pendientes);
        let mut espera: Option<Duration> = None;
        let mut siguen = Vec::new();
        for pendiente in pendientes {
            if !pendiente.foto.is_alive() {
                continue;
            }
            match self.dar_foto(&pendiente) {
                Dada::Si => {}
                Dada::Fallo => pendiente.foto.failed(),
                Dada::Luego(cuanto) => {
                    espera = Some(espera.map_or(cuanto, |ya: Duration| ya.min(cuanto)));
                    siguen.push(pendiente);
                }
                Dada::SinCambios => siguen.push(pendiente),
            }
        }
        self.compartir.pendientes.extend(siguen);
        // Las que se han dejado para dentro de un momento (el tope de 60 por segundo)
        if let Some(cuanto) = espera
            && !self.compartir.avisado
        {
            self.compartir.avisado = true;
            let puesto = self.handle.insert_source(Timer::from_duration(cuanto), |_, _, kaze| {
                kaze.compartir.avisado = false;
                kaze.pedir_un_fotograma();
                TimeoutAction::Drop
            });
            if puesto.is_err() {
                self.compartir.avisado = false;
            }
        }
    }

    fn dar_foto(&mut self, pendiente: &Pendiente) -> Dada {
        let Some(datos) = pendiente.foto.data::<Foto>() else { return Dada::Fallo };
        let Some(salida) = datos.salida.clone() else { return Dada::Fallo };
        let Some(cliente) = pendiente.foto.client().map(|cliente| cliente.id()) else { return Dada::Fallo };
        let Some(modo) = salida.current_mode() else { return Dada::Fallo };
        // La pantalla ha cambiado de tamaño desde que se pidió: que la pida otra vez
        if !Rectangle::from_size(modo.size).contains_rect(datos.zona) || self.space.output_geometry(&salida).is_none() {
            return Dada::Fallo;
        }
        // Con la pantalla bloqueada no se enseña nada
        if self.bloqueo.activo {
            return if pendiente.con_cambios { Dada::SinCambios } else { Dada::Fallo };
        }
        let con_puntero = datos.con_puntero;
        let zona = datos.zona;
        let ahora = Instant::now();
        let indice = self
            .compartir
            .camaras
            .iter()
            .position(|c| c.cliente == cliente && c.salida == salida && c.con_puntero == con_puntero);
        if let Some(indice) = indice {
            let camara = &mut self.compartir.camaras[indice];
            camara.usada = ahora;
            if let Some(falta) = camara.ultima.and_then(|ultima| ENTRE_FOTOS.checked_sub(ultima.elapsed())) {
                return Dada::Luego(falta);
            }
        }
        let mut camara = indice.map(|indice| self.compartir.camaras.swap_remove(indice));
        let escala = salida.current_scale().fractional_scale();
        let resultado = self
            .con_renderer(|kaze, renderer| {
                if camara.as_ref().is_some_and(|camara| camara.tamano != modo.size) {
                    camara = None;
                }
                let camara = match &mut camara {
                    Some(camara) => camara,
                    vacia => {
                        let textura: GlesTexture = match renderer.create_buffer(Fourcc::Abgr8888, modo.size.to_logical(1).to_buffer(1, Transform::Normal)) {
                            Ok(textura) => textura,
                            Err(error) => {
                                eprintln!("Kaze: no se pudo preparar la grabación de la pantalla: {error:?}");
                                return Dada::Fallo;
                            }
                        };
                        vacia.insert(Camara {
                            cliente,
                            salida: salida.clone(),
                            con_puntero,
                            textura,
                            pintor: OutputDamageTracker::new(modo.size, escala, Transform::Normal),
                            tamano: modo.size,
                            ultima: None,
                            usada: ahora,
                        })
                    }
                };
                kaze.pintar_camara(renderer, camara, pendiente, zona)
            })
            .unwrap_or(Dada::Fallo);
        if let Some(mut camara) = camara {
            if matches!(resultado, Dada::Si) {
                camara.ultima = Some(ahora);
            }
            self.compartir.camaras.push(camara);
        }
        resultado
    }

    fn pintar_camara(
        &mut self,
        renderer: &mut GlesRenderer,
        camara: &mut Camara,
        pendiente: &Pendiente,
        zona: Rectangle<i32, Physical>,
    ) -> Dada {
        // Los avisos no salen en lo que se graba o se comparte: son para ti
        let avisos: Vec<Id> = layer_map_for_output(&camara.salida)
            .layers()
            .filter(|capa| capa.namespace() == AVISOS)
            .map(|capa| Id::from_wayland_resource(capa.wl_surface()))
            .collect();
        let elementos: Vec<KazeElemento> = self
            .elementos_salida(renderer, &camara.salida)
            .into_iter()
            .filter(|elemento| match elemento {
                KazeElemento::Repintar(_) => false,
                KazeElemento::Cursor(_) => camara.con_puntero,
                KazeElemento::Capa(_) => !avisos.contains(elemento.id()),
                _ => true,
            })
            .collect();
        let primera = camara.ultima.is_none();
        let Ok(mut lienzo) = renderer.bind(&mut camara.textura) else { return Dada::Fallo };
        let edad = if primera { 0 } else { 1 };
        let cambios = match camara.pintor.render_output(renderer, &mut lienzo, edad, &elementos, KAZE_FONDO) {
            Ok(pintado) => pintado.damage.cloned(),
            Err(error) => {
                eprintln!("Kaze: no se pudo pintar la pantalla para grabarla: {error:?}");
                return Dada::Fallo;
            }
        };
        if pendiente.con_cambios && !primera && cambios.is_none() {
            return Dada::SinCambios;
        }
        let Ok(copia) = renderer.copy_framebuffer(&lienzo, zona.to_logical(1).to_buffer(1, Transform::Normal, &zona.size.to_logical(1)), Fourcc::Abgr8888)
        else {
            return Dada::Fallo;
        };
        let Ok(bytes) = renderer.map_texture(&copia) else { return Dada::Fallo };
        let escrita = with_buffer_contents_mut(&pendiente.destino, |puntero, largo, datos| {
            let hacen_falta = (zona.size.w * zona.size.h * 4) as usize;
            if !destino_valido(&datos, zona.size) || datos.offset as usize + hacen_falta > largo || bytes.len() < hacen_falta {
                return false;
            }
            // SAFETY: Smithay garantiza `largo` bytes escribibles en `puntero`, y se ha
            // comprobado que la foto cabe entera a partir de `offset`.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), puntero.add(datos.offset as usize), hacen_falta) };
            true
        });
        match escrita {
            Ok(true) => {}
            Ok(false) => {
                pendiente.foto.post_error(zwlr_screencopy_frame_v1::Error::InvalidBuffer, "el sitio para la foto no es como se pidió");
                return Dada::Si;
            }
            Err(_) => return Dada::Fallo,
        }
        pendiente.foto.flags(Flags::empty());
        if pendiente.con_cambios {
            // Qué trozo ha cambiado desde la foto anterior (todo, si es la primera)
            let cambiado = cambios
                .filter(|_| !primera)
                .and_then(|cambios| {
                    cambios
                        .iter()
                        .filter_map(|trozo| trozo.intersection(zona))
                        .reduce(|junto, trozo| junto.merge(trozo))
                })
                .map(|trozo| Rectangle::new(trozo.loc - zona.loc, trozo.size))
                .unwrap_or_else(|| Rectangle::from_size(zona.size));
            pendiente.foto.damage(cambiado.loc.x as u32, cambiado.loc.y as u32, cambiado.size.w as u32, cambiado.size.h as u32);
        }
        // La hora, del reloj del sistema que no salta (el mismo que usan los
        // programas para casar el vídeo con el sonido): con otra, quien graba con
        // sonido descarta todas las imágenes y el vídeo sale en negro
        let reloj: Duration = Clock::<Monotonic>::new().now().into();
        let segundos = reloj.as_secs();
        pendiente.foto.ready((segundos >> 32) as u32, segundos as u32, reloj.subsec_nanos());
        Dada::Si
    }

    /// Windows+Alt+R: le dice a la shell que empiece a grabar la pantalla del
    /// ratón, o que pare (ella lleva la cuenta y guarda el vídeo).
    pub fn grabar(&mut self) {
        if self.bloqueo.activo {
            return;
        }
        let raton = self.seat.get_pointer().map(|puntero| puntero.current_location()).unwrap_or_default();
        let Some(salida) = self.salida_en(raton) else { return };
        self.enviar_evento(&kaze_ipc::Evento::Grabar { pantalla: salida.name() });
    }

    /// Deja escrito en qué pantalla está el ratón: es la que se comparte cuando
    /// una app pide compartir la pantalla.
    pub fn apuntar_pantalla_del_raton(&mut self) {
        let Some(raton) = self.seat.get_pointer().map(|puntero| puntero.current_location()) else { return };
        let Some(nombre) = self.salida_en(raton).map(|salida| salida.name()) else { return };
        if nombre == self.compartir.pantalla_escrita {
            return;
        }
        let Some(carpeta) = std::env::var_os("XDG_RUNTIME_DIR") else { return };
        if std::fs::write(std::path::Path::new(&carpeta).join("kaze-pantalla"), format!("{nombre}\n")).is_ok() {
            self.compartir.pantalla_escrita = nombre;
        }
    }
}

enum Dada {
    Si,
    Fallo,
    /// Aún no toca: dentro de este rato
    Luego(Duration),
    /// No ha cambiado nada: cuando cambie
    SinCambios,
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_apps_en_caja_no_ven_el_servicio() {
        assert!(en_caja("0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-flatpak-com.discordapp.Discord-4242.scope\n"));
        assert!(!en_caja("0::/user.slice/user-1000.slice/session-2.scope\n"));
        assert!(!en_caja("0::/user.slice/user-1000.slice/user@1000.service/session.slice/xdg-desktop-portal-wlr.service\n"));
    }

    #[test]
    fn el_sitio_para_la_foto_tiene_que_ser_como_se_pidio() {
        let bueno = BufferData { offset: 0, width: 1920, height: 1080, stride: 7680, format: wl_shm::Format::Xbgr8888 };
        let zona = Size::from((1920, 1080));
        assert!(destino_valido(&bueno, zona));
        assert!(!destino_valido(&BufferData { format: wl_shm::Format::Argb8888, ..bueno }, zona));
        assert!(!destino_valido(&BufferData { width: 1280, ..bueno }, zona));
        assert!(!destino_valido(&BufferData { stride: 7684, ..bueno }, zona));
        assert!(!destino_valido(&BufferData { offset: -4, ..bueno }, zona));
    }
}
