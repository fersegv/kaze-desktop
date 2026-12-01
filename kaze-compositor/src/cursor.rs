//! El puntero del ratón.
//!
//! En la sesión real lo pintamos nosotros, con los punteros de Kaze (el tema "Kaze",
//! en /usr/share/icons): la flecha, o lo que pida la app (la "I" para escribir, la
//! mano para enlaces…). Las apps lo piden por su nombre y lo pinta Kaze, así que es
//! el mismo puntero, al mismo tamaño, en todas. Si falta el tema, vale el del
//! sistema; y si tampoco hay, una flecha dibujada aquí mismo.
//! En una ventana (desarrollo), el puntero lo pinta tu escritorio; solo le decimos
//! qué forma poner.

use std::{collections::HashMap, io::Read, sync::Mutex};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                Kind,
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
            },
            gles::GlesRenderer,
        },
    },
    input::pointer::{CursorIcon, CursorImageAttributes, CursorImageStatus},
    output::Output,
    utils::{IsAlive, Logical, Point, Size, Transform},
    wayland::compositor::with_states,
};

use crate::{Kaze, render::KazeElemento};

/// Tamaño del puntero (como en Windows: 24 px a escala 100 %).
const TAMANO: u32 = 24;

/// Una imagen de puntero lista para pintar, y su "punta" (dónde hace clic).
#[derive(Clone)]
struct Imagen {
    buffer: MemoryRenderBuffer,
    punta: Point<f64, Logical>,
}

/// El tema de punteros de Kaze.
pub const TEMA: &str = "Kaze";

/// Deja dicho en el entorno qué punteros y a qué tamaño, para las apps que los
/// cargan ellas mismas (las de X11 y alguna antigua): los mismos que pinta Kaze.
/// Si ya vienen elegidos de fuera, se respetan.
pub fn preparar_entorno() {
    unsafe {
        if std::env::var_os("XCURSOR_THEME").is_none() && xcursor::CursorTheme::load(TEMA).load_icon("default").is_some() {
            std::env::set_var("XCURSOR_THEME", TEMA);
        }
        if std::env::var("XCURSOR_SIZE").ok().and_then(|t| t.parse::<u32>().ok()).is_none() {
            std::env::set_var("XCURSOR_SIZE", TAMANO.to_string());
        }
    }
}

pub struct Cursores {
    /// Dónde buscar cada puntero, por orden: el tema elegido, el de Kaze y el del sistema
    temas: Vec<xcursor::CursorTheme>,
    tamano: u32,
    cargados: HashMap<(String, u32), Option<Imagen>>,
    propia: HashMap<u32, Imagen>,
}

impl Default for Cursores {
    fn default() -> Self {
        let mut nombres = vec![TEMA.to_string(), "default".to_string()];
        if let Ok(elegido) = std::env::var("XCURSOR_THEME")
            && !nombres.contains(&elegido)
        {
            nombres.insert(0, elegido);
        }
        let tamano = std::env::var("XCURSOR_SIZE")
            .ok()
            .and_then(|t| t.parse().ok())
            .unwrap_or(TAMANO);
        Cursores {
            temas: nombres.iter().map(|nombre| xcursor::CursorTheme::load(nombre)).collect(),
            tamano,
            cargados: HashMap::new(),
            propia: HashMap::new(),
        }
    }
}

impl Cursores {
    /// La imagen de un puntero con nombre (ej. "text"), a una escala entera (1, 2…).
    fn con_nombre(&mut self, icono: CursorIcon, escala: u32) -> Imagen {
        let clave = (icono.name().to_string(), escala);
        if !self.cargados.contains_key(&clave) {
            let nombres: Vec<&str> = std::iter::once(icono.name()).chain(icono.alt_names().iter().copied()).collect();
            let imagen = self
                .temas
                .iter()
                .flat_map(|tema| nombres.iter().filter_map(|nombre| tema.load_icon(nombre)))
                .find_map(|ruta| leer_xcursor(&ruta, self.tamano * escala, escala));
            self.cargados.insert(clave.clone(), imagen);
        }
        match self.cargados.get(&clave).cloned().flatten() {
            Some(imagen) => imagen,
            // Si el tema no tiene esa forma, la flecha normal del tema; si tampoco, la nuestra
            None if icono != CursorIcon::Default => self.con_nombre(CursorIcon::Default, escala),
            None => self.propia(escala),
        }
    }

    fn propia(&mut self, escala: u32) -> Imagen {
        self.propia
            .entry(escala)
            .or_insert_with(|| {
                let lado = 32 * escala;
                let pixeles = dibujar_flecha(lado);
                Imagen {
                    buffer: MemoryRenderBuffer::from_slice(
                        &pixeles,
                        Fourcc::Abgr8888,
                        (lado as i32, lado as i32),
                        escala as i32,
                        Transform::Normal,
                        None,
                    ),
                    punta: (1.0, 1.0).into(),
                }
            })
            .clone()
    }
}

impl Cursores {
    /// La flecha para las ventanas X11 (XWayland): píxeles como los da xcursor,
    /// tamaño y punta. Si no hay tema, nuestra flecha.
    pub fn flecha_x11(&mut self) -> (Vec<u8>, Size<u16, Logical>, Point<u16, Logical>) {
        let del_tema = self
            .temas
            .iter()
            .flat_map(|tema| ["default", "left_ptr"].into_iter().filter_map(|nombre| tema.load_icon(nombre)))
            .find_map(|ruta| {
                let datos = std::fs::read(ruta).ok()?;
                let imagenes = xcursor::parser::parse_xcursor(&datos)?;
                let i = imagenes.into_iter().min_by_key(|i| (self.tamano as i32 - i.size as i32).abs())?;
                Some((
                    i.pixels_rgba,
                    Size::from((i.width as u16, i.height as u16)),
                    Point::from((i.xhot as u16, i.yhot as u16)),
                ))
            });
        del_tema.unwrap_or_else(|| {
            // Nuestra flecha está en RGBA; X11 la quiere en BGRA
            let mut pixeles = dibujar_flecha(32);
            for p in pixeles.chunks_exact_mut(4) {
                p.swap(0, 2);
            }
            (pixeles, Size::from((32, 32)), Point::from((1, 1)))
        })
    }
}

/// Lee un archivo de cursor y se queda con la imagen más cercana al tamaño pedido.
/// El puntero siempre ocupa lo mismo en pantalla: si el tema no trae justo ese
/// tamaño, la imagen se pinta a la escala que haga falta.
fn leer_xcursor(ruta: &std::path::Path, tamano: u32, escala: u32) -> Option<Imagen> {
    let mut datos = Vec::new();
    std::fs::File::open(ruta).ok()?.read_to_end(&mut datos).ok()?;
    let imagenes = xcursor::parser::parse_xcursor(&datos)?;
    let imagen = imagenes
        .iter()
        .min_by_key(|i| (tamano as i32 - i.size as i32).abs())?;
    // Cuánto hay que encoger (o estirar) la imagen para que mida lo pedido
    let ajuste = if imagen.size > 0 { tamano as f64 / imagen.size as f64 } else { 1.0 };
    let (ancho, alto) = (
        ((imagen.width as f64 * ajuste).round() as u32).max(1),
        ((imagen.height as f64 * ajuste).round() as u32).max(1),
    );
    let (pixeles, punta_x, punta_y) = if (ancho, alto) == (imagen.width, imagen.height) {
        (imagen.pixels_rgba.clone(), imagen.xhot as f64, imagen.yhot as f64)
    } else {
        let original = image::RgbaImage::from_raw(imagen.width, imagen.height, imagen.pixels_rgba.clone())?;
        let ajustada = image::imageops::resize(&original, ancho, alto, image::imageops::FilterType::Triangle);
        (ajustada.into_raw(), imagen.xhot as f64 * ajuste, imagen.yhot as f64 * ajuste)
    };
    Some(Imagen {
        buffer: MemoryRenderBuffer::from_slice(
            &pixeles,
            Fourcc::Argb8888,
            (ancho as i32, alto as i32),
            escala as i32,
            Transform::Normal,
            None,
        ),
        punta: (punta_x.round() / escala as f64, punta_y.round() / escala as f64).into(),
    })
}

/// Nuestra flecha: blanca con borde negro y bordes suaves. Píxeles RGBA de lado × lado.
pub fn dibujar_flecha(lado: u32) -> Vec<u8> {
    // La forma, en una rejilla de 32 × 32
    const FORMA: [(f64, f64); 7] = [(1.0, 1.0), (1.0, 23.0), (6.5, 18.0), (10.5, 26.5), (14.0, 25.0), (10.2, 16.6), (17.5, 16.6)];
    let dentro = |x: f64, y: f64| -> bool {
        let mut cruces = false;
        let mut anterior = FORMA[FORMA.len() - 1];
        for &(xi, yi) in &FORMA {
            let (xj, yj) = anterior;
            if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                cruces = !cruces;
            }
            anterior = (xi, yi);
        }
        cruces
    };
    let unidad = 32.0 / lado as f64;
    let grosor = 1.3;
    let mut pixeles = vec![0u8; (lado * lado * 4) as usize];
    // 4 × 4 muestras por píxel para que los bordes queden suaves
    for py in 0..lado {
        for px in 0..lado {
            let (mut forma, mut blanco) = (0.0, 0.0);
            for sy in 0..4 {
                for sx in 0..4 {
                    let x = (px as f64 + (sx as f64 + 0.5) / 4.0) * unidad;
                    let y = (py as f64 + (sy as f64 + 0.5) / 4.0) * unidad;
                    if dentro(x, y) {
                        forma += 1.0 / 16.0;
                        let interior = (0..8).all(|k| {
                            let a = k as f64 * std::f64::consts::FRAC_PI_4;
                            dentro(x + grosor * a.cos(), y + grosor * a.sin())
                        });
                        if interior {
                            blanco += 1.0 / 16.0;
                        }
                    }
                }
            }
            let i = ((py * lado + px) * 4) as usize;
            let gris = if forma > 0.0 { (255.0 * blanco / forma) as u8 } else { 0 };
            pixeles[i..i + 4].copy_from_slice(&[gris, gris, gris, (255.0 * forma) as u8]);
        }
    }
    pixeles
}

impl Kaze {
    /// El puntero en esta pantalla (si está en ella).
    pub fn elementos_cursor(&mut self, renderer: &mut GlesRenderer, salida: &Output) -> Vec<KazeElemento> {
        let Some(zona) = self.space.output_geometry(salida) else { return Vec::new() };
        let Some(raton) = self.seat.get_pointer().map(|p| p.current_location()) else {
            return Vec::new();
        };
        if !zona.to_f64().contains(raton) {
            return Vec::new();
        }
        let escala = salida.current_scale().fractional_scale();
        // El píxel de la pantalla al que apunta: siempre uno entero y siempre dentro.
        // (Redondeando hacia arriba, en el borde derecho o en el de abajo la punta
        // caía fuera y el puntero desaparecía.)
        let fisico = (raton - zona.loc.to_f64()).to_physical(escala);
        let limite = salida.current_mode().map(|m| m.size).unwrap_or_default();
        let punta_en: Point<f64, smithay::utils::Physical> = (
            fisico.x.floor().clamp(0.0, (limite.w - 1).max(0) as f64),
            fisico.y.floor().clamp(0.0, (limite.h - 1).max(0) as f64),
        )
            .into();

        // Si la app que había puesto su propio puntero ya no existe, volvemos a la flecha
        if let CursorImageStatus::Surface(superficie) = &self.cursor
            && !superficie.alive()
        {
            self.cursor = CursorImageStatus::default_named();
        }

        match self.cursor.clone() {
            CursorImageStatus::Hidden => Vec::new(),
            CursorImageStatus::Named(icono) => {
                let imagen = self.cursores.con_nombre(icono, escala.ceil() as u32);
                let punta = imagen.punta.to_physical(escala);
                let donde: Point<f64, smithay::utils::Physical> =
                    (punta_en.x - punta.x.round(), punta_en.y - punta.y.round()).into();
                MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    donde,
                    &imagen.buffer,
                    None,
                    None,
                    None,
                    Kind::Cursor,
                )
                .map(|e| vec![KazeElemento::Cursor(e)])
                .unwrap_or_default()
            }
            CursorImageStatus::Surface(superficie) => {
                let punta = with_states(&superficie, |estados| {
                    estados
                        .data_map
                        .get::<Mutex<CursorImageAttributes>>()
                        .map(|a| a.lock().unwrap().hotspot)
                        .unwrap_or_default()
                });
                let punta = punta.to_f64().to_physical(escala);
                let donde: Point<i32, smithay::utils::Physical> =
                    ((punta_en.x - punta.x.round()) as i32, (punta_en.y - punta.y.round()) as i32).into();
                let partes: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = render_elements_from_surface_tree(
                    renderer,
                    &superficie,
                    donde,
                    escala,
                    1.0,
                    Kind::Cursor,
                );
                partes.into_iter().map(KazeElemento::Capa).collect()
            }
        }
    }

    /// Una app pide otra forma de puntero.
    pub fn cambiar_cursor(&mut self, estado: CursorImageStatus) {
        // En una ventana de desarrollo, se lo decimos a tu escritorio
        if let Some(backend) = self.backend.as_ref() {
            let ventana = backend.window();
            match &estado {
                CursorImageStatus::Hidden => ventana.set_cursor_visible(false),
                CursorImageStatus::Named(icono) => {
                    ventana.set_cursor_visible(true);
                    ventana.set_cursor((*icono).into());
                }
                CursorImageStatus::Surface(_) => {
                    ventana.set_cursor_visible(true);
                    ventana.set_cursor(CursorIcon::Default.into());
                }
            }
        }
        self.cursor = estado;
        self.pedir_fotograma();
    }
}

#[cfg(test)]
mod pruebas {
    /// Los punteros de Kaze que van en el repositorio (los dibuja kaze-ui/recursos/cursores.py).
    fn puntero(nombre: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sistema/usr/share/icons/Kaze/cursors").join(nombre)
    }

    #[test]
    fn los_punteros_de_kaze_se_leen_a_su_tamano() {
        for nombre in ["default", "pointer", "text", "wait", "ew-resize", "not-allowed", "grabbing"] {
            // A escala 1 (24) y a escala 2 (48): la imagen mide 4/3 del tamaño nominal
            for (escala, lado) in [(1u32, 32), (2, 64)] {
                let imagen = super::leer_xcursor(&puntero(nombre), 24 * escala, escala).unwrap_or_else(|| panic!("falta {nombre}"));
                let datos = std::fs::read(puntero(nombre)).unwrap();
                let todas = xcursor::parser::parse_xcursor(&datos).unwrap();
                assert!(todas.iter().any(|i| i.size == 24 * escala && i.width == lado), "{nombre} a escala {escala}");
                // La punta, en píxeles lógicos, cae dentro del dibujo (que mide 32 a cualquier escala)
                assert!(imagen.punta.x >= 0.0 && imagen.punta.x < 32.0 && imagen.punta.y >= 0.0 && imagen.punta.y < 32.0);
            }
        }
        // La flecha apunta con su esquina de arriba a la izquierda, y lo mismo a cualquier escala
        let flecha = super::leer_xcursor(&puntero("default"), 24, 1).unwrap();
        let doble = super::leer_xcursor(&puntero("default"), 48, 2).unwrap();
        assert_eq!((flecha.punta.x, flecha.punta.y), (3.0, 2.0));
        assert_eq!((doble.punta.x, doble.punta.y), (3.0, 2.0));
    }

    #[test]
    fn un_tamano_que_el_tema_no_trae_se_ajusta() {
        // A 30 (escala 1,25 redondeada a entero no pasa, pero un XCURSOR_SIZE raro sí)
        let imagen = super::leer_xcursor(&puntero("default"), 30, 1).unwrap();
        assert!((imagen.punta.x - 3.0).abs() <= 1.5 && (imagen.punta.y - 2.0).abs() <= 1.5);
    }

    #[test]
    fn la_flecha_tiene_punta_borde_y_relleno() {
        let lado = 32;
        let pixeles = super::dibujar_flecha(lado);
        let pixel = |x: u32, y: u32| {
            let i = ((y * lado + x) * 4) as usize;
            [pixeles[i], pixeles[i + 1], pixeles[i + 2], pixeles[i + 3]]
        };
        // Fuera de la flecha: transparente
        assert_eq!(pixel(30, 2)[3], 0);
        // Dentro, lejos del borde: blanco y opaco
        assert_eq!(pixel(4, 12), [255, 255, 255, 255]);
        // En el borde izquierdo: oscuro
        assert!(pixel(1, 12)[0] < 128 && pixel(1, 12)[3] > 128);
    }
}
