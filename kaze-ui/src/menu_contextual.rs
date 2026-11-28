//! El menú de click derecho de Kaze: entradas con icono y atajo, separadores y submenús.
//!
//! Es una capa transparente con el menú dibujado donde hiciste clic. Así, un clic
//! fuera lo cierra (como en Windows), y los submenús salen a la derecha o a la
//! izquierda según quepan. La capa puede ser:
//! - una ventana que cubre la pantalla (la shell: escritorio, barra…), o
//! - una capa dentro de la ventana de una app (Archivos), sin depender de nadie.
//!
//! Teclado: flechas para moverse, → abre un submenú, ← lo cierra, Intro elige, Esc cierra.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use gtk::{gdk, glib, graphene, prelude::*};

/// Lo que se espera antes de abrir un submenú al pasar el ratón por encima.
const ESPERA_SUBMENU: Duration = Duration::from_millis(120);

/// La marca a la izquierda de una entrada.
#[derive(Clone, Copy, PartialEq)]
pub enum Marca {
    Ninguna,
    /// Una opción elegida entre varias (un puntito)
    Punto,
    /// Una opción activada (✓)
    Check,
}

#[derive(Clone)]
pub enum Entrada {
    Accion {
        texto: String,
        icono: Option<&'static str>,
        atajo: Option<&'static str>,
        activa: bool,
        marca: Marca,
        al_pulsar: Rc<dyn Fn()>,
    },
    Submenu {
        texto: String,
        icono: Option<&'static str>,
        entradas: Vec<Entrada>,
    },
    Separador,
}

impl Entrada {
    pub fn accion(texto: &str, icono: Option<&'static str>, al_pulsar: impl Fn() + 'static) -> Self {
        Entrada::Accion {
            texto: texto.into(),
            icono,
            atajo: None,
            activa: true,
            marca: Marca::Ninguna,
            al_pulsar: Rc::new(al_pulsar),
        }
    }

    pub fn submenu(texto: &str, icono: Option<&'static str>, entradas: Vec<Entrada>) -> Self {
        Entrada::Submenu {
            texto: texto.into(),
            icono,
            entradas,
        }
    }

    /// El atajo de teclado que se muestra a la derecha (ej. "F2").
    pub fn atajo(mut self, nuevo: &'static str) -> Self {
        if let Entrada::Accion { atajo, .. } = &mut self {
            *atajo = Some(nuevo);
        }
        self
    }

    /// Desactivada (en gris) si `apagar` es true.
    pub fn desactivada_si(mut self, apagar: bool) -> Self {
        if let Entrada::Accion { activa, .. } = &mut self {
            *activa = !apagar;
        }
        self
    }

    pub fn marcada(mut self, nueva: Marca, si: bool) -> Self {
        if let Entrada::Accion { marca, .. } = &mut self
            && si
        {
            *marca = nueva;
        }
        self
    }
}

#[derive(Clone)]
pub struct MenuContextual {
    interior: Rc<Interior>,
}

/// Dónde vive el menú.
enum Anfitrion {
    /// Una ventana propia que cubre la pantalla (la prepara quien crea el menú)
    Ventana(gtk::Window),
    /// Una capa dentro de una ventana: se enseña y se esconde la propia capa
    Capa { foco_previo: RefCell<Option<gtk::Widget>> },
}

struct Interior {
    anfitrion: Anfitrion,
    fijo: gtk::Fixed,
    principal: RefCell<Option<gtk::Box>>,
    submenu: RefCell<Option<(gtk::Box, gtk::Button)>>,
    /// Hasta dónde puede llegar el menú (ancho y alto de la zona libre)
    limites: Cell<(f64, f64)>,
    /// Submenú esperando para abrirse (al pasar el ratón)
    espera: RefCell<Option<glib::SourceId>>,
}

impl MenuContextual {
    /// Menú en una ventana que cubre la pantalla. La ventana ya viene preparada
    /// (en la shell, con layer-shell); el menú solo pone su contenido.
    pub fn en_ventana(ventana: &impl IsA<gtk::Window>) -> Self {
        let ventana = ventana.clone().upcast::<gtk::Window>();
        ventana.add_css_class("contextual-ventana");
        let fijo = gtk::Fixed::new();
        ventana.set_child(Some(&fijo));
        Self::crear(Anfitrion::Ventana(ventana), fijo)
    }

    /// Menú dentro de una ventana de app: se pone encima de todo lo que haya en `superposicion`.
    pub fn en_capa(superposicion: &gtk::Overlay) -> Self {
        let fijo = gtk::Fixed::new();
        fijo.add_css_class("contextual-capa");
        fijo.set_visible(false);
        fijo.set_focusable(true);
        superposicion.add_overlay(&fijo);
        Self::crear(
            Anfitrion::Capa {
                foco_previo: RefCell::new(None),
            },
            fijo,
        )
    }

    fn crear(anfitrion: Anfitrion, fijo: gtk::Fixed) -> Self {
        let menu = MenuContextual {
            interior: Rc::new(Interior {
                anfitrion,
                fijo,
                principal: RefCell::new(None),
                submenu: RefCell::new(None),
                limites: Cell::new((800.0, 600.0)),
                espera: RefCell::new(None),
            }),
        };
        menu.conectar();
        menu
    }

    pub fn abierto(&self) -> bool {
        match &self.interior.anfitrion {
            Anfitrion::Ventana(ventana) => ventana.is_visible(),
            Anfitrion::Capa { .. } => self.interior.fijo.is_visible(),
        }
    }

    fn conectar(&self) {
        // Clic fuera del menú (con cualquier botón): cerrar
        let clic = gtk::GestureClick::builder().button(0).build();
        let menu = self.clone();
        clic.connect_pressed(move |_, _, x, y| {
            let fijo = &menu.interior.fijo;
            let tocado = fijo.pick(x, y, gtk::PickFlags::DEFAULT);
            if tocado.is_none() || tocado.as_ref() == Some(fijo.upcast_ref()) {
                menu.cerrar();
            }
        });
        self.interior.fijo.add_controller(clic);

        // Teclado: Esc, → y ←
        let teclas = gtk::EventControllerKey::new();
        teclas.set_propagation_phase(gtk::PropagationPhase::Capture);
        let menu = self.clone();
        teclas.connect_key_pressed(move |_, tecla, _, _| menu.tecla(tecla));
        match &self.interior.anfitrion {
            Anfitrion::Ventana(ventana) => ventana.add_controller(teclas),
            Anfitrion::Capa { .. } => self.interior.fijo.add_controller(teclas),
        }
    }

    fn foco(&self) -> Option<gtk::Widget> {
        self.interior.fijo.root().and_then(|raiz| raiz.focus())
    }

    fn tecla(&self, tecla: gdk::Key) -> glib::Propagation {
        if !self.abierto() {
            return glib::Propagation::Proceed;
        }
        let foco = self.foco();
        let submenu = self.interior.submenu.borrow().clone();
        let en_submenu = match (&foco, &submenu) {
            (Some(foco), Some((panel, _))) => foco.is_ancestor(panel),
            _ => false,
        };
        match tecla {
            gdk::Key::Escape => {
                if let (true, Some((_, padre))) = (en_submenu, submenu) {
                    self.cerrar_submenu();
                    padre.grab_focus();
                } else {
                    self.cerrar();
                }
                glib::Propagation::Stop
            }
            gdk::Key::Left if en_submenu => {
                if let Some((_, padre)) = submenu {
                    self.cerrar_submenu();
                    padre.grab_focus();
                }
                glib::Propagation::Stop
            }
            gdk::Key::Right if !en_submenu => {
                // Si la entrada con el foco tiene submenú, se abre y se entra en él
                if let Some(boton) = foco.and_then(|f| f.downcast::<gtk::Button>().ok())
                    && boton.has_css_class("con-submenu")
                {
                    boton.emit_clicked();
                    if let Some((panel, _)) = self.interior.submenu.borrow().as_ref() {
                        panel.child_focus(gtk::DirectionType::TabForward);
                    }
                }
                glib::Propagation::Stop
            }
            // Con el menú abierto y sin nada marcado, las flechas entran en el menú
            gdk::Key::Down | gdk::Key::Up
                if foco
                    .as_ref()
                    .map(|f| !f.is_ancestor(&self.interior.fijo))
                    .unwrap_or(true) =>
            {
                if let Some(panel) = self.interior.principal.borrow().as_ref() {
                    panel.child_focus(gtk::DirectionType::TabForward);
                }
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    }

    /// Abre el menú en (x, y). `limites` es el tamaño de la zona donde tiene que caber
    /// (si es None, la zona que ocupa la capa).
    pub fn mostrar(&self, x: f64, y: f64, limites: Option<(f64, f64)>, entradas: Vec<Entrada>) {
        self.cerrar_submenu();
        if let Some(viejo) = self.interior.principal.take() {
            self.interior.fijo.remove(&viejo);
        }
        let limites = limites.unwrap_or_else(|| {
            let zona = self.interior.fijo.parent().unwrap_or_else(|| self.interior.fijo.clone().upcast());
            (zona.width() as f64, zona.height() as f64)
        });
        self.interior.limites.set(limites);

        let panel = self.construir_panel(&entradas, true);
        let (ancho, alto) = tamano(&panel);
        let (x, y) = encajar(x, y, ancho, alto, limites);
        self.interior.fijo.put(&panel, x, y);
        *self.interior.principal.borrow_mut() = Some(panel.clone());

        match &self.interior.anfitrion {
            Anfitrion::Ventana(ventana) => ventana.present(),
            Anfitrion::Capa { foco_previo } => {
                // Apuntamos dónde estaba el foco para devolverlo al cerrar
                if !self.interior.fijo.is_visible() {
                    foco_previo.replace(self.foco());
                }
                self.interior.fijo.set_visible(true);
                self.interior.fijo.grab_focus();
            }
        }
        // La animación de entrada: en el siguiente fotograma pasa a "abierto"
        glib::timeout_add_local_once(Duration::from_millis(16), move || panel.add_css_class("abierto"));
    }

    /// Esconde el menú. Los paneles se quitan al abrirlo la próxima vez: quitarlos
    /// ahora, mientras GTK aún procesa el clic que lo cierra, deja la ventana sin
    /// recibir ratón ni teclado.
    pub fn cerrar(&self) {
        self.cancelar_espera();
        match &self.interior.anfitrion {
            Anfitrion::Ventana(ventana) => ventana.set_visible(false),
            Anfitrion::Capa { foco_previo } => {
                if !self.interior.fijo.is_visible() {
                    return;
                }
                self.interior.fijo.set_visible(false);
                if let Some(foco) = foco_previo.take() {
                    foco.grab_focus();
                }
            }
        }
    }

    /// Abre el menú debajo de un widget (para botones con desplegable, como "Nuevo ▾").
    pub fn mostrar_bajo(&self, widget: &impl IsA<gtk::Widget>, entradas: Vec<Entrada>) {
        let Some(caja) = widget.compute_bounds(&self.interior.fijo) else { return };
        self.mostrar(caja.x() as f64, (caja.y() + caja.height()) as f64 + 4.0, None, entradas);
    }

    /// Abre el menú en un punto de `widget` (sus coordenadas pasan a las de la capa).
    pub fn mostrar_en(&self, widget: &impl IsA<gtk::Widget>, x: f64, y: f64, entradas: Vec<Entrada>) {
        let punto = widget
            .compute_point(&self.interior.fijo, &graphene::Point::new(x as f32, y as f32))
            .unwrap_or_else(|| graphene::Point::new(x as f32, y as f32));
        self.mostrar(punto.x() as f64, punto.y() as f64, None, entradas);
    }

    fn cancelar_espera(&self) {
        if let Some(espera) = self.interior.espera.take() {
            espera.remove();
        }
    }

    fn cerrar_submenu(&self) {
        if let Some((panel, padre)) = self.interior.submenu.take() {
            padre.remove_css_class("desplegada");
            self.interior.fijo.remove(&panel);
        }
    }

    fn construir_panel(&self, entradas: &[Entrada], es_principal: bool) -> gtk::Box {
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 1);
        panel.add_css_class("contextual-panel");
        let hay_iconos = entradas.iter().any(|e| match e {
            Entrada::Accion { icono, marca, .. } => icono.is_some() || *marca != Marca::Ninguna,
            Entrada::Submenu { icono, .. } => icono.is_some(),
            Entrada::Separador => false,
        });

        for entrada in entradas {
            match entrada {
                Entrada::Separador => {
                    let raya = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                    raya.add_css_class("contextual-separador");
                    panel.append(&raya);
                }
                Entrada::Accion {
                    texto,
                    icono,
                    atajo,
                    activa,
                    marca,
                    al_pulsar,
                } => {
                    let fila = fila(texto, *icono, *marca, hay_iconos);
                    if let Some(atajo) = atajo {
                        let etiqueta = gtk::Label::new(Some(atajo));
                        etiqueta.add_css_class("contextual-atajo");
                        fila.append(&etiqueta);
                    }
                    let boton = gtk::Button::builder().child(&fila).sensitive(*activa).build();
                    boton.add_css_class("contextual-entrada");
                    let menu = self.clone();
                    let al_pulsar = al_pulsar.clone();
                    boton.connect_clicked(move |_| {
                        // Primero se cierra (el teclado vuelve a donde estaba) y luego se hace
                        menu.cerrar();
                        let al_pulsar = al_pulsar.clone();
                        glib::idle_add_local_once(move || al_pulsar());
                    });
                    if es_principal {
                        // Pasar por una entrada normal cierra el submenú abierto
                        let menu = self.clone();
                        let encima = gtk::EventControllerMotion::new();
                        encima.connect_enter(move |_, _, _| {
                            menu.cancelar_espera();
                            menu.cerrar_submenu();
                        });
                        boton.add_controller(encima);
                    }
                    panel.append(&boton);
                }
                Entrada::Submenu { texto, icono, entradas } => {
                    let fila = fila(texto, *icono, Marca::Ninguna, hay_iconos);
                    let flecha = gtk::Label::new(Some("›"));
                    flecha.add_css_class("contextual-flecha");
                    fila.append(&flecha);
                    let boton = gtk::Button::builder().child(&fila).build();
                    boton.add_css_class("contextual-entrada");
                    boton.add_css_class("con-submenu");

                    let menu = self.clone();
                    let hijas = entradas.clone();
                    boton.connect_clicked(move |boton| menu.abrir_submenu(boton, &hijas));

                    // Al pasar el ratón por encima, se abre solo tras un momento
                    let menu = self.clone();
                    let hijas = entradas.clone();
                    let encima = gtk::EventControllerMotion::new();
                    let boton_debil = boton.downgrade();
                    encima.connect_enter(move |_, _, _| {
                        menu.cancelar_espera();
                        let menu_espera = menu.clone();
                        let hijas = hijas.clone();
                        let boton_debil = boton_debil.clone();
                        let espera = glib::timeout_add_local_once(ESPERA_SUBMENU, move || {
                            menu_espera.interior.espera.take();
                            if let Some(boton) = boton_debil.upgrade() {
                                menu_espera.abrir_submenu(&boton, &hijas);
                            }
                        });
                        *menu.interior.espera.borrow_mut() = Some(espera);
                    });
                    boton.add_controller(encima);
                    panel.append(&boton);
                }
            }
        }
        panel
    }

    fn abrir_submenu(&self, padre: &gtk::Button, entradas: &[Entrada]) {
        // Si ya está abierto este mismo, no hacemos nada
        if let Some((_, abierto)) = self.interior.submenu.borrow().as_ref()
            && abierto == padre
        {
            return;
        }
        self.cerrar_submenu();
        let Some(principal) = self.interior.principal.borrow().clone() else { return };
        let fijo = &self.interior.fijo;
        let (Some(caja_panel), Some(caja_boton)) = (principal.compute_bounds(fijo), padre.compute_bounds(fijo)) else {
            return;
        };

        let panel = self.construir_panel(entradas, false);
        let (ancho, alto) = tamano(&panel);
        let (limite_ancho, limite_alto) = self.interior.limites.get();
        // A la derecha si cabe; si no, a la izquierda
        let derecha = (caja_panel.x() + caja_panel.width()) as f64 - 4.0;
        let x = if derecha + ancho <= limite_ancho {
            derecha
        } else {
            (caja_panel.x() as f64 - ancho + 4.0).max(0.0)
        };
        let y = (caja_boton.y() as f64 - 6.0).min(limite_alto - alto).max(0.0);
        fijo.put(&panel, x, y);
        padre.add_css_class("desplegada");
        *self.interior.submenu.borrow_mut() = Some((panel.clone(), padre.clone()));
        glib::timeout_add_local_once(Duration::from_millis(16), move || panel.add_css_class("abierto"));
    }
}

/// El contenido de una entrada: [icono o marca] texto (y luego atajo o flecha).
fn fila(texto: &str, icono: Option<&'static str>, marca: Marca, hueco_icono: bool) -> gtk::Box {
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    if hueco_icono {
        let hueco = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        hueco.set_size_request(16, 16);
        hueco.set_valign(gtk::Align::Center);
        // Siempre 16 px: así todos los textos quedan alineados
        hueco.set_hexpand(false);
        match marca {
            Marca::Punto => {
                let punto = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                punto.add_css_class("contextual-punto");
                punto.set_halign(gtk::Align::Center);
                punto.set_valign(gtk::Align::Center);
                hueco.set_halign(gtk::Align::Center);
                hueco.append(&punto);
            }
            Marca::Check => {
                let check = gtk::Label::new(Some("✓"));
                check.add_css_class("contextual-check");
                check.set_size_request(16, -1);
                hueco.append(&check);
            }
            Marca::Ninguna => {
                if let Some(nombre) = icono {
                    hueco.append(&crate::iconos::imagen(nombre, 16));
                }
            }
        }
        fila.append(&hueco);
    }
    let etiqueta = gtk::Label::new(Some(texto));
    etiqueta.set_halign(gtk::Align::Start);
    etiqueta.set_hexpand(true);
    fila.append(&etiqueta);
    fila
}

/// Tamaño que quiere ocupar un widget.
fn tamano(widget: &impl IsA<gtk::Widget>) -> (f64, f64) {
    let (_, ancho, _, _) = widget.measure(gtk::Orientation::Horizontal, -1);
    let (_, alto, _, _) = widget.measure(gtk::Orientation::Vertical, ancho);
    (ancho as f64, alto as f64)
}

/// Mueve el menú para que quepa: si no cabe a la derecha, sale a la izquierda del
/// ratón; si no cabe abajo, sale hacia arriba (como en Windows).
fn encajar(x: f64, y: f64, ancho: f64, alto: f64, (limite_ancho, limite_alto): (f64, f64)) -> (f64, f64) {
    let x = if x + ancho > limite_ancho { (x - ancho).max(0.0) } else { x };
    let y = if y + alto > limite_alto { (y - alto).max(0.0) } else { y };
    (x, y)
}

#[cfg(test)]
mod pruebas {
    use super::encajar;

    #[test]
    fn el_menu_siempre_cabe() {
        // Cabe tal cual
        assert_eq!(encajar(100.0, 100.0, 200.0, 300.0, (1280.0, 752.0)), (100.0, 100.0));
        // Muy a la derecha: sale a la izquierda del ratón
        assert_eq!(encajar(1200.0, 100.0, 200.0, 300.0, (1280.0, 752.0)), (1000.0, 100.0));
        // Muy abajo: sale hacia arriba
        assert_eq!(encajar(100.0, 700.0, 200.0, 300.0, (1280.0, 752.0)), (100.0, 400.0));
    }
}
