//! Los iconos de Kaze: dibujados por nosotros, así se ven igual en cualquier sistema.
//!
//! - Iconos de línea (blancos; en modo claro el tema los oscurece): `recursos/iconos.py`
//! - Iconos de las apps de Kaze, a color: `recursos/apps.py`

use gtk::{gdk, glib, prelude::*};

const ICONOS: &[(&str, &[u8])] = &[
    ("abrir", include_bytes!("../recursos/iconos/abrir.png")),
    ("actualizar", include_bytes!("../recursos/iconos/actualizar.png")),
    ("adelante", include_bytes!("../recursos/iconos/adelante.png")),
    ("arriba", include_bytes!("../recursos/iconos/arriba.png")),
    ("atras", include_bytes!("../recursos/iconos/atras.png")),
    ("buscar", include_bytes!("../recursos/iconos/buscar.png")),
    ("carpeta", include_bytes!("../recursos/iconos/carpeta.png")),
    ("carpeta_nueva", include_bytes!("../recursos/iconos/carpeta_nueva.png")),
    ("cerrar", include_bytes!("../recursos/iconos/cerrar.png")),
    ("comprimir", include_bytes!("../recursos/iconos/comprimir.png")),
    ("configuracion", include_bytes!("../recursos/iconos/configuracion.png")),
    ("copiar", include_bytes!("../recursos/iconos/copiar.png")),
    ("copiar_ruta", include_bytes!("../recursos/iconos/copiar_ruta.png")),
    ("cortar", include_bytes!("../recursos/iconos/cortar.png")),
    ("descargas", include_bytes!("../recursos/iconos/descargas.png")),
    ("desmaximizar", include_bytes!("../recursos/iconos/desmaximizar.png")),
    ("disco", include_bytes!("../recursos/iconos/disco.png")),
    ("documento", include_bytes!("../recursos/iconos/documento.png")),
    ("eliminar", include_bytes!("../recursos/iconos/eliminar.png")),
    ("extraer", include_bytes!("../recursos/iconos/extraer.png")),
    ("fondo", include_bytes!("../recursos/iconos/fondo.png")),
    ("info", include_bytes!("../recursos/iconos/info.png")),
    ("inicio", include_bytes!("../recursos/iconos/inicio.png")),
    ("lista", include_bytes!("../recursos/iconos/lista.png")),
    ("maximizar", include_bytes!("../recursos/iconos/maximizar.png")),
    ("minimizar", include_bytes!("../recursos/iconos/minimizar.png")),
    ("musica", include_bytes!("../recursos/iconos/musica.png")),
    ("nuevo", include_bytes!("../recursos/iconos/nuevo.png")),
    ("ojo", include_bytes!("../recursos/iconos/ojo.png")),
    ("ordenar", include_bytes!("../recursos/iconos/ordenar.png")),
    ("pantalla", include_bytes!("../recursos/iconos/pantalla.png")),
    ("pegar", include_bytes!("../recursos/iconos/pegar.png")),
    ("personalizar", include_bytes!("../recursos/iconos/personalizar.png")),
    ("renombrar", include_bytes!("../recursos/iconos/renombrar.png")),
    ("restaurar", include_bytes!("../recursos/iconos/restaurar.png")),
    ("tema", include_bytes!("../recursos/iconos/tema.png")),
    ("terminal", include_bytes!("../recursos/iconos/terminal.png")),
    ("ver", include_bytes!("../recursos/iconos/ver.png")),
    ("videos", include_bytes!("../recursos/iconos/videos.png")),
];

const APPS: &[(&str, &[u8])] = &[
    ("archivos", include_bytes!("../recursos/apps/archivos.png")),
    ("configuracion", include_bytes!("../recursos/apps/configuracion.png")),
];

/// Un icono de línea de Kaze por su nombre (ej. "copiar"). Si no existe, una imagen vacía.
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

/// El icono dentro de una caja: si un botón lleva una imagen suelta, GTK la agranda.
pub fn envuelto(nombre: &str, tamano: i32) -> gtk::Box {
    let caja = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    caja.set_halign(gtk::Align::Center);
    caja.set_valign(gtk::Align::Center);
    caja.append(&imagen(nombre, tamano));
    caja
}

/// El icono a color de una app de Kaze ("archivos", "configuracion").
pub fn textura_app(nombre: &str) -> Option<gdk::Texture> {
    let (_, bytes) = APPS.iter().find(|(n, _)| *n == nombre)?;
    gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes)).ok()
}

pub fn imagen_app(nombre: &str, tamano: i32) -> gtk::Image {
    let imagen = gtk::Image::builder().pixel_size(tamano).build();
    if let Some(textura) = textura_app(nombre) {
        imagen.set_paintable(Some(&textura));
    }
    imagen
}

/// Un botón que solo lleva un icono (con su texto de ayuda).
pub fn boton(nombre: &str, ayuda: &str) -> gtk::Button {
    let boton = gtk::Button::builder().child(&envuelto(nombre, 16)).tooltip_text(ayuda).build();
    boton.add_css_class("kaze-boton-icono");
    boton
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn todos_los_iconos_son_png() {
        for (nombre, bytes) in super::ICONOS.iter().chain(super::APPS) {
            assert!(bytes.starts_with(b"\x89PNG"), "{nombre} no es un PNG");
        }
    }
}
