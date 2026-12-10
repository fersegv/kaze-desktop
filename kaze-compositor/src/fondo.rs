//! Fondo de pantalla de Kaze: una imagen o un color liso.
//!
//! - Viene de serie con el fondo de Kaze (metido dentro del propio programa).
//! - Se cambia en caliente desde Personalizar (la shell nos manda `CambiarFondo`),
//!   con un fundido suave entre el fondo viejo y el nuevo.
//! - Lo elegido se guarda en `~/.config/kaze/fondo.json` para la próxima vez.
//! - Las imágenes se leen en otro hilo, así cambiar de fondo nunca congela la pantalla.
//! - La variable KAZE_FONDO_IMAGEN=/ruta/a/imagen fuerza una imagen (para pruebas).

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use kaze_ipc::Fondo as Eleccion;
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            ImportMem,
            element::{
                Kind,
                texture::{TextureBuffer, TextureRenderElement},
            },
            gles::{GlesRenderer, GlesTexture},
        },
    },
    reexports::calloop::{
        EventLoop,
        channel::{Event as EventoCanal, Sender, channel},
    },
    utils::{Logical, Physical, Rectangle, Size, Transform},
};

use crate::{Kaze, render::KazeElemento};

/// El fondo de Kaze que viene de serie (oscuro y claro).
const FONDO_KAZE: &[u8] = include_bytes!("../recursos/fondo.png");
const FONDO_KAZE_CLARO: &[u8] = include_bytes!("../recursos/fondo-claro.png");
/// Lo que dura el fundido al cambiar de fondo.
const TIEMPO_FUNDIDO: Duration = Duration::from_millis(400);
/// Las imágenes más grandes se reducen al cargarlas: basta con que cubran una pantalla 4K.
const CUBRIR: (f64, f64) = (3840.0, 2160.0);
/// Lado máximo de una imagen en la GPU.
const LADO_MAXIMO: f64 = 8192.0;

/// Una imagen ya leída (en otro hilo), lista para subir a la GPU.
pub struct Decodificada {
    pixeles: Vec<u8>,
    ancho: i32,
    alto: i32,
}

/// Lo que llega del hilo que lee imágenes: número de pedido, qué era,
/// si hay que guardarlo y el resultado.
type Carga = (u64, Eleccion, bool, Result<Decodificada, String>);

/// Lo que se pinta de fondo.
enum Capa {
    Imagen {
        textura: TextureBuffer<GlesTexture>,
        tamano: Size<i32, Logical>,
    },
    /// Rojo, verde y azul de 0.0 a 1.0
    Color([f32; 3]),
}

/// Un fondo nuevo esperando al siguiente fotograma para entrar.
enum Pendiente {
    Imagen(Decodificada),
    Color([f32; 3]),
}

#[derive(Default)]
pub struct Fondos {
    /// Lo que se ve ahora y desde cuándo (para el fundido)
    actual: Option<(Capa, Instant)>,
    /// Lo que había antes: se ve debajo mientras dura el fundido
    anterior: Option<Capa>,
    pendiente: Option<Pendiente>,
    /// El fondo elegido (es lo que se le cuenta a la shell)
    pub eleccion: Eleccion,
    /// Número del último cambio pedido: si llegan cargas viejas, se ignoran
    pedido: u64,
    emisor: Option<Sender<Carga>>,
}

impl Kaze {
    /// Prepara el hilo de carga de imágenes y pone el fondo guardado (o el de Kaze).
    pub fn iniciar_fondos(&mut self, event_loop: &mut EventLoop<Kaze>) {
        let (emisor, receptor) = channel::<Carga>();
        let _ = event_loop.handle().insert_source(receptor, |evento, _, kaze| {
            if let EventoCanal::Msg((pedido, eleccion, guardar, resultado)) = evento {
                kaze.fondo_cargado(pedido, eleccion, guardar, resultado);
            }
        });
        self.fondos.emisor = Some(emisor);

        let inicial = match std::env::var("KAZE_FONDO_IMAGEN") {
            Ok(ruta) => Eleccion::Imagen { ruta },
            Err(_) => leer_guardado().unwrap_or_default(),
        };
        self.poner_fondo(inicial, false);
    }

    /// Cambia el fondo. Con `guardar`, se recuerda para la próxima vez.
    pub fn poner_fondo(&mut self, eleccion: Eleccion, guardar: bool) {
        self.fondos.pedido += 1;
        let pedido = self.fondos.pedido;
        if let Eleccion::Color { rojo, verde, azul } = eleccion {
            let color = [rojo, verde, azul].map(|c| c as f32 / 255.0);
            self.fondos.pendiente = Some(Pendiente::Color(color));
            self.fondos.eleccion = eleccion.clone();
            if guardar {
                guardar_eleccion(&eleccion);
            }
            return;
        }
        let Some(emisor) = self.fondos.emisor.clone() else { return };
        let tema = self.tema;
        std::thread::spawn(move || {
            let resultado = decodificar(&eleccion, tema);
            let _ = emisor.send((pedido, eleccion, guardar, resultado));
        });
    }

    /// Ha terminado de leerse una imagen en el otro hilo.
    fn fondo_cargado(
        &mut self,
        pedido: u64,
        eleccion: Eleccion,
        guardar: bool,
        resultado: Result<Decodificada, String>,
    ) {
        self.pedir_fotograma();
        if pedido != self.fondos.pedido {
            return; // Mientras se leía, se pidió otro fondo
        }
        match resultado {
            Ok(imagen) => {
                self.fondos.pendiente = Some(Pendiente::Imagen(imagen));
                if guardar {
                    guardar_eleccion(&eleccion);
                }
                self.fondos.eleccion = eleccion;
            }
            Err(error) => {
                eprintln!("Kaze: no se pudo poner el fondo: {error}");
                // Si no había ningún fondo todavía (el guardado ya no existe), el de Kaze
                if self.fondos.actual.is_none() && eleccion != Eleccion::Kaze {
                    self.poner_fondo(Eleccion::Kaze, false);
                }
            }
        }
    }

    /// El fondo para este fotograma, de delante hacia atrás (el nuevo encima del viejo).
    pub fn elementos_fondo(
        &mut self,
        renderer: &mut GlesRenderer,
        pantalla: Size<i32, Physical>,
        escala: f64,
    ) -> Vec<KazeElemento> {
        // ¿Ha llegado un fondo nuevo? Entra y el que había pasa a estar debajo
        if let Some(pendiente) = self.fondos.pendiente.take()
            && let Some(capa) = subir(renderer, pendiente)
        {
            self.fondos.anterior = self.fondos.actual.take().map(|(capa, _)| capa);
            self.fondos.actual = Some((capa, Instant::now()));
        }

        let pantalla_logica = pantalla.to_f64().to_logical(escala);
        let mut elementos = Vec::new();
        let Some((_, desde)) = &self.fondos.actual else { return elementos };
        let mut t = (desde.elapsed().as_secs_f64() / TIEMPO_FUNDIDO.as_secs_f64()).min(1.0);
        if self.efectos.elegido.estilo == kaze_ipc::Estilo::SinEfectos {
            t = 1.0;
        }
        // Suave al principio y al final
        let opacidad = (t * t * (3.0 - 2.0 * t)) as f32;
        if t >= 1.0 {
            self.fondos.anterior = None;
        }

        let forma = self.asegurar_forma(renderer);
        let pintar = |capa: &Capa, opacidad: f32| match capa {
            Capa::Imagen { textura, tamano } => Some(KazeElemento::Fondo(imagen_que_cubre(
                textura,
                *tamano,
                pantalla_logica,
                opacidad,
            ))),
            Capa::Color([r, g, b]) => forma.as_ref().map(|forma| {
                let zona = Rectangle::from_size(pantalla_logica.to_i32_ceil());
                // El shader quiere el color ya multiplicado por la opacidad
                let color = [r * opacidad, g * opacidad, b * opacidad, opacidad];
                KazeElemento::Forma(crate::atajos::rectangulo_redondeado(forma, zona, color, 0.0))
            }),
        };
        if let Some((capa, _)) = &self.fondos.actual {
            elementos.extend(pintar(capa, opacidad));
        }
        if let Some(capa) = &self.fondos.anterior {
            elementos.extend(pintar(capa, 1.0));
        }
        elementos
    }
}

/// Sube un fondo nuevo a la GPU.
fn subir(renderer: &mut GlesRenderer, pendiente: Pendiente) -> Option<Capa> {
    match pendiente {
        Pendiente::Color(color) => Some(Capa::Color(color)),
        Pendiente::Imagen(imagen) => {
            let textura = renderer
                .import_memory(&imagen.pixeles, Fourcc::Abgr8888, (imagen.ancho, imagen.alto).into(), false)
                .map_err(|error| eprintln!("Kaze: no se pudo subir el fondo a la GPU: {error:?}"))
                .ok()?;
            let entera = Rectangle::from_size((imagen.ancho, imagen.alto).into());
            let textura = TextureBuffer::from_texture(renderer, textura, 1, Transform::Normal, Some(vec![entera]));
            Some(Capa::Imagen {
                textura,
                tamano: (imagen.ancho, imagen.alto).into(),
            })
        }
    }
}

/// La imagen recortada para cubrir toda la pantalla sin deformarse
/// (como "rellenar" en los ajustes de fondo de Windows).
fn imagen_que_cubre(
    textura: &TextureBuffer<GlesTexture>,
    tamano: Size<i32, Logical>,
    pantalla: Size<f64, Logical>,
    opacidad: f32,
) -> TextureRenderElement<GlesTexture> {
    let (imagen_ancho, imagen_alto) = (tamano.w as f64, tamano.h as f64);
    // Cuánto hay que agrandar/encoger la imagen para que cubra la pantalla
    let ampliacion = (pantalla.w / imagen_ancho).max(pantalla.h / imagen_alto);
    let visible_ancho = pantalla.w / ampliacion;
    let visible_alto = pantalla.h / ampliacion;
    // Nos quedamos con el centro de la imagen
    let recorte = Rectangle::<f64, Logical>::new(
        ((imagen_ancho - visible_ancho) / 2.0, (imagen_alto - visible_alto) / 2.0).into(),
        (visible_ancho, visible_alto).into(),
    );
    TextureRenderElement::from_texture_buffer(
        (0.0, 0.0),
        textura,
        Some(opacidad),
        Some(recorte),
        Some(pantalla.to_i32_round()),
        Kind::Unspecified,
    )
}

/// Lee una imagen (PNG, JPG o WebP) y la deja en píxeles RGBA. Se llama en otro hilo.
fn decodificar(eleccion: &Eleccion, tema: kaze_ipc::Tema) -> Result<Decodificada, String> {
    let imagen = match eleccion {
        Eleccion::Kaze => image::load_from_memory(match tema {
            kaze_ipc::Tema::Oscuro => FONDO_KAZE,
            kaze_ipc::Tema::Claro => FONDO_KAZE_CLARO,
        }),
        Eleccion::Imagen { ruta } => image::ImageReader::open(ruta)
            .map_err(|error| format!("{ruta}: {error}"))?
            .with_guessed_format()
            .map_err(|error| format!("{ruta}: {error}"))?
            .decode(),
        Eleccion::Color { .. } => return Err("un color no es una imagen".into()),
    }
    .map_err(|error| error.to_string())?;

    // Si es enorme, la reducimos: más píxeles que la pantalla no se ven y gastan memoria
    let (ancho, alto) = (imagen.width() as f64, imagen.height() as f64);
    let factor = (CUBRIR.0 / ancho)
        .max(CUBRIR.1 / alto)
        .min(LADO_MAXIMO / ancho.max(alto))
        .min(1.0);
    let imagen = if factor < 1.0 {
        imagen.resize_exact(
            (ancho * factor).round() as u32,
            (alto * factor).round() as u32,
            image::imageops::FilterType::Triangle,
        )
    } else {
        imagen
    };
    let rgba = imagen.to_rgba8();
    Ok(Decodificada {
        ancho: rgba.width() as i32,
        alto: rgba.height() as i32,
        pixeles: rgba.into_raw(),
    })
}

impl Kaze {
    /// Cambio entre claro y oscuro: si el fondo es el de Kaze, se pasa a su versión.
    pub fn cambiar_tema(&mut self, tema: kaze_ipc::Tema) {
        self.pedir_fotograma();
        if tema == self.tema {
            return;
        }
        self.tema = tema;
        if self.fondos.eleccion == Eleccion::Kaze {
            self.poner_fondo(Eleccion::Kaze, false);
        }
    }
}

pub fn carpeta_config() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|casa| PathBuf::from(casa).join(".config")))?;
    Some(config.join("kaze"))
}

/// El tema guardado por Personalizar (en `~/.config/kaze/apariencia.json`).
pub fn tema_guardado() -> kaze_ipc::Tema {
    carpeta_config()
        .and_then(|c| std::fs::read_to_string(c.join("apariencia.json")).ok())
        .and_then(|texto| serde_json::from_str::<kaze_ipc::Apariencia>(&texto).ok())
        .map(|a| a.tema)
        .unwrap_or_default()
}

/// Dónde se guarda el fondo elegido.
fn archivo_guardado() -> Option<PathBuf> {
    Some(carpeta_config()?.join("fondo.json"))
}

fn leer_guardado() -> Option<Eleccion> {
    let texto = std::fs::read_to_string(archivo_guardado()?).ok()?;
    serde_json::from_str(&texto).ok()
}

fn guardar_eleccion(eleccion: &Eleccion) {
    let Some(archivo) = archivo_guardado() else { return };
    if let Some(carpeta) = archivo.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    if let Ok(texto) = serde_json::to_string_pretty(eleccion)
        && let Err(error) = std::fs::write(&archivo, texto)
    {
        eprintln!("Kaze: no se pudo guardar el fondo en {}: {error}", archivo.display());
    }
}
