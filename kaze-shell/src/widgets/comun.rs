//! Piezas que comparten todos los widgets: la tarjeta, los relojes internos,
//! los colores del tema para dibujar y las fechas en español.

use std::{cell::Cell, f64::consts::PI, rc::Rc, time::Duration};

use gtk::{glib, prelude::*};
use kaze_ipc::Tema;

/// Algo que tiñe una tarjeta de un color (o la deja normal con `None`).
pub type Tintador = Box<dyn Fn(Option<(f64, f64, f64)>)>;

/// La tarjeta de un widget: un fondo semitransparente con un tinte de color opcional
/// (el del tiempo que hace, o el de la carátula de la canción) y el contenido encima.
pub struct Tarjeta {
    pub raiz: gtk::Overlay,
    pub caja: gtk::Box,
    tinte: gtk::DrawingArea,
    color: Rc<Cell<Option<(f64, f64, f64)>>>,
}

impl Tarjeta {
    pub fn nueva(clase: &str, (ancho, alto): (f64, f64)) -> Self {
        let raiz = gtk::Overlay::new();
        raiz.add_css_class("widget");
        raiz.add_css_class(clase);
        raiz.set_overflow(gtk::Overflow::Hidden);
        raiz.set_size_request(ancho as i32, alto as i32);
        raiz.set_halign(gtk::Align::Start);
        raiz.set_valign(gtk::Align::Start);

        let color: Rc<Cell<Option<(f64, f64, f64)>>> = Rc::new(Cell::new(None));
        let tinte = gtk::DrawingArea::new();
        tinte.set_can_target(false);
        let color_dibujo = color.clone();
        tinte.set_draw_func(move |_, cairo, ancho, alto| {
            let Some((r, g, b)) = color_dibujo.get() else { return };
            let (ancho, alto) = (ancho as f64, alto as f64);
            let fuerza = if kaze_ui::tema::actual() == Tema::Oscuro { 1.0 } else { 0.75 };
            let degradado = gtk::cairo::LinearGradient::new(0.0, 0.0, ancho * 0.7, alto);
            degradado.add_color_stop_rgba(0.0, r, g, b, 0.42 * fuerza);
            degradado.add_color_stop_rgba(1.0, r, g, b, 0.06 * fuerza);
            cairo.set_source(&degradado).ok();
            cairo.rectangle(0.0, 0.0, ancho, alto);
            let _ = cairo.fill();
        });
        raiz.set_child(Some(&tinte));

        let caja = gtk::Box::new(gtk::Orientation::Vertical, 0);
        caja.add_css_class("widget-contenido");
        raiz.add_overlay(&caja);
        Tarjeta { raiz, caja, tinte, color }
    }

    /// Para teñir la tarjeta de un color (o dejarla normal con `None`) más tarde.
    pub fn tintador(&self) -> impl Fn(Option<(f64, f64, f64)>) + 'static {
        let (color, tinte) = (self.color.clone(), self.tinte.downgrade());
        move |nuevo| {
            if color.get() != nuevo {
                color.set(nuevo);
                if let Some(tinte) = tinte.upgrade() {
                    tinte.queue_draw();
                }
            }
        }
    }
}

/// Repite algo cada cierto tiempo mientras el widget exista. Si no se ve (escondido
/// o quitado, o tapado por un juego), no hace nada: así no gasta.
pub fn repetir<W: IsA<gtk::Widget>>(widget: &W, cada: Duration, funcion: impl Fn(&W) + 'static) {
    let debil = widget.downgrade();
    glib::timeout_add_local(cada, move || match debil.upgrade() {
        Some(widget) => {
            if widget.is_mapped() && !crate::juegos::jugando() {
                funcion(&widget);
            }
            glib::ControlFlow::Continue
        }
        None => glib::ControlFlow::Break,
    });
}

/// El color del texto de un widget (para dibujar con cairo como el texto de al lado).
pub fn color_texto(widget: &impl IsA<gtk::Widget>) -> (f64, f64, f64) {
    let c = widget.as_ref().color();
    (c.red() as f64, c.green() as f64, c.blue() as f64)
}

/// El color de énfasis elegido en Configuración, para el tema de ahora.
pub fn color_acento() -> (f64, f64, f64) {
    let apariencia = kaze_ui::tema::apariencia_actual();
    let (r, g, b) = apariencia.acento.rgb(apariencia.tema);
    (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0)
}

pub fn oscuro() -> bool {
    kaze_ui::tema::actual() == Tema::Oscuro
}

/// Un rectángulo con las esquinas redondeadas (solo el camino; luego fill o stroke).
pub fn redondeado(cairo: &gtk::cairo::Context, x: f64, y: f64, ancho: f64, alto: f64, radio: f64) {
    let radio = radio.min(ancho / 2.0).min(alto / 2.0);
    cairo.new_sub_path();
    cairo.arc(x + ancho - radio, y + radio, radio, -PI / 2.0, 0.0);
    cairo.arc(x + ancho - radio, y + alto - radio, radio, 0.0, PI / 2.0);
    cairo.arc(x + radio, y + alto - radio, radio, PI / 2.0, PI);
    cairo.arc(x + radio, y + radio, radio, PI, 1.5 * PI);
    cairo.close_path();
}

/// Una etiqueta con clases de estilo.
pub fn etiqueta(texto: &str, clases: &[&str]) -> gtk::Label {
    let etiqueta = gtk::Label::new(Some(texto));
    for clase in clases {
        etiqueta.add_css_class(clase);
    }
    etiqueta.set_xalign(0.0);
    etiqueta
}

// ───────────── Fechas en español ─────────────

pub const DIAS: [&str; 7] = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];
pub const DIAS_CORTOS: [&str; 7] = ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"];
pub const MESES: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];

/// Días que tiene un mes (1–12).
pub fn dias_del_mes(ano: i32, mes: u32) -> u32 {
    match mes {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (ano % 4 == 0 && ano % 100 != 0) || ano % 400 == 0 => 29,
        _ => 28,
    }
}

/// Día de la semana de una fecha: 0 = lunes … 6 = domingo.
pub fn dia_de_la_semana(ano: i32, mes: u32, dia: u32) -> u32 {
    // Algoritmo de Sakamoto (0 = domingo); lo pasamos a empezar en lunes
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let a = if mes < 3 { ano - 1 } else { ano };
    let domingo_cero = (a + a / 4 - a / 100 + a / 400 + T[(mes - 1) as usize] + dia as i32).rem_euclid(7);
    ((domingo_cero + 6) % 7) as u32
}

/// "domingo, 29 de noviembre"
pub fn fecha_larga(ano: i32, mes: u32, dia: u32) -> String {
    format!("{}, {} de {}", DIAS[dia_de_la_semana(ano, mes, dia) as usize], dia, MESES[(mes - 1) as usize])
}

/// La fecha de hoy: (año, mes, día).
pub fn hoy() -> (i32, u32, u32) {
    let ahora = glib::DateTime::now_local().expect("hora local");
    (ahora.year(), ahora.month() as u32, ahora.day_of_month() as u32)
}

/// Segundos desde 1970 (para saber cuánto hace de algo).
pub fn ahora_segundos() -> i64 {
    glib::real_time() / 1_000_000
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn dias_de_la_semana() {
        assert_eq!(dia_de_la_semana(2026, 11, 29), 6); // domingo
        assert_eq!(dia_de_la_semana(2026, 11, 30), 0); // lunes
        assert_eq!(dia_de_la_semana(2024, 2, 29), 3); // jueves
        assert_eq!(fecha_larga(2026, 11, 29), "domingo, 29 de noviembre");
    }

    #[test]
    fn bisiestos() {
        assert_eq!(dias_del_mes(2024, 2), 29);
        assert_eq!(dias_del_mes(2026, 2), 28);
        assert_eq!(dias_del_mes(2000, 2), 29);
        assert_eq!(dias_del_mes(1900, 2), 28);
    }
}
