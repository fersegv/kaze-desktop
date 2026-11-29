//! Configuración → Notificaciones: No molestar, la pantalla de bloqueo y qué apps
//! pueden avisar.

use std::{cell::RefCell, rc::Rc};

use gtk::prelude::*;

use super::{Avisos, ajustes};
use crate::widgets::pagina::{izquierda, nota, subtitulo, titulo};

pub fn crear(avisos: Option<Avisos>) -> gtk::Box {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("ajustes-pagina");
    pagina.append(&titulo("Notificaciones"));
    let explicacion = nota(
        "Los avisos de las apps salen abajo a la derecha y se guardan en el centro de \
         notificaciones: clic en el reloj o Windows+N.",
    );
    explicacion.set_margin_bottom(12);
    pagina.append(&explicacion);

    pagina.append(&interruptor(
        "No molestar",
        "No salen avisos en pantalla (se guardan igual). Los urgentes, como una alarma, sí.",
        |a| a.no_molestar,
        |a, v| a.no_molestar = v,
    ));
    pagina.append(&interruptor(
        "En la pantalla de bloqueo",
        "Decir cuántas notificaciones tienes pendientes.",
        |a| a.en_bloqueo,
        |a, v| a.en_bloqueo = v,
    ));
    if let Some(avisos) = avisos {
        let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        fila.add_css_class("ajustes-tarjeta");
        let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
        textos.set_hexpand(true);
        textos.append(&izquierda(gtk::Label::new(Some("Probar"))));
        textos.append(&nota("Manda una notificación de prueba para ver cómo queda."));
        let probar = gtk::Button::with_label("Enviar una de prueba");
        probar.add_css_class("ajustes-opcion");
        probar.set_valign(gtk::Align::Center);
        probar.connect_clicked(move |_| {
            avisos.publicar_kaze(
                "¡Hola! Esto es una notificación",
                "Así se ven los avisos de las apps en Kaze. Púlsala o espera unos segundos.",
                None,
                &[("vale", "Vale")],
                |_| {},
            );
        });
        fila.append(&textos);
        fila.append(&probar);
        pagina.append(&fila);
    }

    pagina.append(&subtitulo("Apps que te avisan"));
    let lista = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.append(&lista);
    let pintadas: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let pintar = {
        let (lista, pintadas) = (lista.downgrade(), pintadas.clone());
        move |a: &ajustes::Ajustes| {
            let Some(lista) = lista.upgrade() else { return };
            // Solo se rehace si hay apps nuevas (no cada vez que tocas un interruptor)
            let claves: Vec<String> = a.apps.keys().cloned().collect();
            if *pintadas.borrow() == claves {
                return;
            }
            pintadas.replace(claves);
            while let Some(hijo) = lista.first_child() {
                lista.remove(&hijo);
            }
            if a.apps.is_empty() {
                lista.append(&nota("Aquí saldrán las apps que te manden notificaciones; podrás silenciar las que quieras."));
            }
            for (clave, app) in &a.apps {
                lista.append(&fila_app(clave, &app.nombre));
            }
        }
    };
    pintar(&ajustes::actuales());
    ajustes::al_cambiar(pintar);
    pagina
}

fn interruptor(nombre: &str, detalle: &str, leer: fn(&ajustes::Ajustes) -> bool, poner: fn(&mut ajustes::Ajustes, bool)) -> gtk::Box {
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    fila.add_css_class("ajustes-tarjeta");
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_hexpand(true);
    textos.set_valign(gtk::Align::Center);
    textos.append(&izquierda(gtk::Label::new(Some(nombre))));
    textos.append(&nota(detalle));
    let interruptor = gtk::Switch::builder().valign(gtk::Align::Center).active(leer(&ajustes::actuales())).build();
    interruptor.connect_active_notify(move |i| {
        if leer(&ajustes::actuales()) != i.is_active() {
            ajustes::cambiar(|a| poner(a, i.is_active()));
        }
    });
    let debil = interruptor.downgrade();
    ajustes::al_cambiar(move |a| {
        if let Some(i) = debil.upgrade()
            && i.is_active() != leer(a)
        {
            i.set_active(leer(a));
        }
    });
    fila.append(&textos);
    fila.append(&interruptor);
    fila
}

/// Una app con su icono, su nombre y si puede avisar.
fn fila_app(clave: &str, nombre: &str) -> gtk::Box {
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    fila.add_css_class("ajustes-tarjeta");
    let icono = crate::apps::por_id(clave)
        .and_then(|app| super::icono_de_texto(&app.icono))
        .map(|icono| gtk::Image::from_gicon(&icono))
        .unwrap_or_else(|| kaze_ui::iconos::imagen(if clave == "os.kaze" { "configuracion" } else { "campana" }, 24));
    icono.set_pixel_size(24);
    fila.append(&icono);
    let etiqueta = izquierda(gtk::Label::new(Some(if nombre.is_empty() { clave } else { nombre })));
    etiqueta.set_hexpand(true);
    etiqueta.set_valign(gtk::Align::Center);
    fila.append(&etiqueta);
    let activa = ajustes::actuales().apps.get(clave).is_none_or(|a| a.activa);
    let interruptor = gtk::Switch::builder().valign(gtk::Align::Center).active(activa).build();
    let clave = clave.to_string();
    interruptor.connect_active_notify(move |i| {
        let (clave, activa) = (clave.clone(), i.is_active());
        ajustes::cambiar(|a| {
            if let Some(app) = a.apps.get_mut(&clave) {
                app.activa = activa;
            }
        });
    });
    fila.append(&interruptor);
    fila
}
