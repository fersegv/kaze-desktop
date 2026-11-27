//! Fondo de pantalla de Kaze.
//!
//! La imagen viene metida dentro del propio programa (así siempre hay fondo),
//! pero se puede usar otra con la variable KAZE_FONDO_IMAGEN=/ruta/a/imagen.png

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            ImportMem,
            element::{Kind, texture::{TextureBuffer, TextureRenderElement}},
            gles::{GlesRenderer, GlesTexture},
        },
    },
    utils::{Logical, Physical, Rectangle, Size, Transform},
};

/// El fondo de Kaze: montañas en la noche con la luna.
const FONDO_KAZE: &[u8] = include_bytes!("../recursos/fondo.png");

pub struct Fondo {
    imagen: TextureBuffer<GlesTexture>,
    tamano: Size<i32, Logical>,
}

impl Fondo {
    /// Carga la imagen y la sube a la GPU.
    pub fn cargar(renderer: &mut GlesRenderer) -> Option<Self> {
        let bytes = match std::env::var("KAZE_FONDO_IMAGEN") {
            Ok(ruta) => std::fs::read(&ruta)
                .map_err(|error| eprintln!("Kaze: no se pudo leer {ruta}: {error}"))
                .ok()?,
            Err(_) => FONDO_KAZE.to_vec(),
        };
        let (pixeles, ancho, alto) = decodificar_png(&bytes)?;

        let textura = renderer
            .import_memory(&pixeles, Fourcc::Abgr8888, (ancho, alto).into(), false)
            .map_err(|error| eprintln!("Kaze: no se pudo subir el fondo a la GPU: {error:?}"))
            .ok()?;
        let entera = Rectangle::from_size((ancho, alto).into());
        let imagen = TextureBuffer::from_texture(renderer, textura, 1, Transform::Normal, Some(vec![entera]));
        Some(Fondo {
            imagen,
            tamano: (ancho, alto).into(),
        })
    }

    /// El fondo recortado para cubrir toda la pantalla sin deformarse
    /// (como "rellenar" en los ajustes de fondo de Windows).
    pub fn elemento(&self, pantalla: Size<i32, Physical>, escala: f64) -> TextureRenderElement<GlesTexture> {
        let pantalla_logica = pantalla.to_f64().to_logical(escala);
        let (imagen_ancho, imagen_alto) = (self.tamano.w as f64, self.tamano.h as f64);

        // Cuánto hay que agrandar/encoger la imagen para que cubra la pantalla
        let ampliacion = (pantalla_logica.w / imagen_ancho).max(pantalla_logica.h / imagen_alto);
        let visible_ancho = pantalla_logica.w / ampliacion;
        let visible_alto = pantalla_logica.h / ampliacion;
        // Nos quedamos con el centro de la imagen
        let recorte = Rectangle::<f64, Logical>::new(
            ((imagen_ancho - visible_ancho) / 2.0, (imagen_alto - visible_alto) / 2.0).into(),
            (visible_ancho, visible_alto).into(),
        );

        TextureRenderElement::from_texture_buffer(
            (0.0, 0.0),
            &self.imagen,
            None,
            Some(recorte),
            Some(pantalla_logica.to_i32_round()),
            Kind::Unspecified,
        )
    }
}

/// Convierte un PNG en píxeles RGBA (rojo, verde, azul, opacidad).
fn decodificar_png(bytes: &[u8]) -> Option<(Vec<u8>, i32, i32)> {
    let decodificador = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut lector = decodificador
        .read_info()
        .map_err(|error| eprintln!("Kaze: el fondo no es un PNG válido: {error}"))
        .ok()?;
    let mut datos = vec![0; lector.output_buffer_size()?];
    let info = lector.next_frame(&mut datos).ok()?;
    datos.truncate(info.buffer_size());

    if info.bit_depth != png::BitDepth::Eight {
        eprintln!("Kaze: el fondo tiene que ser un PNG de 8 bits por canal");
        return None;
    }
    let rgba = match info.color_type {
        png::ColorType::Rgba => datos,
        png::ColorType::Rgb => datos
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => datos.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => datos
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Indexed => {
            eprintln!("Kaze: el fondo no puede ser un PNG con paleta");
            return None;
        }
    };
    Some((rgba, info.width as i32, info.height as i32))
}
