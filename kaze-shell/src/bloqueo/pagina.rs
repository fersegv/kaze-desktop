//! Configuración → Pantalla de bloqueo: bloquear solo tras un rato sin usar el equipo.

use gtk::prelude::*;
use kaze_ipc::Orden;

use super::{guardar_ajustes, leer_ajustes};
use crate::{
    ipc::Canal,
    widgets::pagina::{izquierda, nota, titulo},
};

const OPCIONES: [(Option<u32>, &str); 6] =
    [(None, "Nunca"), (Some(1), "1 min"), (Some(5), "5 min"), (Some(10), "10 min"), (Some(15), "15 min"), (Some(30), "30 min")];

pub fn crear(canal: Canal) -> gtk::Box {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("ajustes-pagina");
    pagina.append(&titulo("Pantalla de bloqueo"));
    let explicacion = nota(
        "Windows+L bloquea al momento (también desde el menú de apagar). Antes de suspender \
         se bloquea siempre. Para entrar, la contraseña de tu usuario.",
    );
    explicacion.set_margin_bottom(12);
    pagina.append(&explicacion);

    let fila = gtk::Box::new(gtk::Orientation::Vertical, 8);
    fila.add_css_class("ajustes-tarjeta");
    fila.append(&izquierda(gtk::Label::new(Some("Bloquear si no usas el equipo"))));
    fila.append(&nota(
        "Tras ese rato sin tocar el teclado ni el ratón. No se bloquea mientras ves un vídeo o \
         juegas a pantalla completa.",
    ));
    let botones = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    botones.add_css_class("ajustes-opciones");
    let mut lista = Vec::new();
    for (minutos, texto) in OPCIONES {
        let boton = gtk::Button::with_label(texto);
        boton.add_css_class("ajustes-opcion");
        botones.append(&boton);
        lista.push((minutos, boton));
    }
    let resaltar = {
        let lista: Vec<(Option<u32>, gtk::Button)> = lista.clone();
        move || {
            let elegido = leer_ajustes().minutos;
            for (minutos, boton) in &lista {
                if *minutos == elegido {
                    boton.add_css_class("elegida");
                } else {
                    boton.remove_css_class("elegida");
                }
            }
        }
    };
    resaltar();
    let resaltar = std::rc::Rc::new(resaltar);
    for (minutos, boton) in lista {
        let (canal, resaltar) = (canal.clone(), resaltar.clone());
        boton.connect_clicked(move |_| {
            let mut ajustes = leer_ajustes();
            ajustes.minutos = minutos;
            guardar_ajustes(&ajustes);
            canal.enviar(&Orden::AjustesBloqueo { minutos });
            resaltar();
        });
    }
    fila.append(&botones);
    pagina.append(&fila);

    let ahora = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    ahora.add_css_class("ajustes-tarjeta");
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_hexpand(true);
    textos.append(&izquierda(gtk::Label::new(Some("Bloquear ahora"))));
    textos.append(&nota("Lo mismo que Windows+L."));
    let bloquear = gtk::Button::with_label("Bloquear");
    bloquear.add_css_class("ajustes-opcion");
    bloquear.set_valign(gtk::Align::Center);
    bloquear.connect_clicked(move |_| canal.enviar(&Orden::Bloquear));
    ahora.append(&textos);
    ahora.append(&bloquear);
    pagina.append(&ahora);
    pagina
}
