//! Los iconos de Kaze para menús y ajustes: dibujados por nosotros (líneas finas,
//! blancos), así se ven igual en cualquier sistema, tenga el tema de iconos que tenga.
//! Los originales se generan con el script `iconos.py` de la carpeta `recursos`.

use gtk::{gdk, glib, prelude::*};

const ICONOS: &[(&str, &[u8])] = &[
    ("abrir", include_bytes!("../recursos/iconos/abrir.png")),
    ("actualizar", include_bytes!("../recursos/iconos/actualizar.png")),
    ("carpeta", include_bytes!("../recursos/iconos/carpeta.png")),
    ("carpeta_nueva", include_bytes!("../recursos/iconos/carpeta_nueva.png")),
    ("copiar", include_bytes!("../recursos/iconos/copiar.png")),
    ("copiar_ruta", include_bytes!("../recursos/iconos/copiar_ruta.png")),
    ("cortar", include_bytes!("../recursos/iconos/cortar.png")),
    ("documento", include_bytes!("../recursos/iconos/documento.png")),
    ("eliminar", include_bytes!("../recursos/iconos/eliminar.png")),
    ("fondo", include_bytes!("../recursos/iconos/fondo.png")),
    ("nuevo", include_bytes!("../recursos/iconos/nuevo.png")),
    ("ordenar", include_bytes!("../recursos/iconos/ordenar.png")),
    ("pantalla", include_bytes!("../recursos/iconos/pantalla.png")),
    ("pegar", include_bytes!("../recursos/iconos/pegar.png")),
    ("personalizar", include_bytes!("../recursos/iconos/personalizar.png")),
    ("renombrar", include_bytes!("../recursos/iconos/renombrar.png")),
    ("terminal", include_bytes!("../recursos/iconos/terminal.png")),
    ("ver", include_bytes!("../recursos/iconos/ver.png")),
];

/// Un icono de Kaze por su nombre (ej. "copiar"). Si no existe, una imagen vacía del mismo tamaño.
pub fn imagen(nombre: &str, tamano: i32) -> gtk::Image {
    let imagen = gtk::Image::builder().pixel_size(tamano).build();
    imagen.add_css_class("icono-kaze");
    if let Some((_, bytes)) = ICONOS.iter().find(|(n, _)| *n == nombre)
        && let Ok(textura) = gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes))
    {
        imagen.set_paintable(Some(&textura));
    }
    imagen
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn todos_los_iconos_son_png() {
        for (nombre, bytes) in super::ICONOS {
            assert!(bytes.starts_with(b"\x89PNG"), "{nombre} no es un PNG");
        }
    }
}
