//! Configuración → Widgets: cuáles se ven, colocarlos, y las opciones del tiempo y del reloj.

use std::rc::Rc;

use gtk::{glib, prelude::*};

use super::{
    ajustes::{self, Ajustes, Id, Ubicacion},
    tiempo,
};

/// La página. `al_colocar` se llama al pulsar "Colocar los widgets" (para apartar
/// la ventana de Configuración y que se vea el escritorio).
pub fn crear(al_colocar: impl Fn() + 'static) -> gtk::Box {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("ajustes-pagina");
    pagina.append(&titulo("Widgets"));
    let explicacion = nota(
        "Tarjetas en el escritorio, debajo de las ventanas: se pueden usar (pausar la música, \
         escribir una nota…) y colocar donde quieras. También con click derecho en el escritorio → Editar widgets.",
    );
    explicacion.set_margin_bottom(12);
    pagina.append(&explicacion);

    // Colocar
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    fila.add_css_class("ajustes-tarjeta");
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_hexpand(true);
    textos.append(&izquierda(gtk::Label::new(Some("Colocar los widgets"))));
    textos.append(&nota("Arrástralos a donde quieras; se pegan a los bordes y entre ellos."));
    let colocar = gtk::Button::with_label("Colocar");
    colocar.add_css_class("ajustes-opcion");
    colocar.add_css_class("elegida");
    colocar.set_valign(gtk::Align::Center);
    colocar.connect_clicked(move |_| {
        al_colocar();
        ajustes::pedir_edicion();
    });
    let inicial = gtk::Button::with_label("Colocación inicial");
    inicial.add_css_class("ajustes-opcion");
    inicial.set_valign(gtk::Align::Center);
    inicial.connect_clicked(|_| ajustes::cambiar(|a| a.posiciones.clear()));
    fila.append(&textos);
    fila.append(&inicial);
    fila.append(&colocar);
    pagina.append(&fila);

    // Cuáles
    pagina.append(&subtitulo("En el escritorio"));
    for id in Id::TODOS {
        pagina.append(&fila_widget(id));
    }

    // Tiempo
    pagina.append(&subtitulo("Tiempo"));
    pagina.append(&fila_ubicacion());
    pagina.append(&fila_opciones(
        "Grados",
        "Cómo se ven las temperaturas.",
        vec![(false, "Celsius (°C)"), (true, "Fahrenheit (°F)")],
        |a| a.fahrenheit,
        |a, v| a.fahrenheit = v,
    ));

    // Reloj
    pagina.append(&subtitulo("Reloj"));
    pagina.append(&fila_interruptor("Saludo", "«Buenas noches, …» encima de la hora.", |a| a.saludo, |a, v| a.saludo = v));
    pagina.append(&fila_interruptor("Segundos", "El reloj del escritorio enseña también los segundos.", |a| a.segundos, |a, v| {
        a.segundos = v
    }));
    pagina
}

pub(crate) fn titulo(texto: &str) -> gtk::Label {
    let etiqueta = izquierda(gtk::Label::new(Some(texto)));
    etiqueta.add_css_class("ajustes-h1");
    etiqueta
}

pub(crate) fn subtitulo(texto: &str) -> gtk::Label {
    let etiqueta = izquierda(gtk::Label::new(Some(texto)));
    etiqueta.add_css_class("ajustes-h2");
    etiqueta
}

pub(crate) fn nota(texto: &str) -> gtk::Label {
    let etiqueta = izquierda(gtk::Label::new(Some(texto)));
    etiqueta.add_css_class("ajustes-nota");
    etiqueta.set_wrap(true);
    etiqueta.set_max_width_chars(95);
    etiqueta.set_xalign(0.0);
    etiqueta
}

pub(crate) fn izquierda(etiqueta: gtk::Label) -> gtk::Label {
    etiqueta.set_halign(gtk::Align::Start);
    etiqueta.set_xalign(0.0);
    etiqueta
}

/// Una tarjeta con nombre, explicación y un interruptor que sigue a los ajustes
/// (si cambian desde el escritorio, el interruptor también).
fn tarjeta_interruptor(icono: Option<&str>, nombre: &str, detalle: &str, leer: impl Fn(&Ajustes) -> bool + 'static, poner: impl Fn(bool) + 'static) -> gtk::Box {
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    fila.add_css_class("ajustes-tarjeta");
    if let Some(icono) = icono {
        let dibujo = kaze_ui::iconos::envuelto(icono, 18);
        dibujo.add_css_class("widgets-ficha-icono");
        dibujo.set_valign(gtk::Align::Center);
        fila.append(&dibujo);
    }
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_hexpand(true);
    textos.set_valign(gtk::Align::Center);
    textos.append(&izquierda(gtk::Label::new(Some(nombre))));
    textos.append(&nota(detalle));
    let interruptor = gtk::Switch::builder().valign(gtk::Align::Center).active(leer(&ajustes::actuales())).build();
    let leer = Rc::new(leer);
    let leer_aqui = leer.clone();
    interruptor.connect_active_notify(move |interruptor| {
        if leer_aqui(&ajustes::actuales()) != interruptor.is_active() {
            poner(interruptor.is_active());
        }
    });
    let debil = interruptor.downgrade();
    ajustes::al_cambiar(move |a| {
        if let Some(interruptor) = debil.upgrade()
            && interruptor.is_active() != leer(a)
        {
            interruptor.set_active(leer(a));
        }
    });
    fila.append(&textos);
    fila.append(&interruptor);
    fila
}

fn fila_widget(id: Id) -> gtk::Box {
    tarjeta_interruptor(
        Some(id.icono()),
        id.nombre(),
        id.descripcion(),
        move |a| a.activos.contains(&id),
        move |activo| ajustes::poner_activo(id, activo),
    )
}

fn fila_interruptor(nombre: &str, detalle: &str, leer: fn(&Ajustes) -> bool, poner: fn(&mut Ajustes, bool)) -> gtk::Box {
    tarjeta_interruptor(None, nombre, detalle, leer, move |v| ajustes::cambiar(|a| poner(a, v)))
}

/// Una tarjeta con varias opciones (la elegida, resaltada).
fn fila_opciones<T: Copy + PartialEq + 'static>(
    nombre: &str,
    detalle: &str,
    opciones: Vec<(T, &str)>,
    leer: fn(&Ajustes) -> T,
    poner: fn(&mut Ajustes, T),
) -> gtk::Box {
    let fila = gtk::Box::new(gtk::Orientation::Vertical, 8);
    fila.add_css_class("ajustes-tarjeta");
    fila.append(&izquierda(gtk::Label::new(Some(nombre))));
    fila.append(&nota(detalle));
    let botones = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    botones.add_css_class("ajustes-opciones");
    let mut lista = Vec::new();
    for (valor, texto) in opciones {
        let boton = gtk::Button::with_label(texto);
        boton.add_css_class("ajustes-opcion");
        boton.connect_clicked(move |_| ajustes::cambiar(|a| poner(a, valor)));
        botones.append(&boton);
        lista.push((valor, boton.downgrade()));
    }
    let resaltar = move |a: &Ajustes| {
        for (valor, boton) in &lista {
            if let Some(boton) = boton.upgrade() {
                if *valor == leer(a) {
                    boton.add_css_class("elegida");
                } else {
                    boton.remove_css_class("elegida");
                }
            }
        }
    };
    resaltar(&ajustes::actuales());
    ajustes::al_cambiar(resaltar);
    fila.append(&botones);
    fila
}

/// La ubicación del tiempo: automática o una ciudad que buscas por su nombre.
fn fila_ubicacion() -> gtk::Box {
    let fila = gtk::Box::new(gtk::Orientation::Vertical, 8);
    fila.add_css_class("ajustes-tarjeta");
    fila.append(&izquierda(gtk::Label::new(Some("Ubicación"))));
    let explicacion = nota("");
    fila.append(&explicacion);

    let botones = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    botones.add_css_class("ajustes-opciones");
    let automatica = gtk::Button::with_label("Automática");
    automatica.add_css_class("ajustes-opcion");
    let elegir = gtk::Button::with_label("Elegir ciudad");
    elegir.add_css_class("ajustes-opcion");
    let actualizar = gtk::Button::with_label("Actualizar ahora");
    actualizar.add_css_class("ajustes-opcion");
    actualizar.connect_clicked(|_| tiempo::actualizar_ya());
    let hueco = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    hueco.set_hexpand(true);
    botones.append(&automatica);
    botones.append(&elegir);
    botones.append(&hueco);
    botones.append(&actualizar);
    fila.append(&botones);

    // Buscador de ciudades
    let buscador = gtk::Box::new(gtk::Orientation::Vertical, 6);
    buscador.set_margin_top(4);
    let entrada = gtk::SearchEntry::builder().placeholder_text("Escribe tu ciudad y pulsa Intro").build();
    let resultados = gtk::ListBox::new();
    resultados.add_css_class("widgets-ciudades");
    resultados.set_selection_mode(gtk::SelectionMode::None);
    resultados.set_visible(false);
    let estado = nota("");
    estado.set_visible(false);
    buscador.append(&entrada);
    buscador.append(&estado);
    buscador.append(&resultados);
    let revelar = gtk::Revealer::builder().child(&buscador).transition_type(gtk::RevealerTransitionType::SlideDown).build();
    fila.append(&revelar);

    automatica.connect_clicked({
        let revelar = revelar.downgrade();
        move |_| {
            ajustes::cambiar(|a| a.ubicacion = Ubicacion::Automatica);
            if let Some(r) = revelar.upgrade() {
                r.set_reveal_child(false);
            }
        }
    });
    elegir.connect_clicked({
        let (revelar, entrada) = (revelar.downgrade(), entrada.downgrade());
        move |_| {
            if let (Some(r), Some(e)) = (revelar.upgrade(), entrada.upgrade()) {
                r.set_reveal_child(true);
                e.grab_focus();
            }
        }
    });

    // Buscar al pulsar Intro
    entrada.connect_activate({
        let (resultados, estado) = (resultados.downgrade(), estado.downgrade());
        move |entrada| {
            let texto = entrada.text().to_string();
            if texto.trim().len() < 2 {
                return;
            }
            let (Some(resultados), Some(estado)) = (resultados.upgrade(), estado.upgrade()) else { return };
            estado.set_visible(true);
            estado.set_label("Buscando…");
            resultados.set_visible(false);
            glib::spawn_future_local(async move {
                let ciudades = tiempo::buscar_ciudades(&texto).await;
                while let Some(hijo) = resultados.first_child() {
                    resultados.remove(&hijo);
                }
                if ciudades.is_empty() {
                    estado.set_label("No se ha encontrado ninguna ciudad con ese nombre (o no hay conexión).");
                    return;
                }
                estado.set_visible(false);
                resultados.set_visible(true);
                for (nombre, latitud, longitud) in ciudades {
                    let boton = gtk::Button::builder().child(&izquierda(gtk::Label::new(Some(&nombre)))).build();
                    boton.add_css_class("widgets-ciudad");
                    let corto = nombre.split(" (").next().unwrap_or(&nombre).to_string();
                    let resultados_debil = resultados.downgrade();
                    boton.connect_clicked(move |_| {
                        let corto = corto.clone();
                        ajustes::cambiar(|a| a.ubicacion = Ubicacion::Ciudad { nombre: corto, latitud, longitud });
                        if let Some(r) = resultados_debil.upgrade() {
                            r.set_visible(false);
                        }
                    });
                    resultados.append(&boton);
                }
            });
        }
    });

    let pintar = {
        let (automatica, elegir, explicacion) = (automatica.downgrade(), elegir.downgrade(), explicacion.downgrade());
        move |a: &Ajustes| {
            let (Some(automatica), Some(elegir), Some(explicacion)) = (automatica.upgrade(), elegir.upgrade(), explicacion.upgrade()) else {
                return;
            };
            match &a.ubicacion {
                Ubicacion::Automatica => {
                    automatica.add_css_class("elegida");
                    elegir.remove_css_class("elegida");
                    explicacion.set_label("Se averigua por tu conexión a internet (la ciudad o una cercana).");
                }
                Ubicacion::Ciudad { nombre, .. } => {
                    elegir.add_css_class("elegida");
                    automatica.remove_css_class("elegida");
                    explicacion.set_label(&format!("El tiempo de {nombre}."));
                }
            }
        }
    };
    pintar(&ajustes::actuales());
    ajustes::al_cambiar(pintar);
    fila
}
