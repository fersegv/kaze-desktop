//! Los iconos de Kaze: dibujados por nosotros, así se ven igual en cualquier sistema.
//!
//! - Iconos de línea (blancos; en modo claro el tema los oscurece): `recursos/iconos.py`
//! - Iconos de las apps de Kaze, a color: `recursos/apps.py`

use gtk::{gdk, glib, prelude::*};

const ICONOS: &[(&str, &[u8])] = &[
    ("abrir", include_bytes!("../recursos/iconos/abrir.png")),
    ("actualizar", include_bytes!("../recursos/iconos/actualizar.png")),
    ("adelante", include_bytes!("../recursos/iconos/adelante.png")),
    ("anterior", include_bytes!("../recursos/iconos/anterior.png")),
    ("apagar", include_bytes!("../recursos/iconos/apagar.png")),
    ("arriba", include_bytes!("../recursos/iconos/arriba.png")),
    ("atras", include_bytes!("../recursos/iconos/atras.png")),
    ("auriculares", include_bytes!("../recursos/iconos/auriculares.png")),
    ("avion", include_bytes!("../recursos/iconos/avion.png")),
    ("barra_tareas", include_bytes!("../recursos/iconos/barra_tareas.png")),
    ("bateria_0", include_bytes!("../recursos/iconos/bateria_0.png")),
    ("bateria_1", include_bytes!("../recursos/iconos/bateria_1.png")),
    ("bateria_2", include_bytes!("../recursos/iconos/bateria_2.png")),
    ("bateria_3", include_bytes!("../recursos/iconos/bateria_3.png")),
    ("bateria_4", include_bytes!("../recursos/iconos/bateria_4.png")),
    ("bateria_cargando", include_bytes!("../recursos/iconos/bateria_cargando.png")),
    ("bluetooth", include_bytes!("../recursos/iconos/bluetooth.png")),
    ("bolsa", include_bytes!("../recursos/iconos/bolsa.png")),
    ("brillo", include_bytes!("../recursos/iconos/brillo.png")),
    ("buscar", include_bytes!("../recursos/iconos/buscar.png")),
    ("calendario", include_bytes!("../recursos/iconos/calendario.png")),
    ("campana", include_bytes!("../recursos/iconos/campana.png")),
    ("campana_no", include_bytes!("../recursos/iconos/campana_no.png")),
    ("candado", include_bytes!("../recursos/iconos/candado.png")),
    ("carpeta", include_bytes!("../recursos/iconos/carpeta.png")),
    ("carpeta_nueva", include_bytes!("../recursos/iconos/carpeta_nueva.png")),
    ("cerrar", include_bytes!("../recursos/iconos/cerrar.png")),
    ("cerrar_sesion", include_bytes!("../recursos/iconos/cerrar_sesion.png")),
    ("chevron", include_bytes!("../recursos/iconos/chevron.png")),
    ("chip", include_bytes!("../recursos/iconos/chip.png")),
    ("cohete", include_bytes!("../recursos/iconos/cohete.png")),
    ("comprimir", include_bytes!("../recursos/iconos/comprimir.png")),
    ("configuracion", include_bytes!("../recursos/iconos/configuracion.png")),
    ("copiar", include_bytes!("../recursos/iconos/copiar.png")),
    ("copiar_ruta", include_bytes!("../recursos/iconos/copiar_ruta.png")),
    ("cortar", include_bytes!("../recursos/iconos/cortar.png")),
    ("descargas", include_bytes!("../recursos/iconos/descargas.png")),
    ("desmaximizar", include_bytes!("../recursos/iconos/desmaximizar.png")),
    ("desfijar", include_bytes!("../recursos/iconos/desfijar.png")),
    ("disco", include_bytes!("../recursos/iconos/disco.png")),
    ("documento", include_bytes!("../recursos/iconos/documento.png")),
    ("eliminar", include_bytes!("../recursos/iconos/eliminar.png")),
    ("enchufe", include_bytes!("../recursos/iconos/enchufe.png")),
    ("escudo", include_bytes!("../recursos/iconos/escudo.png")),
    ("ethernet", include_bytes!("../recursos/iconos/ethernet.png")),
    ("expulsar", include_bytes!("../recursos/iconos/expulsar.png")),
    ("extraer", include_bytes!("../recursos/iconos/extraer.png")),
    ("fijar", include_bytes!("../recursos/iconos/fijar.png")),
    ("fondo", include_bytes!("../recursos/iconos/fondo.png")),
    ("globo", include_bytes!("../recursos/iconos/globo.png")),
    ("hoja", include_bytes!("../recursos/iconos/hoja.png")),
    ("info", include_bytes!("../recursos/iconos/info.png")),
    ("inicio", include_bytes!("../recursos/iconos/inicio.png")),
    ("lista", include_bytes!("../recursos/iconos/lista.png")),
    ("luna", include_bytes!("../recursos/iconos/luna.png")),
    ("mando", include_bytes!("../recursos/iconos/mando.png")),
    ("marca", include_bytes!("../recursos/iconos/marca.png")),
    ("maximizar", include_bytes!("../recursos/iconos/maximizar.png")),
    ("microfono", include_bytes!("../recursos/iconos/microfono.png")),
    ("minimizar", include_bytes!("../recursos/iconos/minimizar.png")),
    ("mover", include_bytes!("../recursos/iconos/mover.png")),
    ("movil", include_bytes!("../recursos/iconos/movil.png")),
    ("musica", include_bytes!("../recursos/iconos/musica.png")),
    ("nota", include_bytes!("../recursos/iconos/nota.png")),
    ("nube", include_bytes!("../recursos/iconos/nube.png")),
    ("nuevo", include_bytes!("../recursos/iconos/nuevo.png")),
    ("ojo", include_bytes!("../recursos/iconos/ojo.png")),
    ("ordenar", include_bytes!("../recursos/iconos/ordenar.png")),
    ("pantalla", include_bytes!("../recursos/iconos/pantalla.png")),
    ("pausa", include_bytes!("../recursos/iconos/pausa.png")),
    ("pegar", include_bytes!("../recursos/iconos/pegar.png")),
    ("persona", include_bytes!("../recursos/iconos/persona.png")),
    ("personalizar", include_bytes!("../recursos/iconos/personalizar.png")),
    ("play", include_bytes!("../recursos/iconos/play.png")),
    ("raton", include_bytes!("../recursos/iconos/raton.png")),
    ("recorte", include_bytes!("../recursos/iconos/recorte.png")),
    ("rectangulo", include_bytes!("../recursos/iconos/rectangulo.png")),
    ("red_no", include_bytes!("../recursos/iconos/red_no.png")),
    ("reiniciar", include_bytes!("../recursos/iconos/reiniciar.png")),
    ("reloj", include_bytes!("../recursos/iconos/reloj.png")),
    ("renombrar", include_bytes!("../recursos/iconos/renombrar.png")),
    ("restaurar", include_bytes!("../recursos/iconos/restaurar.png")),
    ("siguiente", include_bytes!("../recursos/iconos/siguiente.png")),
    ("teclado", include_bytes!("../recursos/iconos/teclado.png")),
    ("tema", include_bytes!("../recursos/iconos/tema.png")),
    ("terminal", include_bytes!("../recursos/iconos/terminal.png")),
    ("ubicacion", include_bytes!("../recursos/iconos/ubicacion.png")),
    ("usb", include_bytes!("../recursos/iconos/usb.png")),
    ("ventana", include_bytes!("../recursos/iconos/ventana.png")),
    ("ver", include_bytes!("../recursos/iconos/ver.png")),
    ("videos", include_bytes!("../recursos/iconos/videos.png")),
    ("volumen_0", include_bytes!("../recursos/iconos/volumen_0.png")),
    ("volumen_1", include_bytes!("../recursos/iconos/volumen_1.png")),
    ("volumen_2", include_bytes!("../recursos/iconos/volumen_2.png")),
    ("volumen_3", include_bytes!("../recursos/iconos/volumen_3.png")),
    ("volumen_mute", include_bytes!("../recursos/iconos/volumen_mute.png")),
    ("widgets", include_bytes!("../recursos/iconos/widgets.png")),
    ("wifi_0", include_bytes!("../recursos/iconos/wifi_0.png")),
    ("wifi_1", include_bytes!("../recursos/iconos/wifi_1.png")),
    ("wifi_2", include_bytes!("../recursos/iconos/wifi_2.png")),
    ("wifi_3", include_bytes!("../recursos/iconos/wifi_3.png")),
    ("wifi_4", include_bytes!("../recursos/iconos/wifi_4.png")),
    ("wifi_no", include_bytes!("../recursos/iconos/wifi_no.png")),
];

const APPS: &[(&str, &[u8])] = &[
    ("app", include_bytes!("../recursos/apps/app.png")),
    ("archivos", include_bytes!("../recursos/apps/archivos.png")),
    ("configuracion", include_bytes!("../recursos/apps/configuracion.png")),
];

thread_local! {
    /// Los iconos ya cargados (los que cambian a menudo, como el del wifi, no se recargan)
    static CARGADOS: std::cell::RefCell<std::collections::HashMap<&'static str, gdk::Texture>> =
        Default::default();
}

/// La imagen de un icono de línea de Kaze por su nombre.
pub fn textura(nombre: &str) -> Option<gdk::Texture> {
    let (clave, bytes) = ICONOS.iter().find(|(n, _)| *n == nombre)?;
    CARGADOS.with(|cargados| {
        if let Some(textura) = cargados.borrow().get(clave) {
            return Some(textura.clone());
        }
        let textura = gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes)).ok()?;
        cargados.borrow_mut().insert(clave, textura.clone());
        Some(textura)
    })
}

/// Un icono de línea de Kaze por su nombre (ej. "copiar"). Si no existe, una imagen vacía.
pub fn imagen(nombre: &str, tamano: i32) -> gtk::Image {
    let imagen = gtk::Image::builder().pixel_size(tamano).build();
    imagen.add_css_class("icono-kaze");
    poner(&imagen, nombre);
    imagen
}

/// Cambia el icono de una imagen ya creada (ej. el wifi de la barra al cambiar la señal).
pub fn poner(imagen: &gtk::Image, nombre: &str) {
    if imagen.widget_name() != nombre {
        imagen.set_widget_name(nombre);
        imagen.set_paintable(textura(nombre).as_ref());
    }
}

/// El icono dentro de una caja: si un botón lleva una imagen suelta, GTK la agranda.
pub fn envuelto(nombre: &str, tamano: i32) -> gtk::Box {
    let caja = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    caja.set_halign(gtk::Align::Center);
    caja.set_valign(gtk::Align::Center);
    // Si a la caja se le da más sitio (un fondo redondo, un botón), el dibujo
    // queda en el centro
    let dibujo = imagen(nombre, tamano);
    dibujo.set_hexpand(true);
    dibujo.set_vexpand(true);
    dibujo.set_halign(gtk::Align::Center);
    dibujo.set_valign(gtk::Align::Center);
    caja.append(&dibujo);
    // …pero la caja no pide más sitio del suyo
    caja.set_hexpand(false);
    caja.set_vexpand(false);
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
