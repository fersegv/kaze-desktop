//! Widget de notas: escribes y se guarda solo en `~/.config/kaze/notas.txt`.

use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Duration};

use gtk::{glib, prelude::*};

use super::{
    ajustes::Id,
    comun::{self, Tarjeta},
};

fn archivo() -> PathBuf {
    kaze_ui::sistema::carpeta_config().join("notas.txt")
}

pub fn crear() -> gtk::Widget {
    let tarjeta = Tarjeta::nueva("widget-notas", Id::Notas.tamano());

    let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    cabecera.add_css_class("widget-cabecera");
    cabecera.append(&kaze_ui::iconos::imagen("nota", 14));
    let titulo = comun::etiqueta("Notas", &["widget-titulo"]);
    titulo.set_hexpand(true);
    let guardado = comun::etiqueta("", &["widget-dim", "widget-pequeno"]);
    cabecera.append(&titulo);
    cabecera.append(&guardado);
    tarjeta.caja.append(&cabecera);

    let texto = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .vexpand(true)
        .build();
    texto.add_css_class("notas-texto");
    texto.buffer().set_text(&std::fs::read_to_string(archivo()).unwrap_or_default());

    let pista = comun::etiqueta("Escribe aquí lo que no quieras olvidar…", &["widget-dim", "notas-pista"]);
    pista.set_valign(gtk::Align::Start);
    pista.set_can_target(false);
    pista.set_wrap(true);
    let encima = gtk::Overlay::new();
    let desplazable = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&texto)
        .vexpand(true)
        .build();
    encima.set_child(Some(&desplazable));
    encima.add_overlay(&pista);
    tarjeta.caja.append(&encima);

    let buffer = texto.buffer();
    pista.set_visible(buffer.char_count() == 0);
    // Se guarda medio segundo después de dejar de escribir
    let espera: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    buffer.connect_changed(move |buffer| {
        pista.set_visible(buffer.char_count() == 0);
        guardado.set_label("");
        if let Some(antes) = espera.take() {
            antes.remove();
        }
        let contenido = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).to_string();
        let (espera_dentro, guardado) = (espera.clone(), guardado.clone());
        let id = glib::timeout_add_local_once(Duration::from_millis(500), move || {
            espera_dentro.replace(None);
            let ruta = archivo();
            if let Some(carpeta) = ruta.parent() {
                let _ = std::fs::create_dir_all(carpeta);
            }
            if std::fs::write(&ruta, contenido).is_ok() {
                guardado.set_label("Guardado");
            }
        });
        espera.replace(Some(id));
    });
    tarjeta.raiz.upcast()
}
