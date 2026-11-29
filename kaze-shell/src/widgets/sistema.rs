//! Widget del sistema: procesador, memoria y disco en tres anillos, y cuánto
//! lleva encendido el equipo. Se lee directamente de /proc (no gasta nada).

use std::{cell::Cell, f64::consts::PI, rc::Rc, time::Duration};

use gtk::{gio, glib, prelude::*};

use super::{
    ajustes::Id,
    comun::{self, Tarjeta},
};

/// Un anillo: lo que se ve ahora y hacia dónde va (para que se mueva suave).
struct Anillo {
    dibujo: gtk::DrawingArea,
    porcentaje: gtk::Label,
    detalle: gtk::Label,
    visto: Cell<f64>,
    objetivo: Cell<f64>,
}

pub fn crear() -> gtk::Widget {
    let tarjeta = Tarjeta::nueva("widget-sistema", Id::Sistema.tamano());

    let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    cabecera.add_css_class("widget-cabecera");
    cabecera.append(&kaze_ui::iconos::imagen("chip", 14));
    let titulo = comun::etiqueta("Sistema", &["widget-titulo"]);
    titulo.set_hexpand(true);
    let encendido = comun::etiqueta("", &["widget-dim", "widget-pequeno"]);
    cabecera.append(&titulo);
    cabecera.append(&encendido);
    tarjeta.caja.append(&cabecera);

    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    fila.set_homogeneous(true);
    fila.set_vexpand(true);
    let mut anillos = Vec::new();
    for nombre in ["Procesador", "Memoria", "Disco"] {
        let columna = gtk::Box::new(gtk::Orientation::Vertical, 3);
        columna.set_valign(gtk::Align::Center);
        let dibujo = gtk::DrawingArea::new();
        dibujo.set_content_width(62);
        dibujo.set_content_height(62);
        dibujo.set_halign(gtk::Align::Center);
        let porcentaje = gtk::Label::new(Some("–"));
        porcentaje.add_css_class("sistema-porcentaje");
        let encima = gtk::Overlay::new();
        encima.set_child(Some(&dibujo));
        encima.add_overlay(&porcentaje);
        encima.set_halign(gtk::Align::Center);
        let etiqueta = gtk::Label::new(Some(nombre));
        etiqueta.add_css_class("sistema-nombre");
        let detalle = gtk::Label::new(Some(""));
        detalle.add_css_class("widget-dim");
        detalle.add_css_class("widget-pequeno");
        columna.append(&encima);
        columna.append(&etiqueta);
        columna.append(&detalle);
        fila.append(&columna);
        let anillo = Rc::new(Anillo {
            dibujo: dibujo.clone(),
            porcentaje,
            detalle,
            visto: Cell::new(0.0),
            objetivo: Cell::new(0.0),
        });
        let para_dibujo = Rc::downgrade(&anillo);
        dibujo.set_draw_func(move |area, cairo, ancho, alto| {
            let Some(anillo) = para_dibujo.upgrade() else { return };
            pintar_anillo(area, cairo, ancho as f64, alto as f64, anillo.visto.get());
        });
        anillos.push(anillo);
    }
    tarjeta.caja.append(&fila);

    let cpu_antes = Rc::new(Cell::new(leer_cpu()));
    let anillos = Rc::new(anillos);
    let animando = Rc::new(Cell::new(false));
    let actualizar = {
        let anillos = anillos.clone();
        let animando = animando.clone();
        move |_: &gtk::Overlay| {
            // Procesador: lo que ha trabajado desde la última vez
            let ahora = leer_cpu();
            let (total_antes, libre_antes) = cpu_antes.replace(ahora);
            let (total, libre) = ahora;
            let total_delta = total.saturating_sub(total_antes) as f64;
            let cpu = if total_delta > 0.0 {
                1.0 - libre.saturating_sub(libre_antes) as f64 / total_delta
            } else {
                0.0
            };
            poner(&anillos[0], cpu, &format!("{} núcleos", nucleos()));

            if let Some((total, disponible)) = leer_memoria() {
                let usada = total.saturating_sub(disponible);
                poner(&anillos[1], usada as f64 / total.max(1) as f64, &format!("{} de {}", gb(usada), gb(total)));
            }
            if let Some((total, libre)) = leer_disco() {
                let usado = total.saturating_sub(libre);
                poner(&anillos[2], usado as f64 / total.max(1) as f64, &format!("{} libres", gb(libre)));
            }
            encendido.set_label(&texto_encendido());
            animar(&anillos, &animando);
        }
    };
    actualizar(&tarjeta.raiz);
    comun::repetir(&tarjeta.raiz, Duration::from_secs(2), actualizar);

    // Si cambia el color de énfasis, se repintan
    let dibujos: Vec<_> = anillos.iter().map(|a| a.dibujo.downgrade()).collect();
    kaze_ui::tema::al_cambiar_apariencia(move |_| {
        for dibujo in dibujos.iter().filter_map(|d| d.upgrade()) {
            dibujo.queue_draw();
        }
    });
    drop(anillos);
    tarjeta.raiz.upcast()
}

/// Los anillos se acercan poco a poco a su valor (solo mientras se mueven: luego no gasta).
fn animar(anillos: &Rc<Vec<Rc<Anillo>>>, animando: &Rc<Cell<bool>>) {
    if animando.replace(true) {
        return;
    }
    let (anillos, animando) = (Rc::downgrade(anillos), animando.clone());
    glib::timeout_add_local(Duration::from_millis(16), move || {
        let Some(anillos) = anillos.upgrade() else { return glib::ControlFlow::Break };
        let mut quedan = false;
        for anillo in anillos.iter() {
            let (visto, objetivo) = (anillo.visto.get(), anillo.objetivo.get());
            if (visto - objetivo).abs() > 0.002 {
                anillo.visto.set(visto + (objetivo - visto) * 0.15);
                quedan = true;
            } else {
                anillo.visto.set(objetivo);
            }
            anillo.dibujo.queue_draw();
        }
        if quedan {
            glib::ControlFlow::Continue
        } else {
            animando.set(false);
            glib::ControlFlow::Break
        }
    });
}

fn poner(anillo: &Anillo, valor: f64, detalle: &str) {
    let valor = valor.clamp(0.0, 1.0);
    anillo.objetivo.set(valor);
    anillo.porcentaje.set_label(&format!("{}%", (valor * 100.0).round() as i32));
    anillo.detalle.set_label(detalle);
}

fn pintar_anillo(area: &gtk::DrawingArea, cairo: &gtk::cairo::Context, ancho: f64, alto: f64, valor: f64) {
    let (cx, cy) = (ancho / 2.0, alto / 2.0);
    let grosor = 6.0;
    let radio = ancho.min(alto) / 2.0 - grosor / 2.0 - 1.0;
    let (tr, tg, tb) = comun::color_texto(area);
    cairo.set_line_width(grosor);
    cairo.set_line_cap(gtk::cairo::LineCap::Round);
    cairo.set_source_rgba(tr, tg, tb, 0.12);
    cairo.arc(cx, cy, radio, 0.0, 2.0 * PI);
    let _ = cairo.stroke();
    if valor > 0.004 {
        // Pasado el 85 %, se pone naranja para avisar
        let (r, g, b) = if valor > 0.85 {
            if comun::oscuro() { (0.96, 0.69, 0.47) } else { (0.78, 0.38, 0.08) }
        } else {
            comun::color_acento()
        };
        cairo.set_source_rgb(r, g, b);
        let inicio = -PI / 2.0;
        cairo.arc(cx, cy, radio, inicio, inicio + valor * 2.0 * PI);
        let _ = cairo.stroke();
    }
}

/// Tiempo de procesador: (total, sin hacer nada).
fn leer_cpu() -> (u64, u64) {
    let texto = std::fs::read_to_string("/proc/stat").unwrap_or_default();
    analizar_cpu(&texto)
}

fn analizar_cpu(texto: &str) -> (u64, u64) {
    let Some(linea) = texto.lines().find(|l| l.starts_with("cpu ")) else { return (0, 0) };
    let numeros: Vec<u64> = linea.split_whitespace().skip(1).filter_map(|n| n.parse().ok()).collect();
    let total = numeros.iter().take(8).sum();
    // idle + iowait
    let libre = numeros.get(3).copied().unwrap_or(0) + numeros.get(4).copied().unwrap_or(0);
    (total, libre)
}

fn nucleos() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

/// Memoria: (total, disponible) en bytes.
fn leer_memoria() -> Option<(u64, u64)> {
    analizar_memoria(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

fn analizar_memoria(texto: &str) -> Option<(u64, u64)> {
    let valor = |clave: &str| -> Option<u64> {
        let linea = texto.lines().find(|l| l.starts_with(clave))?;
        let kb: u64 = linea.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb * 1024)
    };
    Some((valor("MemTotal:")?, valor("MemAvailable:")?))
}

/// El disco donde está tu carpeta personal: (total, libre) en bytes.
fn leer_disco() -> Option<(u64, u64)> {
    let carpeta = gio::File::for_path(kaze_ui::sistema::casa());
    let info = carpeta
        .query_filesystem_info("filesystem::size,filesystem::free", gio::Cancellable::NONE)
        .ok()?;
    let total = info.attribute_uint64("filesystem::size");
    let libre = info.attribute_uint64("filesystem::free");
    (total > 0).then_some((total, libre))
}

/// "7,8 GB" (o "512 MB" si es poco).
fn gb(bytes: u64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    if gb >= 100.0 {
        format!("{} GB", gb.round() as u64)
    } else if gb >= 1.0 {
        format!("{:.1} GB", gb).replace('.', ",")
    } else {
        format!("{} MB", (bytes as f64 / 1_048_576.0).round() as u64)
    }
}

fn texto_encendido() -> String {
    let segundos = std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|t| t.split_whitespace().next()?.parse::<f64>().ok())
        .unwrap_or(0.0) as u64;
    duracion(segundos)
}

fn duracion(segundos: u64) -> String {
    let (dias, horas, minutos) = (segundos / 86_400, segundos / 3600 % 24, segundos / 60 % 60);
    if dias > 0 {
        format!("Encendido hace {dias} d {horas} h")
    } else if horas > 0 {
        format!("Encendido hace {horas} h {minutos} min")
    } else {
        format!("Encendido hace {minutos} min")
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_proc() {
        let stat = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 1 2 3 4\n";
        assert_eq!(analizar_cpu(stat), (1000, 850));
        let mem = "MemTotal:        8000000 kB\nMemFree:  1000 kB\nMemAvailable:    6000000 kB\n";
        assert_eq!(analizar_memoria(mem), Some((8_192_000_000, 6_144_000_000)));
    }

    #[test]
    fn textos() {
        assert_eq!(gb(8_388_608_000), "7,8 GB");
        assert_eq!(gb(536_870_912), "512 MB");
        assert_eq!(duracion(7500), "Encendido hace 2 h 5 min");
        assert_eq!(duracion(90_000), "Encendido hace 1 d 1 h");
    }
}
