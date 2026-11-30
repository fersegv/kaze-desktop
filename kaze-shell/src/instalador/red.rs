//! El wifi dentro del instalador: en Kaze OS en vivo no hay barra ni escritorio,
//! así que la red se elige aquí (y, para escribir la contraseña, el teclado).

use std::{cell::RefCell, rc::Rc};

use gtk::{glib, prelude::*};
use kaze_ipc::Orden;

use crate::{
    bienvenida::{datos, textos},
    centro::servicios,
    ipc::Canal,
};

/// La página y la función que la pone al día (se llama al entrar en ella).
pub fn pagina(canal: Canal) -> (gtk::Widget, Rc<dyn Fn()>) {
    let estado_icono = kaze_ui::iconos::imagen("red_no", 24);
    estado_icono.set_valign(gtk::Align::Center);
    let estado_titulo = etiqueta("Mirando la red…", "instalador-diapositiva-titulo");
    let estado_detalle = etiqueta("", "ajustes-nota");
    let textos_estado = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos_estado.set_hexpand(true);
    textos_estado.append(&estado_titulo);
    textos_estado.append(&estado_detalle);
    let actualizar = kaze_ui::iconos::boton("actualizar", "Volver a buscar redes");
    actualizar.add_css_class("bienvenida-icono-boton");
    actualizar.set_valign(gtk::Align::Center);
    let estado = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    estado.add_css_class("bienvenida-tarea");
    estado.append(&estado_icono);
    estado.append(&textos_estado);
    estado.append(&actualizar);

    let redes = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).activate_on_single_click(true).build();
    redes.add_css_class("bienvenida-lista");
    let marco = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .propagate_natural_height(false)
        .child(&redes)
        .build();

    // La contraseña (y con qué teclado se escribe)
    let nombre_red = etiqueta("", "instalador-diapositiva-titulo");
    let clave = gtk::PasswordEntry::builder().show_peek_icon(true).placeholder_text("Contraseña del wifi").hexpand(true).build();
    clave.add_css_class("bienvenida-campo");
    let conectar = gtk::Button::with_label("Conectar");
    conectar.add_css_class("boton-principal");
    let fila_clave = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    fila_clave.append(&clave);
    fila_clave.append(&conectar);
    let nombres: Vec<&str> = datos::TECLADOS.iter().map(|teclado| textos::teclado(teclado.clave)).collect();
    let teclados = gtk::DropDown::from_strings(&nombres);
    teclados.add_css_class("instalador-teclado");
    {
        let canal = canal.clone();
        teclados.connect_selected_notify(move |desplegable| {
            let Some(teclado) = datos::TECLADOS.get(desplegable.selected() as usize) else { return };
            let (distribucion, variante) = teclado.clave.split_once(':').unwrap_or((teclado.clave, ""));
            canal.enviar(&Orden::CambiarTeclado { distribucion: distribucion.into(), variante: variante.into() });
        });
    }
    let fila_teclado = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let pista = etiqueta("Teclado (pulsa el ojo para ver lo que escribes):", "ajustes-nota");
    pista.set_hexpand(true);
    fila_teclado.append(&pista);
    fila_teclado.append(&teclados);
    let error = etiqueta("", "bienvenida-aviso");
    let caja_clave = gtk::Box::new(gtk::Orientation::Vertical, 8);
    caja_clave.add_css_class("bienvenida-tarea");
    caja_clave.append(&nombre_red);
    caja_clave.append(&fila_clave);
    caja_clave.append(&fila_teclado);
    caja_clave.append(&error);
    let revelar = gtk::Revealer::builder().transition_type(gtk::RevealerTransitionType::SlideUp).child(&caja_clave).build();

    let elegida: Rc<RefCell<Option<servicios::RedWifi>>> = Rc::default();
    let lista_redes: Rc<RefCell<Vec<servicios::RedWifi>>> = Rc::default();

    // Pinta cómo está la red y la lista de wifis
    let pintar: Rc<dyn Fn(bool)> = {
        let (estado_icono, estado_titulo, estado_detalle, redes, marco, lista_redes) = (
            estado_icono.clone(),
            estado_titulo.clone(),
            estado_detalle.clone(),
            redes.clone(),
            marco.clone(),
            lista_redes.clone(),
        );
        Rc::new(move |buscar: bool| {
            let (estado_icono, estado_titulo, estado_detalle, redes, marco, lista_redes) = (
                estado_icono.clone(),
                estado_titulo.clone(),
                estado_detalle.clone(),
                redes.clone(),
                marco.clone(),
                lista_redes.clone(),
            );
            glib::spawn_future_local(async move {
                let red = servicios::leer_red().await;
                kaze_ui::iconos::poner(&estado_icono, &red.icono());
                let (titulo, detalle) = match (&red.wifi, red.cable) {
                    (Some(nombre), _) => (format!("Conectado a {nombre}"), "Ya puedes volver atrás y seguir."),
                    (None, true) => ("Conectado por cable".to_string(), "Ya puedes volver atrás y seguir."),
                    _ if !red.disponible => ("No se ve la red".to_string(), "Enchufa un cable de red para seguir."),
                    _ if red.hay_wifi() => ("Sin conexión".to_string(), "Elige tu wifi en la lista, o enchufa un cable de red."),
                    _ => (
                        "Sin conexión".to_string(),
                        "Este equipo no tiene wifi (o Kaze OS aún no lo reconoce). Enchufa un cable de red, o comparte Internet desde el móvil por USB.",
                    ),
                };
                estado_titulo.set_text(&titulo);
                estado_detalle.set_text(detalle);
                marco.set_visible(red.hay_wifi());
                if !red.hay_wifi() {
                    return;
                }
                if !red.wifi_encendido {
                    let _ = servicios::encender_wifi(true).await;
                }
                let lista = servicios::redes_wifi(buscar).await;
                while let Some(fila) = redes.first_child() {
                    redes.remove(&fila);
                }
                for wifi in &lista {
                    let caja = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                    caja.append(&kaze_ui::iconos::imagen(&format!("wifi_{}", servicios::nivel_senal(wifi.senal)), 20));
                    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
                    textos.set_hexpand(true);
                    textos.append(&etiqueta(&wifi.nombre, "instalador-valor"));
                    let detalle = match (wifi.conectada, wifi.segura) {
                        (true, _) => "Conectada",
                        (false, true) => "Protegida",
                        (false, false) => "Abierta",
                    };
                    textos.append(&etiqueta(detalle, "ajustes-nota"));
                    caja.append(&textos);
                    if wifi.segura {
                        caja.append(&kaze_ui::iconos::imagen("candado", 16));
                    }
                    let fila = gtk::ListBoxRow::builder().child(&caja).build();
                    if wifi.conectada {
                        fila.add_css_class("elegida");
                    }
                    redes.append(&fila);
                }
                lista_redes.replace(lista);
            });
        })
    };
    {
        let pintar = pintar.clone();
        actualizar.connect_clicked(move |_| pintar(true));
    }

    // Conectar a la red elegida
    let probar: Rc<dyn Fn(Option<String>)> = {
        let (elegida, error, conectar, pintar, revelar, clave) =
            (elegida.clone(), error.clone(), conectar.clone(), pintar.clone(), revelar.clone(), clave.clone());
        Rc::new(move |contrasena: Option<String>| {
            let Some(wifi) = elegida.borrow().clone() else { return };
            let (error, conectar, pintar, revelar, clave) =
                (error.clone(), conectar.clone(), pintar.clone(), revelar.clone(), clave.clone());
            error.set_text("Conectando…");
            conectar.set_sensitive(false);
            glib::spawn_future_local(async move {
                let resultado = servicios::conectar_wifi(&wifi.nombre, contrasena.as_deref(), wifi.conocida).await;
                conectar.set_sensitive(true);
                match resultado {
                    Ok(_) => {
                        error.set_text("");
                        clave.set_text("");
                        revelar.set_reveal_child(false);
                    }
                    Err(fallo) if servicios::falta_contrasena(&fallo) => {
                        revelar.set_reveal_child(true);
                        error.set_text(if contrasena.is_some() {
                            "La contraseña no es correcta. Mira que el teclado sea el tuyo."
                        } else {
                            ""
                        });
                        clave.grab_focus();
                    }
                    Err(_) => error.set_text("No se ha podido conectar. Prueba otra vez."),
                }
                pintar(false);
            });
        })
    };
    {
        let (elegida, lista_redes, revelar, nombre_red, probar, clave, error) = (
            elegida.clone(),
            lista_redes.clone(),
            revelar.clone(),
            nombre_red.clone(),
            probar.clone(),
            clave.clone(),
            error.clone(),
        );
        redes.connect_row_activated(move |_, fila| {
            let Some(wifi) = lista_redes.borrow().get(fila.index().max(0) as usize).cloned() else { return };
            if wifi.conectada {
                return;
            }
            elegida.replace(Some(wifi.clone()));
            nombre_red.set_text(&format!("Conectar a «{}»", wifi.nombre));
            error.set_text("");
            if wifi.segura && !wifi.conocida {
                revelar.set_reveal_child(true);
                clave.grab_focus();
            } else {
                revelar.set_reveal_child(false);
                probar(None);
            }
        });
    }
    {
        let (para_boton, clave_c) = (probar.clone(), clave.clone());
        conectar.connect_clicked(move |_| para_boton(Some(clave_c.text().to_string())));
        clave.connect_activate(move |entrada| probar(Some(entrada.text().to_string())));
    }

    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 10);
    pagina.add_css_class("bienvenida-pagina");
    pagina.append(&estado);
    pagina.append(&marco);
    pagina.append(&revelar);
    (pagina.upcast(), Rc::new(move || pintar(true)))
}

fn etiqueta(texto: &str, clase: &str) -> gtk::Label {
    let etiqueta = gtk::Label::new(Some(texto));
    etiqueta.add_css_class(clase);
    etiqueta.set_xalign(0.0);
    etiqueta.set_wrap(true);
    etiqueta
}
