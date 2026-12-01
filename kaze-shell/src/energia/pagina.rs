//! Configuración → Energía: modo de energía, cuándo apagar la pantalla y suspender
//! (con batería y enchufado), el ahorro automático y quién impide ahora apagar.

use std::rc::Rc;

use gtk::{glib, prelude::*};

use super::{Ajustes, Energia, guardar_ajustes, leer_ajustes};
use crate::{
    centro::servicios,
    widgets::pagina::{izquierda, nota, subtitulo, titulo},
};

const PANTALLA: [(Option<u32>, &str); 7] = [
    (Some(1), "1 min"),
    (Some(2), "2 min"),
    (Some(5), "5 min"),
    (Some(10), "10 min"),
    (Some(15), "15 min"),
    (Some(30), "30 min"),
    (None, "Nunca"),
];

const SUSPENDER: [(Option<u32>, &str); 7] = [
    (Some(5), "5 min"),
    (Some(10), "10 min"),
    (Some(15), "15 min"),
    (Some(30), "30 min"),
    (Some(60), "1 h"),
    (Some(120), "2 h"),
    (None, "Nunca"),
];

const MODOS: [(&str, &str); 3] = [("power-saver", "Ahorro"), ("balanced", "Equilibrado"), ("performance", "Rendimiento")];

type Leer = fn(&Ajustes) -> Option<u32>;
type Poner = fn(&mut Ajustes, Option<u32>);

pub fn crear() -> gtk::Box {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("ajustes-pagina");
    pagina.append(&titulo("Energía"));
    let explicacion = nota(
        "Cuándo se apaga la pantalla y se suspende el equipo si no lo usas. Mientras ves un \
         vídeo, juegas a pantalla completa o una app lo pide, no se apaga.",
    );
    explicacion.set_margin_bottom(12);
    pagina.append(&explicacion);

    // La batería, si hay
    let tarjeta_bateria = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    tarjeta_bateria.add_css_class("ajustes-tarjeta");
    let icono_bateria = kaze_ui::iconos::imagen("bateria_4", 24);
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_hexpand(true);
    let nombre_bateria = izquierda(gtk::Label::new(Some("Batería")));
    let estado_bateria = nota("");
    textos.append(&nombre_bateria);
    textos.append(&estado_bateria);
    tarjeta_bateria.append(&icono_bateria);
    tarjeta_bateria.append(&textos);
    tarjeta_bateria.set_visible(false);
    pagina.append(&tarjeta_bateria);

    // Modo de energía
    let tarjeta_modo = gtk::Box::new(gtk::Orientation::Vertical, 8);
    tarjeta_modo.add_css_class("ajustes-tarjeta");
    tarjeta_modo.append(&izquierda(gtk::Label::new(Some("Modo de energía"))));
    tarjeta_modo.append(&nota("Ahorro gasta menos batería; Rendimiento va más rápido pero gasta y calienta más."));
    let botones_modo = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    botones_modo.add_css_class("ajustes-opciones");
    let mut lista_modos = Vec::new();
    for (id, texto) in MODOS {
        let boton = gtk::Button::with_label(texto);
        boton.add_css_class("ajustes-opcion");
        botones_modo.append(&boton);
        lista_modos.push((id, boton));
    }
    tarjeta_modo.append(&botones_modo);
    tarjeta_modo.set_visible(false);
    pagina.append(&tarjeta_modo);
    let pintar_modo = {
        let (lista, tarjeta) = (lista_modos.clone(), tarjeta_modo.clone());
        Rc::new(move || {
            let (lista, tarjeta) = (lista.clone(), tarjeta.clone());
            glib::spawn_future_local(async move {
                let actual = servicios::leer_perfil().await;
                tarjeta.set_visible(actual.is_some());
                for (id, boton) in &lista {
                    if actual.as_deref() == Some(*id) {
                        boton.add_css_class("elegida");
                    } else {
                        boton.remove_css_class("elegida");
                    }
                }
            });
        })
    };
    pintar_modo();
    for (id, boton) in lista_modos {
        let pintar = pintar_modo.clone();
        boton.connect_clicked(move |_| {
            let pintar = pintar.clone();
            glib::spawn_future_local(async move {
                let _ = servicios::poner_perfil(id).await;
                pintar();
            });
        });
    }

    // Pantalla y suspender
    pagina.append(&subtitulo("Apagar la pantalla"));
    let pantalla_bateria = fila_minutos(
        "Con batería",
        &PANTALLA,
        |a| a.pantalla_bateria,
        |a, m| a.pantalla_bateria = m,
    );
    let pantalla_red = fila_minutos("Enchufado", &PANTALLA, |a| a.pantalla_red, |a, m| a.pantalla_red = m);
    pagina.append(&pantalla_bateria);
    pagina.append(&pantalla_red);

    pagina.append(&subtitulo("Suspender el equipo"));
    if crate::equipo::suspension_quitada() {
        let tarjeta = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        tarjeta.add_css_class("ajustes-tarjeta");
        let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
        textos.set_hexpand(true);
        textos.append(&izquierda(gtk::Label::new(Some("Suspensión desactivada en este equipo"))));
        textos.append(&nota(
            "No despertaba al volver, así que Kaze dejó de suspenderlo. Puedes probar otra vez, \
             por ejemplo después de una actualización: si vuelve a fallar, se desactivará sola.",
        ));
        let probar = gtk::Button::with_label("Volver a probar");
        probar.add_css_class("ajustes-opcion");
        probar.set_valign(gtk::Align::Center);
        let para_quitar = tarjeta.clone();
        probar.connect_clicked(move |_| {
            crate::equipo::volver_a_probar();
            para_quitar.set_visible(false);
        });
        tarjeta.append(&textos);
        tarjeta.append(&probar);
        pagina.append(&tarjeta);
    }
    let suspender_bateria = fila_minutos(
        "Con batería",
        &SUSPENDER,
        |a| a.suspender_bateria,
        |a, m| a.suspender_bateria = m,
    );
    let suspender_red = fila_minutos("Enchufado", &SUSPENDER, |a| a.suspender_red, |a, m| a.suspender_red = m);
    pagina.append(&suspender_bateria);
    pagina.append(&suspender_red);

    // Ahorro automático
    let fila_ahorro = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    fila_ahorro.add_css_class("ajustes-tarjeta");
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_hexpand(true);
    textos.append(&izquierda(gtk::Label::new(Some("Ahorro de batería automático"))));
    textos.append(&nota(&format!(
        "Al bajar del {:.0} % se pone el modo Ahorro, y se quita al enchufar.",
        super::BATERIA_BAJA
    )));
    let interruptor = gtk::Switch::builder().valign(gtk::Align::Center).active(leer_ajustes().ahorro_automatico).build();
    interruptor.connect_active_notify(|interruptor| {
        let mut ajustes = leer_ajustes();
        ajustes.ahorro_automatico = interruptor.is_active();
        guardar_ajustes(&ajustes);
    });
    fila_ahorro.append(&textos);
    fila_ahorro.append(&interruptor);
    pagina.append(&subtitulo("Batería"));
    let subtitulo_ahorro = pagina.last_child();
    pagina.append(&fila_ahorro);

    // Quién impide ahora apagar la pantalla
    pagina.append(&subtitulo("Ahora mismo"));
    let ahora = gtk::Box::new(gtk::Orientation::Vertical, 4);
    ahora.add_css_class("ajustes-tarjeta");
    let ahora_texto = izquierda(gtk::Label::new(None));
    ahora_texto.set_wrap(true);
    ahora.append(&ahora_texto);
    pagina.append(&ahora);

    // Sin batería (un PC de sobremesa) solo hay "enchufado": sin la palabra delante
    let pintar = {
        let pintar_modo = pintar_modo.clone();
        move |energia: &Energia| {
            let bateria = energia.bateria();
            let hay = bateria.is_some();
            tarjeta_bateria.set_visible(hay);
            if let Some(bateria) = &bateria {
                let nivel = ((bateria.porcentaje as u32 + 12) / 25).min(4);
                let icono = if bateria.cargando && bateria.porcentaje < 100.0 { "bateria_cargando".to_string() } else { format!("bateria_{nivel}") };
                kaze_ui::iconos::poner(&icono_bateria, &icono);
                estado_bateria.set_label(&bateria.texto());
            }
            for fila in [&pantalla_bateria, &suspender_bateria, &fila_ahorro] {
                fila.set_visible(hay);
            }
            if let Some(subtitulo) = &subtitulo_ahorro {
                subtitulo.set_visible(hay);
            }
            for fila in [&pantalla_red, &suspender_red] {
                poner_etiqueta(fila, if hay { "Enchufado" } else { "Tras" });
            }
            let quienes = energia.inhibidores();
            ahora_texto.set_label(&if quienes.is_empty() {
                "Ninguna app impide apagar la pantalla.".to_string()
            } else {
                let lineas: Vec<String> = quienes
                    .iter()
                    .map(|q| if q.motivo.is_empty() { format!("• {}", q.app) } else { format!("• {} — {}", q.app, q.motivo) })
                    .collect();
                format!("No se apagará mientras:\n{}", lineas.join("\n"))
            });
            pintar_modo();
        }
    };
    if let Some(energia) = super::principal() {
        pintar(&energia);
        let debil = energia.clone();
        energia.al_cambiar(move || pintar(&debil));
    }
    pagina
}

/// Una fila "Con batería: [1 min] [2 min] … [Nunca]".
fn fila_minutos(texto: &str, opciones: &[(Option<u32>, &str)], leer: Leer, poner: Poner) -> gtk::Box {
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    fila.add_css_class("ajustes-tarjeta");
    let etiqueta = izquierda(gtk::Label::new(Some(texto)));
    etiqueta.set_width_chars(11);
    etiqueta.set_widget_name("etiqueta");
    let botones = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    botones.add_css_class("ajustes-opciones");
    botones.set_hexpand(true);
    let mut lista = Vec::new();
    for (minutos, texto) in opciones {
        let boton = gtk::Button::with_label(texto);
        boton.add_css_class("ajustes-opcion");
        botones.append(&boton);
        lista.push((*minutos, boton));
    }
    let resaltar = {
        let lista = lista.clone();
        Rc::new(move || {
            let elegido = leer(&leer_ajustes());
            for (minutos, boton) in &lista {
                if *minutos == elegido {
                    boton.add_css_class("elegida");
                } else {
                    boton.remove_css_class("elegida");
                }
            }
        })
    };
    resaltar();
    for (minutos, boton) in lista {
        let resaltar = resaltar.clone();
        boton.connect_clicked(move |_| {
            let mut ajustes = leer_ajustes();
            poner(&mut ajustes, minutos);
            guardar_ajustes(&ajustes);
            if let Some(energia) = super::principal() {
                energia.aplicar();
            }
            resaltar();
        });
    }
    fila.append(&etiqueta);
    fila.append(&botones);
    fila
}

fn poner_etiqueta(fila: &gtk::Box, texto: &str) {
    if let Some(etiqueta) = fila.first_child().and_downcast::<gtk::Label>() {
        etiqueta.set_label(texto);
    }
}
