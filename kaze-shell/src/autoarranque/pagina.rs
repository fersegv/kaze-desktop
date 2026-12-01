//! Configuración → Apps al iniciar sesión: cuáles se abren solas, añadir y quitar.

use std::rc::Rc;

use gtk::{glib, prelude::*};

use super::{Entrada, activar, anadir, quitar, todas};
use crate::widgets::pagina::{izquierda, nota, titulo};

pub fn crear() -> gtk::Box {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("ajustes-pagina");

    let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let titulo = titulo("Apps al iniciar sesión");
    titulo.set_hexpand(true);
    let boton_anadir = gtk::Button::builder().label("Añadir app").valign(gtk::Align::Center).build();
    boton_anadir.add_css_class("ajustes-opcion");
    boton_anadir.add_css_class("elegida");
    cabecera.append(&titulo);
    cabecera.append(&boton_anadir);
    pagina.append(&cabecera);
    let explicacion = nota(
        "Se abren solas al entrar en Kaze. Muchas apps (Discord, Steam, Spotify…) se ponen aquí \
         cuando marcas «abrir al iniciar» en sus ajustes. Cuantas menos, antes estará todo listo.",
    );
    explicacion.set_margin_bottom(12);
    pagina.append(&explicacion);

    let lista = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.append(&lista);

    let pintar: Rc<dyn Fn()> = {
        let lista = lista.clone();
        Rc::new(move || pintar_lista(&lista))
    };
    pintar();
    let selector = selector_de_apps(pintar.clone());
    selector.set_parent(&boton_anadir);
    boton_anadir.connect_clicked(move |_| selector.popup());
    // Al volver a la página (una app pudo añadirse sola), se repinta
    let p = pintar.clone();
    pagina.connect_map(move |_| p());
    pagina
}

fn pintar_lista(lista: &gtk::Box) {
    while let Some(hijo) = lista.first_child() {
        lista.remove(&hijo);
    }
    let entradas: Vec<Entrada> = todas().into_iter().filter(|e| e.visible).collect();
    if entradas.is_empty() {
        let vacia = gtk::Box::new(gtk::Orientation::Vertical, 4);
        vacia.add_css_class("ajustes-tarjeta");
        vacia.append(&izquierda(gtk::Label::new(Some("Ninguna app se abre al iniciar sesión"))));
        vacia.append(&nota("Con «Añadir app» eliges las que quieras."));
        lista.append(&vacia);
        return;
    }
    for entrada in entradas {
        lista.append(&fila(lista, entrada));
    }
}

fn fila(lista: &gtk::Box, entrada: Entrada) -> gtk::Box {
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    fila.add_css_class("ajustes-tarjeta");
    let icono = crate::iconos_apps::imagen(&entrada.icono, 32);
    icono.set_valign(gtk::Align::Center);
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_hexpand(true);
    textos.set_valign(gtk::Align::Center);
    let nombre = izquierda(gtk::Label::new(Some(&entrada.nombre)));
    nombre.set_ellipsize(gtk::pango::EllipsizeMode::End);
    textos.append(&nombre);
    let detalle = if entrada.descripcion.is_empty() {
        if entrada.del_sistema { "Del sistema".to_string() } else { "Añadida por ti o por la app".to_string() }
    } else {
        entrada.descripcion.clone()
    };
    let detalle = nota(&detalle);
    detalle.set_ellipsize(gtk::pango::EllipsizeMode::End);
    detalle.set_wrap(false);
    textos.append(&detalle);
    fila.append(&icono);
    fila.append(&textos);

    // Quitar (solo las que no son del sistema: esas se desactivan)
    if !entrada.del_sistema {
        let quitar_boton = kaze_ui::iconos::boton("eliminar", "Quitar de la lista");
        quitar_boton.add_css_class("kaze-boton-icono");
        quitar_boton.set_valign(gtk::Align::Center);
        let (entrada_q, lista_q) = (entrada.clone(), lista.clone());
        quitar_boton.connect_clicked(move |_| {
            if let Err(error) = quitar(&entrada_q) {
                eprintln!("Kaze Shell: no se pudo quitar {}: {error}", entrada_q.nombre);
            }
            pintar_lista(&lista_q);
        });
        fila.append(&quitar_boton);
    }

    let interruptor = gtk::Switch::builder().valign(gtk::Align::Center).active(entrada.activa).build();
    let lista_i = lista.clone();
    interruptor.connect_active_notify(move |interruptor| {
        if let Err(error) = activar(&entrada, interruptor.is_active()) {
            eprintln!("Kaze Shell: no se pudo cambiar {}: {error}", entrada.nombre);
        }
        // Se vuelve a leer (por si la copia tuya cambia cómo se ve)
        let lista = lista_i.clone();
        glib::idle_add_local_once(move || pintar_lista(&lista));
    });
    fila.append(&interruptor);
    fila
}

/// La ventanita de "Añadir app": buscar entre las apps instaladas y elegir una.
fn selector_de_apps(al_anadir: Rc<dyn Fn()>) -> gtk::Popover {
    let popover = gtk::Popover::new();
    popover.add_css_class("autoarranque-selector");
    let caja = gtk::Box::new(gtk::Orientation::Vertical, 8);
    caja.set_margin_top(8);
    caja.set_margin_bottom(8);
    caja.set_margin_start(8);
    caja.set_margin_end(8);
    let buscar = gtk::SearchEntry::builder().placeholder_text("Buscar una app").build();
    buscar.add_css_class("kaze-entrada");
    let resultados = gtk::ListBox::new();
    resultados.add_css_class("autoarranque-lista");
    resultados.set_selection_mode(gtk::SelectionMode::None);
    let desplazable = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(320)
        .max_content_height(320)
        .min_content_width(340)
        .child(&resultados)
        .build();
    caja.append(&buscar);
    caja.append(&desplazable);
    popover.set_child(Some(&caja));

    let rellenar = {
        let (resultados, buscar, popover) = (resultados.clone(), buscar.clone(), popover.clone());
        Rc::new(move || {
            while let Some(hijo) = resultados.first_child() {
                resultados.remove(&hijo);
            }
            let apps = crate::apps::todas();
            let ya: Vec<String> = todas().into_iter().filter(|e| e.activa).map(|e| e.archivo).collect();
            for app in crate::apps::buscar(&apps, &buscar.text()) {
                let Some(archivo) = app.archivo.clone() else { continue };
                let nombre_archivo = archivo.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if ya.contains(&nombre_archivo) {
                    continue;
                }
                let fila = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                fila.append(&crate::iconos_apps::imagen(&app.icono, 24));
                let nombre = gtk::Label::new(Some(&app.nombre));
                nombre.set_xalign(0.0);
                nombre.set_ellipsize(gtk::pango::EllipsizeMode::End);
                fila.append(&nombre);
                let boton = gtk::Button::builder().child(&fila).build();
                boton.add_css_class("autoarranque-app");
                let (al_anadir, popover) = (al_anadir.clone(), popover.clone());
                boton.connect_clicked(move |_| {
                    if let Err(error) = anadir(&archivo) {
                        eprintln!("Kaze Shell: no se pudo añadir: {error}");
                    }
                    popover.popdown();
                    al_anadir();
                });
                resultados.append(&boton);
            }
        })
    };
    let r = rellenar.clone();
    buscar.connect_search_changed(move |_| r());
    let r = rellenar.clone();
    popover.connect_show(move |_| r());
    let b = buscar.clone();
    popover.connect_closed(move |_| b.set_text(""));
    popover
}
