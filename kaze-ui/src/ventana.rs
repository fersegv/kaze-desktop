//! Las ventanas de las apps de Kaze: nuestra propia barra de título, con los botones
//! de minimizar, maximizar y cerrar a la derecha (como en Windows) o en círculos a la
//! izquierda (como en Mac), según Configuración → Ventanas. Arrastrando la barra se
//! mueve la ventana, y con doble clic se maximiza.

use gtk::prelude::*;
use kaze_ipc::BotonesVentana;

use crate::iconos;

/// Los tres botones de la derecha. Se pueden poner en cualquier barra (por ejemplo,
/// en la barra de herramientas de Archivos, que hace también de barra de título).
pub fn controles(ventana: &impl IsA<gtk::Window>) -> gtk::Box {
    let caja = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    caja.add_css_class("kaze-controles");
    caja.set_valign(gtk::Align::Center);
    // Solo con el estilo Windows (con el de Mac van los círculos de la izquierda)
    seguir_estilo(&caja, BotonesVentana::Windows);
    let ventana = ventana.clone().upcast::<gtk::Window>();

    let minimizar = control("minimizar", "Minimizar");
    let v = ventana.downgrade();
    minimizar.connect_clicked(move |_| {
        if let Some(v) = v.upgrade() {
            v.minimize();
        }
    });

    let maximizar = control("maximizar", "Maximizar");
    let v = ventana.downgrade();
    maximizar.connect_clicked(move |_| {
        if let Some(v) = v.upgrade() {
            if v.is_maximized() {
                v.unmaximize();
            } else {
                v.maximize();
            }
        }
    });
    // El icono cambia: maximizar ↔ restaurar
    let boton = maximizar.downgrade();
    ventana.connect_maximized_notify(move |v| {
        if let Some(boton) = boton.upgrade() {
            let (nombre, ayuda) = if v.is_maximized() {
                ("desmaximizar", "Restaurar")
            } else {
                ("maximizar", "Maximizar")
            };
            boton.set_child(Some(&iconos::envuelto(nombre, TAMANO_CONTROL)));
            boton.set_tooltip_text(Some(ayuda));
        }
    });

    let cerrar = control("cerrar", "Cerrar");
    cerrar.add_css_class("cerrar");
    let v = ventana.downgrade();
    cerrar.connect_clicked(move |_| {
        if let Some(v) = v.upgrade() {
            v.close();
        }
    });

    caja.append(&minimizar);
    caja.append(&maximizar);
    caja.append(&cerrar);
    // En cuanto la barra esté en pantalla: los botones también valen desde el borde
    let preparado = std::cell::Cell::new(false);
    caja.connect_realize(move |caja| {
        if !preparado.replace(true) {
            pulsar_desde_el_borde(caja);
        }
    });
    caja
}

/// Con la ventana maximizada, los botones quedan a unos píxeles del borde de la
/// pantalla. Para poder cerrarla llevando el ratón a la esquina y pulsando sin
/// apuntar (como en Windows), un clic en el hueco de encima de un botón, o entre
/// el último y el borde, cuenta para ese botón.
fn pulsar_desde_el_borde(controles: &gtk::Box) {
    let Some(barra) = controles.parent() else { return };
    let clic = gtk::GestureClick::builder()
        .button(gtk::gdk::BUTTON_PRIMARY)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    let elegido: std::rc::Rc<std::cell::RefCell<Option<gtk::Button>>> = Default::default();
    let (para_pulsar, caja, zona) = (elegido.clone(), controles.downgrade(), barra.downgrade());
    clic.connect_pressed(move |gesto, _, x, y| {
        para_pulsar.replace(None);
        let (Some(caja), Some(zona)) = (caja.upgrade(), zona.upgrade()) else { return };
        if !caja.is_visible() {
            return;
        }
        // Si el clic ha caído en un botón (o en otra cosa que se pulsa), es suyo
        let mut debajo = zona.pick(x, y, gtk::PickFlags::DEFAULT);
        while let Some(widget) = debajo {
            if widget.is::<gtk::Button>() || widget.is::<gtk::Editable>() {
                return;
            }
            if widget == zona {
                break;
            }
            debajo = widget.parent();
        }
        let mut boton = caja.first_child();
        let mut ultimo = None;
        while let Some(actual) = boton {
            boton = actual.next_sibling();
            let Some(limites) = actual.compute_bounds(&zona) else { continue };
            let (izquierda, derecha) = (limites.x() as f64, (limites.x() + limites.width()) as f64);
            if let Ok(actual) = actual.downcast::<gtk::Button>() {
                if x >= izquierda && x < derecha {
                    ultimo = Some((actual, true));
                    break;
                }
                // A la derecha del último botón: el hueco hasta el borde es suyo
                ultimo = Some((actual, x >= derecha));
            }
        }
        if let Some((boton, true)) = ultimo {
            gesto.set_state(gtk::EventSequenceState::Claimed);
            para_pulsar.replace(Some(boton));
        }
    });
    clic.connect_released(move |_, _, _, _| {
        if let Some(boton) = elegido.take() {
            boton.emit_clicked();
        }
    });
    barra.add_controller(clic);
}

/// Los tres círculos de colores de la izquierda (cerrar, minimizar, maximizar), como
/// en Mac. Solo se ven si en Configuración → Ventanas se eligen así; ponlos al
/// principio de la barra.
pub fn controles_mac(ventana: &impl IsA<gtk::Window>) -> gtk::Box {
    let caja = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    caja.add_css_class("kaze-controles-mac");
    caja.set_valign(gtk::Align::Center);
    let ventana = ventana.clone().upcast::<gtk::Window>();
    for (clase, icono, ayuda) in [
        ("cerrar", "cerrar", "Cerrar"),
        ("minimizar", "minimizar", "Minimizar"),
        ("maximizar", "maximizar", "Maximizar"),
    ] {
        let boton = gtk::Button::builder()
            .child(&iconos::envuelto(icono, 8))
            .tooltip_text(ayuda)
            .focusable(false)
            .valign(gtk::Align::Center)
            .build();
        boton.add_css_class("kaze-mac");
        boton.add_css_class(clase);
        let v = ventana.downgrade();
        boton.connect_clicked(move |_| {
            let Some(v) = v.upgrade() else { return };
            match clase {
                "cerrar" => v.close(),
                "minimizar" => v.minimize(),
                _ if v.is_maximized() => v.unmaximize(),
                _ => v.maximize(),
            }
        });
        caja.append(&boton);
    }
    seguir_estilo(&caja, BotonesVentana::Mac);
    caja
}

/// Enseña la caja solo con ese estilo de botones, y la cambia al momento si cambia.
fn seguir_estilo(caja: &gtk::Box, estilo: BotonesVentana) {
    caja.set_visible(crate::tema::apariencia_actual().ventanas.botones == estilo);
    let debil = caja.downgrade();
    crate::tema::al_cambiar_apariencia(move |apariencia| {
        if let Some(caja) = debil.upgrade() {
            caja.set_visible(apariencia.ventanas.botones == estilo);
        }
    });
}

/// Los iconos de minimizar, maximizar y cerrar, finos como en Windows.
const TAMANO_CONTROL: i32 = 12;

fn control(icono: &str, ayuda: &str) -> gtk::Button {
    let boton = gtk::Button::builder()
        .child(&iconos::envuelto(icono, TAMANO_CONTROL))
        .tooltip_text(ayuda)
        .focusable(false)
        .build();
    boton.add_css_class("kaze-control");
    boton
}

/// Una barra de título sencilla: icono, nombre y los tres botones.
pub fn barra_titulo(ventana: &impl IsA<gtk::Window>, titulo: &str, icono: Option<gtk::Image>) -> gtk::WindowHandle {
    let caja = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    caja.add_css_class("kaze-titulo");
    caja.append(&controles_mac(ventana));
    if let Some(icono) = icono {
        icono.set_pixel_size(16);
        caja.append(&icono);
    }
    let nombre = gtk::Label::new(Some(titulo));
    nombre.add_css_class("kaze-titulo-texto");
    nombre.set_hexpand(true);
    nombre.set_halign(gtk::Align::Start);
    caja.append(&nombre);
    caja.append(&controles(ventana));
    let asa = gtk::WindowHandle::new();
    asa.set_child(Some(&caja));
    asa
}
