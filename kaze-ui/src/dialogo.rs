//! Diálogos dentro de la ventana: "Cambiar nombre", "¿Eliminar para siempre?",
//! "Propiedades"… Oscurecen la ventana y piden una respuesta. Esc o clic fuera cancela.

use std::{cell::RefCell, rc::Rc, time::Duration};

use gtk::{gdk, glib, prelude::*};

#[derive(Clone)]
pub struct Dialogos {
    i: Rc<Interior>,
}

struct Interior {
    velo: gtk::Box,
    tarjeta: gtk::Box,
    foco_previo: RefCell<Option<gtk::Widget>>,
}

impl Dialogos {
    /// Los diálogos se pondrán encima de todo lo que haya en `superposicion`.
    pub fn en(superposicion: &gtk::Overlay) -> Self {
        let velo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        velo.add_css_class("kaze-velo");
        velo.set_visible(false);
        let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 0);
        tarjeta.add_css_class("kaze-dialogo");
        tarjeta.set_halign(gtk::Align::Center);
        tarjeta.set_valign(gtk::Align::Center);
        tarjeta.set_vexpand(true);
        tarjeta.set_size_request(420, -1);
        velo.append(&tarjeta);
        superposicion.add_overlay(&velo);

        let dialogos = Dialogos {
            i: Rc::new(Interior {
                velo,
                tarjeta,
                foco_previo: RefCell::new(None),
            }),
        };

        // Esc cancela
        let teclas = gtk::EventControllerKey::new();
        teclas.set_propagation_phase(gtk::PropagationPhase::Capture);
        let d = dialogos.clone();
        teclas.connect_key_pressed(move |_, tecla, _, _| {
            if tecla == gdk::Key::Escape {
                d.cerrar();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialogos.i.velo.add_controller(teclas);

        // Clic fuera de la tarjeta: cancelar
        let clic = gtk::GestureClick::new();
        let d = dialogos.clone();
        clic.connect_pressed(move |_, _, x, y| {
            let velo = &d.i.velo;
            let tocado = velo.pick(x, y, gtk::PickFlags::DEFAULT);
            if tocado.as_ref() == Some(velo.upcast_ref()) {
                d.cerrar();
            }
        });
        dialogos.i.velo.add_controller(clic);
        dialogos
    }

    pub fn abierto(&self) -> bool {
        self.i.velo.is_visible()
    }

    /// Pide un texto (ej. el nombre nuevo). `seleccionar_hasta` marca hasta qué letra queda
    /// seleccionado (-1 = todo). Si `al_aceptar` devuelve un error, se enseña y no se cierra.
    pub fn pedir_texto(
        &self,
        titulo: &str,
        inicial: &str,
        seleccionar_hasta: i32,
        boton: &str,
        al_aceptar: impl Fn(&str) -> Result<(), String> + 'static,
    ) {
        let cuerpo = self.preparar(titulo);
        let entrada = gtk::Entry::builder().text(inicial).hexpand(true).build();
        entrada.add_css_class("kaze-entrada");
        let error = gtk::Label::new(None);
        error.add_css_class("kaze-error");
        error.set_xalign(0.0);
        error.set_wrap(true);
        error.set_visible(false);
        cuerpo.append(&entrada);
        cuerpo.append(&error);

        let al_aceptar = Rc::new(al_aceptar);
        let aceptar = {
            let d = self.clone();
            let entrada = entrada.clone();
            let error = error.clone();
            let al_aceptar = al_aceptar.clone();
            move || match al_aceptar(&entrada.text()) {
                Ok(()) => d.cerrar(),
                Err(mensaje) => {
                    error.set_text(&mensaje);
                    error.set_visible(true);
                    entrada.grab_focus();
                }
            }
        };
        let aceptar = Rc::new(aceptar);
        let a = aceptar.clone();
        entrada.connect_activate(move |_| a());
        self.botones(&[("Cancelar", Estilo::Normal, None), (boton, Estilo::Principal, Some(aceptar))]);
        self.abrir();
        entrada.grab_focus();
        entrada.select_region(0, seleccionar_hasta);
    }

    /// Pregunta "¿seguro?". Con `peligro`, el botón sale en rojo (eliminar para siempre…).
    pub fn confirmar(&self, titulo: &str, texto: &str, boton: &str, peligro: bool, al_aceptar: impl Fn() + 'static) {
        let cuerpo = self.preparar(titulo);
        let etiqueta = gtk::Label::new(Some(texto));
        etiqueta.set_wrap(true);
        etiqueta.set_xalign(0.0);
        etiqueta.add_css_class("kaze-dialogo-texto");
        cuerpo.append(&etiqueta);
        let d = self.clone();
        let accion: Rc<dyn Fn()> = Rc::new(move || {
            d.cerrar();
            al_aceptar();
        });
        let estilo = if peligro { Estilo::Peligro } else { Estilo::Principal };
        let principal = self.botones(&[("Cancelar", Estilo::Normal, None), (boton, estilo, Some(accion))]);
        self.abrir();
        if let Some(principal) = principal {
            principal.grab_focus();
        }
    }

    /// Enseña algo (por ejemplo, las propiedades de un archivo) con un botón "Cerrar".
    pub fn informar(&self, titulo: &str, contenido: &impl IsA<gtk::Widget>) {
        let cuerpo = self.preparar(titulo);
        cuerpo.append(contenido);
        let cerrar = self.botones(&[("Cerrar", Estilo::Principal, None)]);
        self.abrir();
        if let Some(cerrar) = cerrar {
            cerrar.grab_focus();
        }
    }

    pub fn cerrar(&self) {
        if !self.abierto() {
            return;
        }
        self.i.tarjeta.remove_css_class("abierto");
        self.i.velo.set_visible(false);
        if let Some(foco) = self.i.foco_previo.take() {
            foco.grab_focus();
        }
    }

    // ───────────── Piezas ─────────────

    /// Vacía la tarjeta, pone el título y devuelve la caja del contenido.
    fn preparar(&self, titulo: &str) -> gtk::Box {
        while let Some(hijo) = self.i.tarjeta.first_child() {
            self.i.tarjeta.remove(&hijo);
        }
        let etiqueta = gtk::Label::new(Some(titulo));
        etiqueta.add_css_class("kaze-dialogo-titulo");
        etiqueta.set_xalign(0.0);
        self.i.tarjeta.append(&etiqueta);
        let cuerpo = gtk::Box::new(gtk::Orientation::Vertical, 8);
        cuerpo.add_css_class("kaze-dialogo-cuerpo");
        self.i.tarjeta.append(&cuerpo);
        cuerpo
    }

    /// Los botones de abajo. Sin acción, el botón solo cierra. Devuelve el último (el principal).
    fn botones(&self, botones: &[Boton]) -> Option<gtk::Button> {
        let fila = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        fila.add_css_class("kaze-dialogo-botones");
        fila.set_halign(gtk::Align::End);
        let mut ultimo = None;
        for (texto, estilo, accion) in botones {
            let boton = gtk::Button::with_label(texto);
            boton.add_css_class(match estilo {
                Estilo::Normal => "boton-secundario",
                Estilo::Principal => "boton-principal",
                Estilo::Peligro => "boton-peligro",
            });
            let d = self.clone();
            let accion = accion.clone();
            boton.connect_clicked(move |_| match &accion {
                Some(accion) => accion(),
                None => d.cerrar(),
            });
            fila.append(&boton);
            ultimo = Some(boton);
        }
        self.i.tarjeta.append(&fila);
        ultimo
    }

    fn abrir(&self) {
        if !self.abierto() {
            let foco = self.i.velo.root().and_then(|raiz| raiz.focus());
            self.i.foco_previo.replace(foco);
        }
        self.i.velo.set_visible(true);
        let tarjeta = self.i.tarjeta.clone();
        glib::timeout_add_local_once(Duration::from_millis(16), move || tarjeta.add_css_class("abierto"));
    }
}

/// Un botón de abajo: texto, estilo y qué hace (sin acción, solo cierra).
type Boton<'a> = (&'a str, Estilo, Option<Rc<dyn Fn()>>);

#[derive(Clone, Copy)]
enum Estilo {
    Normal,
    Principal,
    Peligro,
}
