//! Los widgets del escritorio: tarjetas encima del fondo y debajo de las ventanas
//! (reloj, tiempo, música, sistema, calendario y notas), con las que se puede
//! interactuar.
//!
//! - Se activan y desactivan en Configuración → Widgets, o con click derecho.
//! - **Modo colocar** (click derecho en el escritorio → Editar widgets): los widgets
//!   se arrastran a donde quieras. Se pegan como imanes a los bordes de la pantalla,
//!   al centro y a los otros widgets (con guías que lo enseñan), y arriba sale una
//!   barra para añadir o quitar widgets. Esc o "Listo" para terminar.
//! - Se guarda dónde está cada uno como una proporción de la pantalla: si cambias la
//!   resolución, siguen en su sitio. Los que no has movido se colocan solos a la
//!   derecha, sin tapar los iconos del escritorio.

pub mod ajustes;
mod calendario;
mod comun;
mod musica;
mod notas;
pub(crate) mod pagina;
mod reloj;
mod sistema;
pub mod tiempo;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{graphene, prelude::*};
use kaze_ui::menu_contextual::Entrada;

use crate::personalizar::{Pagina, Personalizar};
use ajustes::Id;

pub use calendario::crear as calendario;
pub use comun::fecha_larga;

/// Distancia a los bordes de la pantalla de los widgets que se colocan solos.
const MARGEN: f64 = 24.0;
/// Hueco entre dos widgets.
const HUECO: f64 = 16.0;
/// Espacio alrededor de cada tarjeta (para el botón de quitar y el borde de colocar).
const BORDE: f64 = 12.0;
/// A cuántos píxeles empieza a tirar el imán.
const IMAN: f64 = 10.0;

/// Una línea guía mientras arrastras: vertical (x) u horizontal (y).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Guia {
    Vertical(f64),
    Horizontal(f64),
}

/// El widget que se arrastra: dónde estaba la tarjeta y dónde estaba su marco en pantalla.
type Arrastre = (Id, (f64, f64), (f64, f64));

struct Pieza {
    id: Id,
    marco: gtk::Overlay,
    /// Dónde está la tarjeta (esquina de arriba a la izquierda)
    pos: Cell<(f64, f64)>,
}

#[derive(Clone)]
pub struct Widgets {
    i: Rc<Interior>,
}

struct Interior {
    capas: gtk::Overlay,
    guias: gtk::DrawingArea,
    lineas: RefCell<Vec<Guia>>,
    area: Cell<(f64, f64)>,
    piezas: RefCell<Vec<Rc<Pieza>>>,
    editando: Cell<bool>,
    barra: gtk::Revealer,
    caja_barra: gtk::Box,
    galeria: gtk::Revealer,
    fichas: RefCell<Vec<(Id, gtk::Button)>>,
    boton_anadir: gtk::Button,
    arrastrando: RefCell<Option<Arrastre>>,
    personalizar: Personalizar,
    /// Para que el escritorio aparte sus iconos cuando los widgets se mueven
    al_recolocar: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Widgets {
    /// Pone los widgets en el escritorio (`capas` es la superposición del escritorio).
    pub fn nuevos(capas: &gtk::Overlay, personalizar: Personalizar) -> Self {
        let guias = gtk::DrawingArea::new();
        guias.set_can_target(false);
        capas.add_overlay(&guias);

        let (barra, caja_barra, galeria, boton_anadir) = barra_edicion();
        capas.add_overlay(&barra);

        let widgets = Widgets {
            i: Rc::new(Interior {
                capas: capas.clone(),
                guias,
                lineas: RefCell::new(Vec::new()),
                area: Cell::new((0.0, 0.0)),
                piezas: RefCell::new(Vec::new()),
                editando: Cell::new(false),
                barra,
                caja_barra,
                galeria,
                fichas: RefCell::new(Vec::new()),
                boton_anadir,
                arrastrando: RefCell::new(None),
                personalizar,
                al_recolocar: RefCell::new(None),
            }),
        };
        widgets.conectar();
        widgets.sincronizar();
        widgets
    }

    fn conectar(&self) {
        // Las guías del imán
        let debil = Rc::downgrade(&self.i);
        self.i.guias.set_draw_func(move |_, cairo, ancho, alto| {
            let Some(i) = debil.upgrade() else { return };
            let (r, g, b) = comun::color_acento();
            cairo.set_source_rgba(r, g, b, 0.9);
            cairo.set_line_width(1.0);
            cairo.set_dash(&[6.0, 4.0], 0.0);
            for guia in i.lineas.borrow().iter() {
                match *guia {
                    Guia::Vertical(x) => {
                        cairo.move_to(x.round() + 0.5, 0.0);
                        cairo.line_to(x.round() + 0.5, alto as f64);
                    }
                    Guia::Horizontal(y) => {
                        cairo.move_to(0.0, y.round() + 0.5);
                        cairo.line_to(ancho as f64, y.round() + 0.5);
                    }
                }
            }
            let _ = cairo.stroke();
        });
        // El tamaño del escritorio (sin la barra de tareas)
        let yo = self.clone();
        self.i.guias.connect_resize(move |_, ancho, alto| {
            yo.i.area.set((ancho as f64, alto as f64));
            yo.colocar();
        });

        // La barra de colocar
        let botones = self.i.caja_barra.last_child().and_downcast::<gtk::Box>();
        if let Some(pastilla) = botones {
            let mut hijo = pastilla.first_child();
            while let Some(widget) = hijo {
                hijo = widget.next_sibling();
                let Ok(boton) = widget.downcast::<gtk::Button>() else { continue };
                let yo = self.clone();
                match boton.widget_name().as_str() {
                    "anadir" => boton.connect_clicked(move |_| {
                        let ver = !yo.i.galeria.reveals_child();
                        yo.i.galeria.set_reveal_child(ver);
                        marcar(&yo.i.boton_anadir, "abierto", ver);
                    }),
                    "inicial" => boton.connect_clicked(move |_| ajustes::cambiar(|a| a.posiciones.clear())),
                    _ => boton.connect_clicked(move |_| yo.salir_edicion()),
                };
            }
        }
        // Las fichas de la galería
        if let Some(rejilla) = self.i.galeria.child().and_then(|c| c.first_child()).and_downcast::<gtk::Grid>() {
            for (n, id) in Id::TODOS.into_iter().enumerate() {
                let ficha = ficha_galeria(id);
                ficha.connect_clicked(move |_| {
                    let activo = ajustes::actuales().activos.contains(&id);
                    ajustes::poner_activo(id, !activo);
                });
                rejilla.attach(&ficha, (n % 3) as i32, (n / 3) as i32, 1, 1);
                self.i.fichas.borrow_mut().push((id, ficha));
            }
        }

        let yo = self.clone();
        ajustes::al_cambiar(move |_| yo.sincronizar());
        let yo = self.clone();
        ajustes::al_pedir_edicion(move || yo.entrar_edicion());
    }

    // ───────────── Qué widgets hay ─────────────

    /// Crea los widgets activados, quita los desactivados y los coloca.
    fn sincronizar(&self) {
        let activos = ajustes::actuales().activos;
        // Quitar
        let quitar: Vec<Rc<Pieza>> = self.i.piezas.borrow().iter().filter(|p| !activos.contains(&p.id)).cloned().collect();
        for pieza in quitar {
            self.i.capas.remove_overlay(&pieza.marco);
            self.i.piezas.borrow_mut().retain(|p| p.id != pieza.id);
        }
        // Añadir
        for id in activos {
            if self.i.piezas.borrow().iter().any(|p| p.id == id) {
                continue;
            }
            let pieza = self.crear_pieza(id);
            self.i.piezas.borrow_mut().push(pieza);
        }
        for (id, ficha) in self.i.fichas.borrow().iter() {
            let activo = self.i.piezas.borrow().iter().any(|p| p.id == *id);
            marcar(ficha, "activa", activo);
            if let Some(estado) = ficha.child().and_then(|c| c.first_child()).and_then(|f| f.last_child()).and_downcast::<gtk::Label>() {
                estado.set_label(if activo { "En el escritorio" } else { "Añadir" });
            }
        }
        self.colocar();
    }

    fn crear_pieza(&self, id: Id) -> Rc<Pieza> {
        let tarjeta = match id {
            Id::Reloj => reloj::crear(),
            Id::Tiempo => tiempo::crear(),
            Id::Musica => musica::crear(),
            Id::Sistema => sistema::crear(),
            Id::Calendario => calendario::crear(),
            Id::Notas => notas::crear(),
        };
        tarjeta.set_margin_start(BORDE as i32);
        tarjeta.set_margin_end(BORDE as i32);
        tarjeta.set_margin_top(BORDE as i32);
        tarjeta.set_margin_bottom(BORDE as i32);

        let marco = gtk::Overlay::new();
        marco.add_css_class("widget-marco");
        marco.set_halign(gtk::Align::Start);
        marco.set_valign(gtk::Align::Start);
        marco.set_child(Some(&tarjeta));

        // Para arrastrar en modo colocar: una capa encima de la tarjeta
        let agarre = gtk::Box::new(gtk::Orientation::Vertical, 0);
        agarre.add_css_class("widget-agarre");
        agarre.set_margin_start(BORDE as i32);
        agarre.set_margin_end(BORDE as i32);
        agarre.set_margin_top(BORDE as i32);
        agarre.set_margin_bottom(BORDE as i32);
        agarre.set_cursor_from_name(Some("grab"));
        agarre.set_visible(self.i.editando.get());
        marco.add_overlay(&agarre);

        let quitar = gtk::Button::builder().child(&kaze_ui::iconos::envuelto("cerrar", 10)).tooltip_text("Quitar").build();
        quitar.add_css_class("widget-quitar");
        quitar.set_halign(gtk::Align::Start);
        quitar.set_valign(gtk::Align::Start);
        quitar.set_visible(self.i.editando.get());
        quitar.connect_clicked(move |_| ajustes::poner_activo(id, false));
        marco.add_overlay(&quitar);
        marcar(&marco, "editando", self.i.editando.get());

        let arrastre = gtk::GestureDrag::builder().button(1).build();
        let yo = self.clone();
        arrastre.connect_drag_begin(move |gesto, _, _| {
            gesto.set_state(gtk::EventSequenceState::Claimed);
            yo.empieza_arrastre(id);
        });
        let yo = self.clone();
        arrastre.connect_drag_update(move |_, dx, dy| yo.sigue_arrastre(dx, dy));
        let yo = self.clone();
        arrastre.connect_drag_end(move |_, _, _| yo.termina_arrastre());
        agarre.add_controller(arrastre);

        self.i.capas.add_overlay(&marco);
        // Debajo de las guías y de la barra de colocar
        marco.insert_before(&self.i.capas, Some(&self.i.guias));
        Rc::new(Pieza {
            id,
            marco,
            pos: Cell::new((-1.0, -1.0)),
        })
    }

    // ───────────── Dónde va cada uno ─────────────

    fn colocar(&self) {
        let (ancho, alto) = self.i.area.get();
        if ancho < 1.0 || alto < 1.0 {
            return;
        }
        let ajustes = ajustes::actuales();
        let arrastrando = self.i.arrastrando.borrow().map(|(id, _, _)| id);
        let piezas = self.i.piezas.borrow().clone();
        // Primero los que tienen sitio guardado; luego los demás, en un hueco libre
        let mut ocupados: Vec<(f64, f64, f64, f64)> = Vec::new();
        let mut sin_sitio = Vec::new();
        for pieza in &piezas {
            let (w, h) = pieza.id.tamano();
            if Some(pieza.id) == arrastrando {
                let (x, y) = pieza.pos.get();
                ocupados.push((x, y, w, h));
                continue;
            }
            match ajustes.posiciones.get(&pieza.id) {
                Some(&(fx, fy)) => {
                    let (x, y) = limitar(fx * (ancho - w), fy * (alto - h), w, h, ancho, alto);
                    self.mover(pieza, x, y);
                    ocupados.push((x, y, w, h));
                }
                None => sin_sitio.push(pieza.clone()),
            }
        }
        // En el orden de siempre (reloj, tiempo, música…), no en el que se activaron
        sin_sitio.sort_by_key(|p| Id::TODOS.iter().position(|i| *i == p.id));
        for pieza in sin_sitio {
            let (w, h) = pieza.id.tamano();
            let (x, y) = hueco_libre(w, h, ancho, alto, &ocupados);
            self.mover(&pieza, x, y);
            ocupados.push((x, y, w, h));
        }
        if arrastrando.is_none() {
            let aviso = self.i.al_recolocar.borrow().clone();
            if let Some(aviso) = aviso {
                aviso();
            }
        }
    }

    /// Dónde están las tarjetas (x, y, ancho, alto): ahí el escritorio no pone iconos.
    pub fn zonas(&self) -> Vec<(f64, f64, f64, f64)> {
        self.i
            .piezas
            .borrow()
            .iter()
            .filter(|p| p.pos.get().0 >= 0.0)
            .map(|p| {
                let (x, y) = p.pos.get();
                let (w, h) = p.id.tamano();
                (x, y, w, h)
            })
            .collect()
    }

    /// Llama a esta función cada vez que los widgets cambien de sitio.
    pub fn al_recolocar(&self, funcion: impl Fn() + 'static) {
        self.i.al_recolocar.replace(Some(Rc::new(funcion)));
    }

    fn mover(&self, pieza: &Pieza, x: f64, y: f64) {
        pieza.pos.set((x, y));
        pieza.marco.set_margin_start((x - BORDE).round().max(0.0) as i32);
        pieza.marco.set_margin_top((y - BORDE).round().max(0.0) as i32);
    }

    // ───────────── Modo colocar ─────────────

    pub fn editando(&self) -> bool {
        self.i.editando.get()
    }

    pub fn entrar_edicion(&self) {
        self.poner_edicion(true);
    }

    pub fn salir_edicion(&self) {
        self.poner_edicion(false);
    }

    fn poner_edicion(&self, si: bool) {
        if self.i.editando.replace(si) == si {
            return;
        }
        marcar(&self.i.capas, "editando-widgets", si);
        for pieza in self.i.piezas.borrow().iter() {
            marcar(&pieza.marco, "editando", si);
            // El agarre y el botón de quitar
            let mut hijo = pieza.marco.first_child();
            while let Some(widget) = hijo {
                hijo = widget.next_sibling();
                if widget.has_css_class("widget-agarre") || widget.has_css_class("widget-quitar") {
                    widget.set_visible(si);
                }
            }
        }
        self.i.barra.set_reveal_child(si);
        if !si {
            ajustes::terminar_edicion();
            self.i.galeria.set_reveal_child(false);
            marcar(&self.i.boton_anadir, "abierto", false);
            self.i.lineas.borrow_mut().clear();
            self.i.guias.queue_draw();
        }
    }

    fn empieza_arrastre(&self, id: Id) {
        let Some(pieza) = self.pieza(id) else { return };
        let origen = self.origen_marco(&pieza);
        self.i.arrastrando.replace(Some((id, pieza.pos.get(), origen)));
        marcar(&pieza.marco, "levantado", true);
        pieza.marco.set_cursor_from_name(Some("grabbing"));
        // Encima de los demás widgets
        pieza.marco.insert_before(&self.i.capas, Some(&self.i.guias));
    }

    fn sigue_arrastre(&self, dx: f64, dy: f64) {
        let Some((id, (x0, y0), (ox0, oy0))) = *self.i.arrastrando.borrow() else { return };
        let Some(pieza) = self.pieza(id) else { return };
        // GTK cuenta el movimiento desde el agarre, que se mueve con la tarjeta: se le suma
        // lo que ya se ha movido el marco para tener el movimiento real del ratón
        let (ox, oy) = self.origen_marco(&pieza);
        let (dx, dy) = (dx + ox - ox0, dy + oy - oy0);
        let (ancho, alto) = self.i.area.get();
        let (w, h) = id.tamano();
        let otros: Vec<(f64, f64, f64, f64)> = self
            .i
            .piezas
            .borrow()
            .iter()
            .filter(|p| p.id != id)
            .map(|p| {
                let (x, y) = p.pos.get();
                let (w, h) = p.id.tamano();
                (x, y, w, h)
            })
            .collect();
        let (x, y, guias) = iman(x0 + dx, y0 + dy, w, h, ancho, alto, &otros);
        let (x, y) = limitar(x, y, w, h, ancho, alto);
        self.mover(&pieza, x, y);
        if *self.i.lineas.borrow() != guias {
            self.i.lineas.replace(guias);
            self.i.guias.queue_draw();
        }
    }

    fn termina_arrastre(&self) {
        let Some((id, _, _)) = self.i.arrastrando.take() else { return };
        self.i.lineas.borrow_mut().clear();
        self.i.guias.queue_draw();
        let Some(pieza) = self.pieza(id) else { return };
        marcar(&pieza.marco, "levantado", false);
        pieza.marco.set_cursor(None);
        // Se guarda dónde está cada widget (no solo el movido): así los demás no se
        // recolocan solos al mover uno
        let (ancho, alto) = self.i.area.get();
        let fraccion = |valor: f64, libre: f64| if libre > 0.0 { (valor / libre).clamp(0.0, 1.0) } else { 0.0 };
        let posiciones: Vec<(Id, (f64, f64))> = self
            .i
            .piezas
            .borrow()
            .iter()
            .map(|p| {
                let (w, h) = p.id.tamano();
                let (x, y) = p.pos.get();
                (p.id, (fraccion(x, ancho - w), fraccion(y, alto - h)))
            })
            .collect();
        ajustes::cambiar(|a| a.posiciones.extend(posiciones));
    }

    /// Dónde está de verdad el marco en el escritorio (según lo que GTK ya ha colocado).
    fn origen_marco(&self, pieza: &Pieza) -> (f64, f64) {
        pieza
            .marco
            .compute_point(&self.i.capas, &graphene::Point::new(0.0, 0.0))
            .map(|p| (p.x() as f64, p.y() as f64))
            .unwrap_or((0.0, 0.0))
    }

    fn pieza(&self, id: Id) -> Option<Rc<Pieza>> {
        self.i.piezas.borrow().iter().find(|p| p.id == id).cloned()
    }

    // ───────────── Para el escritorio ─────────────

    /// El widget que hay en ese punto del escritorio.
    pub fn en(&self, x: f64, y: f64) -> Option<Id> {
        // Del de más arriba al de más abajo
        let piezas = self.i.piezas.borrow();
        let mut orden: Vec<&Rc<Pieza>> = piezas.iter().collect();
        orden.sort_by_key(|p| std::cmp::Reverse(posicion_en_capas(&self.i.capas, &p.marco)));
        orden
            .into_iter()
            .find(|p| {
                let (px, py) = p.pos.get();
                let (w, h) = p.id.tamano();
                let borde = if self.i.editando.get() { BORDE } else { 0.0 };
                x >= px - borde && x <= px + w + borde && y >= py - borde && y <= py + h + borde
            })
            .map(|p| p.id)
    }

    /// Si ese punto es de los widgets (una tarjeta o la barra de colocar): el
    /// escritorio no debe hacer nada con ese clic.
    pub fn ocupa(&self, x: f64, y: f64) -> bool {
        if self.en(x, y).is_some() {
            return true;
        }
        self.i.editando.get()
            && self
                .i
                .caja_barra
                .compute_bounds(&self.i.capas)
                .is_some_and(|caja| caja.contains_point(&graphene::Point::new(x as f32, y as f32)))
    }

    /// El menú de click derecho de un widget.
    pub fn entradas_menu(&self, id: Id) -> Vec<Entrada> {
        let mut entradas = Vec::new();
        if id == Id::Tiempo {
            entradas.push(Entrada::accion("Actualizar el tiempo", Some("actualizar"), tiempo::actualizar_ya));
            entradas.push(Entrada::Separador);
        }
        let yo = self.clone();
        entradas.push(Entrada::accion("Editar widgets", Some("mover"), move || yo.entrar_edicion()));
        entradas.push(Entrada::accion(&format!("Quitar «{}»", id.nombre()), Some("cerrar"), move || {
            ajustes::poner_activo(id, false)
        }));
        entradas.push(Entrada::Separador);
        let personalizar = self.i.personalizar.clone();
        entradas.push(Entrada::accion("Configuración de widgets", Some("widgets"), move || {
            personalizar.mostrar(Pagina::Widgets)
        }));
        entradas
    }
}

/// Posición de un hijo entre los de la superposición (los de después se ven encima).
fn posicion_en_capas(capas: &gtk::Overlay, buscado: &gtk::Overlay) -> usize {
    let mut n = 0;
    let mut hijo = capas.first_child();
    while let Some(widget) = hijo {
        if widget == *buscado.upcast_ref::<gtk::Widget>() {
            return n;
        }
        n += 1;
        hijo = widget.next_sibling();
    }
    n
}

fn marcar(widget: &impl IsA<gtk::Widget>, clase: &str, si: bool) {
    if si {
        widget.add_css_class(clase);
    } else {
        widget.remove_css_class(clase);
    }
}

/// Que la tarjeta no se salga de la pantalla.
fn limitar(x: f64, y: f64, w: f64, h: f64, ancho: f64, alto: f64) -> (f64, f64) {
    let x = x.min(ancho - w - BORDE).max(BORDE);
    let y = y.min(alto - h - BORDE).max(BORDE);
    (x, y)
}

fn se_solapan((x, y, w, h): (f64, f64, f64, f64), (ox, oy, ow, oh): (f64, f64, f64, f64)) -> bool {
    x < ox + ow + HUECO / 2.0 && ox < x + w + HUECO / 2.0 && y < oy + oh + HUECO / 2.0 && oy < y + h + HUECO / 2.0
}

/// Un sitio libre para un widget: en columnas desde la derecha, de arriba abajo.
fn hueco_libre(w: f64, h: f64, ancho: f64, alto: f64, ocupados: &[(f64, f64, f64, f64)]) -> (f64, f64) {
    const COLUMNA: f64 = 340.0;
    let mut columna = 0.0;
    loop {
        let derecha = ancho - MARGEN - columna * (COLUMNA + HUECO);
        let x = derecha - w;
        if x < MARGEN {
            break;
        }
        let mut y = MARGEN;
        while y + h <= alto - MARGEN {
            if !ocupados.iter().any(|o| se_solapan((x, y, w, h), *o)) {
                return (x, y);
            }
            y += 8.0;
        }
        columna += 1.0;
    }
    // No cabe en ningún sitio libre: arriba a la derecha (encima de otro)
    limitar(ancho - MARGEN - w, MARGEN, w, h, ancho, alto)
}

/// El imán: si la tarjeta está cerca de un borde, del centro o de otro widget, se pega.
fn iman(x: f64, y: f64, w: f64, h: f64, ancho: f64, alto: f64, otros: &[(f64, f64, f64, f64)]) -> (f64, f64, Vec<Guia>) {
    // (dónde quedaría la tarjeta, dónde se dibuja la guía)
    let mut en_x = vec![(MARGEN, MARGEN), (ancho - MARGEN - w, ancho - MARGEN), ((ancho - w) / 2.0, ancho / 2.0)];
    let mut en_y = vec![(MARGEN, MARGEN), (alto - MARGEN - h, alto - MARGEN), ((alto - h) / 2.0, alto / 2.0)];
    for &(ox, oy, ow, oh) in otros {
        en_x.extend([(ox, ox), (ox + ow - w, ox + ow), (ox + ow + HUECO, ox + ow + HUECO), (ox - HUECO - w, ox - HUECO)]);
        en_y.extend([(oy, oy), (oy + oh - h, oy + oh), (oy + oh + HUECO, oy + oh + HUECO), (oy - HUECO - h, oy - HUECO)]);
    }
    let mejor = |actual: f64, candidatos: &[(f64, f64)]| {
        candidatos
            .iter()
            .filter(|(c, _)| (c - actual).abs() <= IMAN)
            .min_by(|a, b| (a.0 - actual).abs().total_cmp(&(b.0 - actual).abs()))
            .copied()
    };
    let mut guias = Vec::new();
    let x = match mejor(x, &en_x) {
        Some((nuevo, guia)) => {
            guias.push(Guia::Vertical(guia));
            nuevo
        }
        None => x,
    };
    let y = match mejor(y, &en_y) {
        Some((nuevo, guia)) => {
            guias.push(Guia::Horizontal(guia));
            nuevo
        }
        None => y,
    };
    (x, y, guias)
}

/// La barra de arriba en modo colocar, con la galería para añadir widgets debajo.
fn barra_edicion() -> (gtk::Revealer, gtk::Box, gtk::Revealer, gtk::Button) {
    let pastilla = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    pastilla.add_css_class("widgets-edicion");
    pastilla.set_halign(gtk::Align::Center);
    let icono = kaze_ui::iconos::imagen("mover", 16);
    icono.set_margin_end(4);
    pastilla.append(&icono);
    let texto = gtk::Label::new(Some("Arrastra los widgets para colocarlos"));
    texto.add_css_class("widgets-edicion-texto");
    pastilla.append(&texto);
    let separador = gtk::Separator::new(gtk::Orientation::Vertical);
    separador.set_margin_start(8);
    separador.set_margin_end(4);
    pastilla.append(&separador);
    let boton = |nombre: &str, icono: Option<&str>, texto: &str| {
        let caja = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        if let Some(icono) = icono {
            caja.append(&kaze_ui::iconos::imagen(icono, 14));
        }
        caja.append(&gtk::Label::new(Some(texto)));
        let boton = gtk::Button::builder().child(&caja).build();
        boton.set_widget_name(nombre);
        boton.add_css_class("widgets-boton");
        boton
    };
    let anadir = boton("anadir", Some("nuevo"), "Añadir widgets");
    let inicial = boton("inicial", Some("restaurar"), "Colocación inicial");
    inicial.set_tooltip_text(Some("Vuelve a colocar los widgets como al principio"));
    let listo = boton("listo", None, "Listo");
    listo.add_css_class("sugerido");
    pastilla.append(&anadir);
    pastilla.append(&inicial);
    pastilla.append(&listo);

    let rejilla = gtk::Grid::builder().column_spacing(10).row_spacing(10).column_homogeneous(true).build();
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 10);
    panel.add_css_class("widgets-galeria");
    panel.append(&rejilla);
    let galeria = gtk::Revealer::builder()
        .transition_type(gtk::RevealerTransitionType::SlideUp)
        .transition_duration(200)
        .child(&panel)
        .build();

    // Abajo en el centro (los widgets suelen estar arriba); la galería sale hacia arriba
    let caja = gtk::Box::new(gtk::Orientation::Vertical, 10);
    caja.set_halign(gtk::Align::Center);
    caja.append(&galeria);
    caja.append(&pastilla);
    let barra = gtk::Revealer::builder()
        .transition_type(gtk::RevealerTransitionType::SlideUp)
        .transition_duration(220)
        .child(&caja)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::End)
        .margin_bottom(20)
        .build();
    (barra, caja, galeria, anadir)
}

/// Una ficha de la galería: icono, nombre, si está puesto y para qué sirve.
fn ficha_galeria(id: Id) -> gtk::Button {
    let caja = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let arriba = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let icono = kaze_ui::iconos::envuelto(id.icono(), 18);
    icono.add_css_class("widgets-ficha-icono");
    let nombre = gtk::Label::new(Some(id.nombre()));
    nombre.add_css_class("widgets-ficha-nombre");
    nombre.set_hexpand(true);
    nombre.set_xalign(0.0);
    let estado = gtk::Label::new(Some(""));
    estado.add_css_class("widgets-ficha-estado");
    arriba.append(&icono);
    arriba.append(&nombre);
    arriba.append(&estado);
    let descripcion = gtk::Label::new(Some(id.descripcion()));
    descripcion.add_css_class("widgets-ficha-texto");
    descripcion.set_wrap(true);
    descripcion.set_xalign(0.0);
    descripcion.set_max_width_chars(28);
    descripcion.set_valign(gtk::Align::Start);
    caja.append(&arriba);
    caja.append(&descripcion);
    let boton = gtk::Button::builder().child(&caja).build();
    boton.add_css_class("widgets-ficha");
    boton
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_colocan_a_la_derecha_sin_pisarse() {
        let mut ocupados = Vec::new();
        for id in [Id::Reloj, Id::Tiempo, Id::Musica, Id::Sistema] {
            let (w, h) = id.tamano();
            let (x, y) = hueco_libre(w, h, 1920.0, 1032.0, &ocupados);
            assert_eq!(x + w, 1920.0 - MARGEN, "{id:?} pegado a la derecha");
            assert!(y + h <= 1032.0 - MARGEN);
            assert!(!ocupados.iter().any(|o| se_solapan((x, y, w, h), *o)));
            ocupados.push((x, y, w, h));
        }
        // En una pantalla bajita, el que no cabe pasa a otra columna
        let mut ocupados = Vec::new();
        let mut columnas = std::collections::HashSet::new();
        for id in [Id::Reloj, Id::Tiempo, Id::Musica, Id::Sistema] {
            let (w, h) = id.tamano();
            let (x, y) = hueco_libre(w, h, 1280.0, 672.0, &ocupados);
            columnas.insert(x as i64);
            ocupados.push((x, y, w, h));
        }
        assert_eq!(columnas.len(), 2);
    }

    #[test]
    fn el_iman_pega_a_los_bordes_y_a_otros() {
        // Cerca del borde izquierdo
        let (x, y, guias) = iman(30.0, 300.0, 340.0, 150.0, 1920.0, 1032.0, &[]);
        assert_eq!((x, y), (MARGEN, 300.0));
        assert_eq!(guias, vec![Guia::Vertical(MARGEN)]);
        // Justo debajo de otro widget, alineado con él
        let otro = (1556.0, 24.0, 340.0, 148.0);
        let (x, y, _) = iman(1559.0, 24.0 + 148.0 + HUECO + 6.0, 340.0, 214.0, 1920.0, 1032.0, &[otro]);
        assert_eq!((x, y), (1556.0, 24.0 + 148.0 + HUECO));
        // Lejos de todo: se queda donde está
        let (x, y, guias) = iman(700.0, 400.0, 300.0, 200.0, 1920.0, 1032.0, &[]);
        assert_eq!((x, y), (700.0, 400.0));
        assert!(guias.is_empty());
    }
}
