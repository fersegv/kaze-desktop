//! Copiar, cortar y pegar archivos entre todas las partes de Kaze (y otras apps).
//!
//! Va por el portapapeles del sistema: lo copiado en el escritorio se pega en
//! Archivos y al revés, y también en Dolphin o Nautilus. "Cortar" se marca con un
//! tipo extra que entienden Kaze y KDE.

use std::{cell::RefCell, path::PathBuf};

use gtk::{gdk, gio, glib, prelude::*};

/// Marca de "cortado" de Kaze y la de KDE (para que Dolphin también lo entienda).
const MARCAS_CORTAR: [&str; 2] = ["application/x-kaze-cortar", "application/x-kde-cutselection"];

thread_local! {
    /// Lo último que copiamos o cortamos desde esta app (para pintar lo cortado más tenue)
    static LOCAL: RefCell<Option<(Vec<PathBuf>, bool)>> = const { RefCell::new(None) };
}

fn portapapeles() -> Option<gdk::Clipboard> {
    gdk::Display::default().map(|pantalla| pantalla.clipboard())
}

/// Copia (o corta) estos archivos.
pub fn poner(rutas: &[PathBuf], cortar: bool) {
    let Some(portapapeles) = portapapeles() else { return };
    let archivos: Vec<gio::File> = rutas.iter().map(gio::File::for_path).collect();
    let lista = gdk::FileList::from_array(&archivos);
    let mut proveedores = vec![gdk::ContentProvider::for_value(&lista.to_value())];
    if cortar {
        for marca in MARCAS_CORTAR {
            proveedores.push(gdk::ContentProvider::for_bytes(marca, &glib::Bytes::from_static(b"1")));
        }
    }
    let todo = gdk::ContentProvider::new_union(&proveedores);
    if let Err(error) = portapapeles.set_content(Some(&todo)) {
        eprintln!("Kaze: no se pudo copiar: {error}");
    }
    LOCAL.with(|l| l.replace(Some((rutas.to_vec(), cortar))));
}

/// Vacía el portapapeles (después de pegar algo cortado, como en Windows).
pub fn vaciar() {
    if let Some(portapapeles) = portapapeles() {
        let _ = portapapeles.set_content(None::<&gdk::ContentProvider>);
    }
    LOCAL.with(|l| l.replace(None));
}

/// ¿Hay archivos para pegar?
pub fn hay_archivos() -> bool {
    portapapeles()
        .map(|p| p.formats().contains_type(gdk::FileList::static_type()))
        .unwrap_or(false)
}

/// Lo que hemos cortado desde esta app y aún no se ha pegado.
pub fn cortados() -> Vec<PathBuf> {
    let sigue_siendo_nuestro = portapapeles().map(|p| p.is_local()).unwrap_or(false);
    if !sigue_siendo_nuestro {
        return Vec::new();
    }
    LOCAL.with(|l| match l.borrow().as_ref() {
        Some((rutas, true)) => rutas.clone(),
        _ => Vec::new(),
    })
}

/// Llama a `funcion` cada vez que cambia lo copiado (aquí o en otra app).
pub fn al_cambiar(funcion: impl Fn() + 'static) {
    if let Some(portapapeles) = portapapeles() {
        portapapeles.connect_changed(move |_| funcion());
    }
}

/// Lee los archivos copiados: (rutas, si estaban cortados).
pub async fn leer() -> Option<(Vec<PathBuf>, bool)> {
    let portapapeles = portapapeles()?;
    let formatos = portapapeles.formats();
    let cortar = MARCAS_CORTAR.iter().any(|marca| formatos.contain_mime_type(marca));
    let valor = portapapeles
        .read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT)
        .await
        .ok()?;
    let lista = valor.get::<gdk::FileList>().ok()?;
    let rutas: Vec<PathBuf> = lista.files().iter().filter_map(|f| f.path()).collect();
    (!rutas.is_empty()).then_some((rutas, cortar))
}
