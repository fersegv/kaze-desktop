//! Widget del tiempo.
//!
//! - Dónde estás: por tu conexión a internet (ipinfo.io, y si falla ipwho.is), o la
//!   ciudad que elijas en Configuración → Widgets.
//! - El tiempo: Open-Meteo (gratis, sin cuenta ni clave).
//! - Lo último que se supo se guarda en `~/.cache/kaze/tiempo.json`: al arrancar se ve
//!   al momento, aunque no haya internet. Se actualiza cada 15 minutos.
//! - Los iconos del tiempo los dibujamos nosotros (sol, luna, nubes, lluvia…).

use std::{
    cell::{Cell, RefCell},
    f64::consts::PI,
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

use gtk::{glib, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    ajustes::{self, Id, Ubicacion},
    comun::{self, Tarjeta},
};
use crate::centro::servicios;

/// Cada cuánto se pregunta el tiempo.
const CADA: Duration = Duration::from_secs(15 * 60);

thread_local! {
    /// Quien quiera enterarse de "actualiza ya" (el menú de click derecho, Configuración)
    static PEDIDOS: RefCell<Vec<Box<dyn Fn() -> bool>>> = const { RefCell::new(Vec::new()) };
}

/// Pide al widget del tiempo que se actualice ahora mismo.
pub fn actualizar_ya() {
    PEDIDOS.with(|p| p.borrow_mut().retain(|pedir| pedir()));
}

// ───────────── Datos ─────────────

/// Lo que guardamos en la caché.
#[derive(Clone, Serialize, Deserialize)]
struct Guardado {
    lugar: String,
    latitud: f64,
    longitud: f64,
    /// La ubicación salió de la conexión (si eliges otra, esta ya no vale)
    automatica: bool,
    fahrenheit: bool,
    /// Cuándo se preguntó (segundos desde 1970)
    hora: i64,
    respuesta: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tiempo {
    pub temperatura: f64,
    pub sensacion: f64,
    pub codigo: u32,
    pub de_dia: bool,
    pub viento: f64,
    pub humedad: f64,
    pub dias: Vec<Dia>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dia {
    pub fecha: (i32, u32, u32),
    pub codigo: u32,
    pub maxima: f64,
    pub minima: f64,
}

/// Lee la respuesta de Open-Meteo.
pub fn analizar(respuesta: &Value) -> Option<Tiempo> {
    let actual = respuesta.get("current")?;
    let numero = |v: &Value, clave: &str| v.get(clave).and_then(Value::as_f64);
    let diario = respuesta.get("daily")?;
    let lista = |clave: &str| diario.get(clave).and_then(Value::as_array).cloned().unwrap_or_default();
    let (fechas, codigos, maximas, minimas) =
        (lista("time"), lista("weather_code"), lista("temperature_2m_max"), lista("temperature_2m_min"));
    let mut dias = Vec::new();
    for (i, fecha) in fechas.iter().enumerate() {
        let Some(fecha) = fecha.as_str().and_then(leer_fecha) else { continue };
        dias.push(Dia {
            fecha,
            codigo: codigos.get(i).and_then(Value::as_u64).unwrap_or(0) as u32,
            maxima: maximas.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN),
            minima: minimas.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN),
        });
    }
    Some(Tiempo {
        temperatura: numero(actual, "temperature_2m")?,
        sensacion: numero(actual, "apparent_temperature").unwrap_or(f64::NAN),
        codigo: numero(actual, "weather_code").unwrap_or(0.0) as u32,
        de_dia: numero(actual, "is_day").unwrap_or(1.0) > 0.5,
        viento: numero(actual, "wind_speed_10m").unwrap_or(f64::NAN),
        humedad: numero(actual, "relative_humidity_2m").unwrap_or(f64::NAN),
        dias,
    })
}

fn leer_fecha(texto: &str) -> Option<(i32, u32, u32)> {
    let mut partes = texto.split('-');
    Some((partes.next()?.parse().ok()?, partes.next()?.parse().ok()?, partes.next()?.parse().ok()?))
}

/// Qué tiempo hace, en palabras (códigos de la OMM).
pub fn descripcion(codigo: u32) -> &'static str {
    match codigo {
        0 => "Despejado",
        1 => "Casi despejado",
        2 => "Parcialmente nublado",
        3 => "Nublado",
        45 | 48 => "Niebla",
        51 | 53 | 55 => "Llovizna",
        56 | 57 => "Llovizna helada",
        61 => "Lluvia débil",
        63 => "Lluvia",
        65 => "Lluvia fuerte",
        66 | 67 => "Lluvia helada",
        71 => "Nieve débil",
        73 => "Nieve",
        75 => "Nieve fuerte",
        77 => "Nieve granulada",
        80 => "Chubascos débiles",
        81 => "Chubascos",
        82 => "Chubascos fuertes",
        85 | 86 => "Chubascos de nieve",
        95 => "Tormenta",
        96 | 99 => "Tormenta con granizo",
        _ => "—",
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Clase {
    Despejado,
    Intervalos,
    Nublado,
    Niebla,
    Llovizna,
    Lluvia,
    Nieve,
    Tormenta,
}

fn clase(codigo: u32) -> Clase {
    match codigo {
        0 => Clase::Despejado,
        1 | 2 => Clase::Intervalos,
        3 => Clase::Nublado,
        45 | 48 => Clase::Niebla,
        51..=57 => Clase::Llovizna,
        61..=67 | 80..=82 => Clase::Lluvia,
        71..=77 | 85 | 86 => Clase::Nieve,
        95..=99 => Clase::Tormenta,
        _ => Clase::Nublado,
    }
}

/// El color con el que se tiñe la tarjeta según el tiempo que hace.
fn color_tinte(codigo: u32, de_dia: bool) -> (f64, f64, f64) {
    let hex = |c: u32| (((c >> 16) & 0xff) as f64 / 255.0, ((c >> 8) & 0xff) as f64 / 255.0, (c & 0xff) as f64 / 255.0);
    hex(match (clase(codigo), de_dia) {
        (Clase::Despejado, true) => 0x3d8fe0,
        (Clase::Intervalos, true) => 0x4f86c6,
        (Clase::Despejado | Clase::Intervalos, false) => 0x3a3f9a,
        (Clase::Nublado, _) => 0x7a8699,
        (Clase::Niebla, _) => 0x8c929c,
        (Clase::Llovizna | Clase::Lluvia, _) => 0x4b6a8f,
        (Clase::Nieve, _) => 0x9dbad6,
        (Clase::Tormenta, _) => 0x5c4b8a,
    })
}

// ───────────── Iconos del tiempo (dibujados) ─────────────

/// Dibuja el icono del tiempo en un cuadrado de lado `t` con la esquina en (x, y).
pub fn pintar_icono(cairo: &gtk::cairo::Context, codigo: u32, de_dia: bool, x: f64, y: f64, t: f64) {
    let oscuro = comun::oscuro();
    let nube_color = if oscuro { (0.89, 0.91, 0.94) } else { (0.62, 0.67, 0.75) };
    let nube_fondo = if oscuro { (0.62, 0.66, 0.73) } else { (0.48, 0.53, 0.61) };
    let u = t / 24.0;
    let p = |px: f64, py: f64| (x + px * u, y + py * u);
    cairo.save().ok();
    match clase(codigo) {
        Clase::Despejado => {
            if de_dia {
                sol(cairo, p(12.0, 12.0), 5.2 * u, u);
            } else {
                luna(cairo, p(12.0, 12.0), 7.5 * u);
            }
        }
        Clase::Intervalos => {
            if de_dia {
                sol(cairo, p(9.0, 9.0), 4.2 * u, u * 0.85);
            } else {
                luna(cairo, p(9.0, 8.5), 5.8 * u);
            }
            nube(cairo, p(14.0, 15.5), 15.0 * u, nube_color);
        }
        Clase::Nublado => {
            nube(cairo, p(9.5, 10.5), 12.5 * u, nube_fondo);
            nube(cairo, p(13.5, 15.0), 16.0 * u, nube_color);
        }
        Clase::Niebla => {
            nube(cairo, p(12.0, 10.5), 15.0 * u, nube_color);
            cairo.set_source_rgb(nube_color.0, nube_color.1, nube_color.2);
            cairo.set_line_width(1.8 * u);
            cairo.set_line_cap(gtk::cairo::LineCap::Round);
            for (fila, (x0, x1)) in [(4.5, 19.5), (6.5, 17.5)].iter().enumerate() {
                let (a, b) = (p(*x0, 17.5 + fila as f64 * 3.2), p(*x1, 17.5 + fila as f64 * 3.2));
                cairo.move_to(a.0, a.1);
                cairo.line_to(b.0, b.1);
            }
            let _ = cairo.stroke();
        }
        Clase::Llovizna | Clase::Lluvia => {
            nube(cairo, p(12.0, 10.0), 16.0 * u, nube_color);
            let gotas: &[(f64, f64)] = if clase(codigo) == Clase::Llovizna {
                &[(9.0, 17.0), (14.5, 17.0)]
            } else {
                &[(7.5, 17.0), (12.0, 17.5), (16.5, 17.0)]
            };
            cairo.set_source_rgb(0.42, 0.66, 1.0);
            cairo.set_line_width(1.9 * u);
            cairo.set_line_cap(gtk::cairo::LineCap::Round);
            for (gx, gy) in gotas {
                let (a, b) = (p(*gx, *gy), p(gx - 1.3, gy + 4.0));
                cairo.move_to(a.0, a.1);
                cairo.line_to(b.0, b.1);
            }
            let _ = cairo.stroke();
        }
        Clase::Nieve => {
            nube(cairo, p(12.0, 10.0), 16.0 * u, nube_color);
            let copo = if oscuro { (0.93, 0.96, 1.0) } else { (0.55, 0.68, 0.85) };
            cairo.set_source_rgb(copo.0, copo.1, copo.2);
            for (cx, cy) in [(7.5, 18.5), (12.0, 20.5), (16.5, 18.5)] {
                let (cx, cy) = p(cx, cy);
                cairo.arc(cx, cy, 1.3 * u, 0.0, 2.0 * PI);
                let _ = cairo.fill();
            }
        }
        Clase::Tormenta => {
            nube(cairo, p(12.0, 10.0), 16.0 * u, nube_fondo);
            cairo.set_source_rgb(1.0, 0.80, 0.25);
            let rayo = [(13.0, 13.5), (9.0, 19.0), (12.0, 19.0), (10.5, 23.0), (15.5, 17.0), (12.5, 17.0), (14.0, 13.5)];
            let (x0, y0) = p(rayo[0].0, rayo[0].1);
            cairo.move_to(x0, y0);
            for (rx, ry) in &rayo[1..] {
                let (px, py) = p(*rx, *ry);
                cairo.line_to(px, py);
            }
            cairo.close_path();
            let _ = cairo.fill();
        }
    }
    cairo.restore().ok();
}

fn sol(cairo: &gtk::cairo::Context, (cx, cy): (f64, f64), radio: f64, u: f64) {
    cairo.set_source_rgb(1.0, 0.78, 0.30);
    cairo.arc(cx, cy, radio, 0.0, 2.0 * PI);
    let _ = cairo.fill();
    cairo.set_line_width(1.9 * u);
    cairo.set_line_cap(gtk::cairo::LineCap::Round);
    for i in 0..8 {
        let a = i as f64 * PI / 4.0;
        let (r0, r1) = (radio + 2.3 * u, radio + 4.6 * u);
        cairo.move_to(cx + a.cos() * r0, cy + a.sin() * r0);
        cairo.line_to(cx + a.cos() * r1, cy + a.sin() * r1);
    }
    let _ = cairo.stroke();
}

fn luna(cairo: &gtk::cairo::Context, (cx, cy): (f64, f64), radio: f64) {
    if comun::oscuro() {
        cairo.set_source_rgb(0.96, 0.91, 0.72);
    } else {
        cairo.set_source_rgb(0.90, 0.72, 0.30);
    }
    cairo.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
    cairo.arc(cx, cy, radio, 0.0, 2.0 * PI);
    cairo.new_sub_path();
    cairo.arc(cx + radio * 0.55, cy - radio * 0.45, radio * 0.82, 0.0, 2.0 * PI);
    // Solo la parte de la luna que no tapa el segundo círculo
    cairo.clip();
    cairo.arc(cx, cy, radio, 0.0, 2.0 * PI);
    let _ = cairo.fill();
    cairo.reset_clip();
    cairo.set_fill_rule(gtk::cairo::FillRule::Winding);
}

/// Una nube centrada en (cx, cy) de ancho `ancho`.
fn nube(cairo: &gtk::cairo::Context, (cx, cy): (f64, f64), ancho: f64, (r, g, b): (f64, f64, f64)) {
    let w = ancho;
    cairo.set_source_rgb(r, g, b);
    let base_y = cy + w * 0.18;
    comun::redondeado(cairo, cx - w * 0.5, base_y - w * 0.26, w, w * 0.30, w * 0.15);
    let _ = cairo.fill();
    for (dx, dy, radio) in [(-0.22, -0.02, 0.20), (0.06, -0.12, 0.27), (0.29, 0.03, 0.17)] {
        cairo.arc(cx + dx * w, cy + dy * w, radio * w, 0.0, 2.0 * PI);
        let _ = cairo.fill();
    }
}

// ───────────── Preguntar a internet ─────────────

async fn bajar_json(url: &str) -> Option<Value> {
    let texto = servicios::ejecutar_con_tiempo(&["curl", "-fsSL", "--max-time", "8", url], 10).await.ok()?;
    serde_json::from_str(&texto).ok()
}

/// Dónde estás según tu conexión: (lugar, latitud, longitud).
async fn ubicacion_por_conexion() -> Option<(String, f64, f64)> {
    if let Some(datos) = bajar_json("https://ipinfo.io/json").await
        && let Some((lat, lon)) = datos.get("loc").and_then(Value::as_str).and_then(|l| l.split_once(','))
        && let (Ok(lat), Ok(lon)) = (lat.trim().parse(), lon.trim().parse())
    {
        let lugar = datos.get("city").and_then(Value::as_str).unwrap_or("Tu zona").to_string();
        return Some((lugar, lat, lon));
    }
    let datos = bajar_json("https://ipwho.is/").await?;
    let lat = datos.get("latitude")?.as_f64()?;
    let lon = datos.get("longitude")?.as_f64()?;
    let lugar = datos.get("city").and_then(Value::as_str).unwrap_or("Tu zona").to_string();
    Some((lugar, lat, lon))
}

/// Busca ciudades por su nombre (para Configuración): (nombre bonito, latitud, longitud).
pub async fn buscar_ciudades(nombre: &str) -> Vec<(String, f64, f64)> {
    let nombre: String = glib::Uri::escape_string(nombre.trim(), None, false).into();
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?name={nombre}&count=6&language=es&format=json");
    let Some(datos) = bajar_json(&url).await else { return Vec::new() };
    datos
        .get("results")
        .and_then(Value::as_array)
        .map(|lista| {
            lista
                .iter()
                .filter_map(|c| {
                    let nombre = c.get("name")?.as_str()?;
                    let partes: Vec<&str> = [c.get("admin1"), c.get("country")]
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    let completo = if partes.is_empty() {
                        nombre.to_string()
                    } else {
                        format!("{nombre} ({})", partes.join(", "))
                    };
                    Some((completo, c.get("latitude")?.as_f64()?, c.get("longitude")?.as_f64()?))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn archivo_cache() -> PathBuf {
    glib::user_cache_dir().join("kaze").join("tiempo.json")
}

fn leer_cache() -> Option<Guardado> {
    serde_json::from_str(&std::fs::read_to_string(archivo_cache()).ok()?).ok()
}

fn guardar_cache(guardado: &Guardado) {
    let ruta = archivo_cache();
    if let Some(carpeta) = ruta.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    if let Ok(texto) = serde_json::to_string(guardado) {
        let _ = std::fs::write(ruta, texto);
    }
}

/// ¿Sirve lo guardado para los ajustes de ahora?
fn vale(guardado: &Guardado, ajustes: &ajustes::Ajustes) -> bool {
    if guardado.fahrenheit != ajustes.fahrenheit {
        return false;
    }
    match &ajustes.ubicacion {
        Ubicacion::Automatica => guardado.automatica,
        Ubicacion::Ciudad { latitud, longitud, .. } => {
            !guardado.automatica && (guardado.latitud - latitud).abs() < 0.01 && (guardado.longitud - longitud).abs() < 0.01
        }
    }
}

/// Pregunta el tiempo (y la ubicación si hace falta) y lo guarda.
async fn preguntar(ajustes: &ajustes::Ajustes, anterior: Option<&Guardado>) -> Option<Guardado> {
    let (lugar, latitud, longitud, automatica) = match &ajustes.ubicacion {
        Ubicacion::Ciudad { nombre, latitud, longitud } => (nombre.clone(), *latitud, *longitud, false),
        Ubicacion::Automatica => {
            // La ubicación por la conexión no cambia a menudo: se repite como mucho cada 6 h
            match anterior.filter(|g| g.automatica && comun::ahora_segundos() - g.hora < 6 * 3600) {
                Some(g) => (g.lugar.clone(), g.latitud, g.longitud, true),
                None => {
                    let (lugar, lat, lon) = ubicacion_por_conexion().await?;
                    (lugar, lat, lon, true)
                }
            }
        }
    };
    let unidad = if ajustes.fahrenheit { "&temperature_unit=fahrenheit" } else { "" };
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={latitud:.4}&longitude={longitud:.4}\
         &current=temperature_2m,apparent_temperature,weather_code,is_day,wind_speed_10m,relative_humidity_2m\
         &daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=6{unidad}"
    );
    let respuesta = bajar_json(&url).await?;
    analizar(&respuesta)?;
    let guardado = Guardado {
        lugar,
        latitud,
        longitud,
        automatica,
        fahrenheit: ajustes.fahrenheit,
        hora: comun::ahora_segundos(),
        respuesta,
    };
    guardar_cache(&guardado);
    Some(guardado)
}

// ───────────── El widget ─────────────

/// Un día de los de abajo: nombre, icono (y su código) y temperaturas.
type ColumnaDia = (gtk::Label, gtk::DrawingArea, Rc<Cell<(u32, bool)>>, gtk::Label);

struct Partes {
    lugar: gtk::Label,
    temperatura: gtk::Label,
    estado: gtk::Label,
    extremos: gtk::Label,
    sensacion: gtk::Label,
    icono: gtk::DrawingArea,
    icono_codigo: Rc<Cell<(u32, bool)>>,
    dias: Vec<ColumnaDia>,
    principal: gtk::Box,
    aviso: gtk::Label,
    tenir: comun::Tintador,
}

pub fn crear() -> gtk::Widget {
    let tarjeta = Tarjeta::nueva("widget-tiempo", Id::Tiempo.tamano());

    let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    cabecera.add_css_class("widget-cabecera");
    cabecera.append(&kaze_ui::iconos::imagen("ubicacion", 13));
    let lugar = comun::etiqueta("", &["widget-titulo"]);
    lugar.set_ellipsize(gtk::pango::EllipsizeMode::End);
    lugar.set_hexpand(true);
    cabecera.append(&lugar);
    tarjeta.caja.append(&cabecera);

    // Ahora: icono, temperatura y cómo está; a la derecha, los detalles
    let principal = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let ahora = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    ahora.add_css_class("tiempo-ahora");
    let icono_codigo = Rc::new(Cell::new((0, true)));
    let icono = dibujo_icono(54, icono_codigo.clone());
    let temperatura = comun::etiqueta("", &["tiempo-temperatura"]);
    temperatura.set_hexpand(true);
    // A la derecha: cómo está, máxima y mínima, sensación y viento
    let detalles = gtk::Box::new(gtk::Orientation::Vertical, 1);
    detalles.set_valign(gtk::Align::Center);
    let estado = comun::etiqueta("", &["tiempo-estado"]);
    estado.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let extremos = comun::etiqueta("", &["widget-dim", "widget-pequeno"]);
    let sensacion = comun::etiqueta("", &["widget-dim", "widget-pequeno"]);
    for etiqueta in [&estado, &extremos, &sensacion] {
        etiqueta.set_xalign(1.0);
        detalles.append(etiqueta);
    }
    ahora.append(&icono);
    ahora.append(&temperatura);
    ahora.append(&detalles);
    principal.append(&ahora);

    // Los próximos días
    let fila_dias = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    fila_dias.add_css_class("tiempo-dias");
    fila_dias.set_homogeneous(true);
    let mut dias = Vec::new();
    for _ in 0..5 {
        let columna = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let nombre = gtk::Label::new(None);
        nombre.add_css_class("widget-pequeno");
        nombre.add_css_class("widget-dim");
        let codigo = Rc::new(Cell::new((0, true)));
        let dibujo = dibujo_icono(26, codigo.clone());
        dibujo.set_halign(gtk::Align::Center);
        let grados = gtk::Label::new(None);
        grados.add_css_class("widget-pequeno");
        columna.append(&nombre);
        columna.append(&dibujo);
        columna.append(&grados);
        fila_dias.append(&columna);
        dias.push((nombre, dibujo, codigo, grados));
    }
    principal.append(&fila_dias);
    tarjeta.caja.append(&principal);

    let aviso = comun::etiqueta("", &["widget-dim", "tiempo-aviso"]);
    aviso.set_wrap(true);
    aviso.set_vexpand(true);
    aviso.set_valign(gtk::Align::Center);
    aviso.set_xalign(0.5);
    aviso.set_justify(gtk::Justification::Center);
    tarjeta.caja.append(&aviso);

    let partes = Rc::new(Partes {
        lugar,
        temperatura,
        estado,
        extremos,
        sensacion,
        icono,
        icono_codigo,
        dias,
        principal,
        aviso,
        tenir: Box::new(tarjeta.tintador()),
    });

    // Lo que hay guardado se ve al momento
    let ultimo: Rc<RefCell<Option<Guardado>>> = Rc::new(RefCell::new(leer_cache()));
    let ajustes_ahora = ajustes::actuales();
    match ultimo.borrow().as_ref() {
        Some(g) if vale(g, &ajustes_ahora) => pintar(&partes, g),
        _ => mostrar_aviso(&partes, "Buscando el tiempo…"),
    }

    // Preguntar: al empezar, cada 15 minutos y cuando lo pidan
    let preguntando = Rc::new(Cell::new(false));
    // Si falla (al encender, la red puede tardar en estar lista), se reintenta cada minuto
    let fallo = Rc::new(Cell::new(false));
    let refrescar = {
        let debil = Rc::downgrade(&partes);
        let (ultimo, preguntando, fallo) = (ultimo.clone(), preguntando.clone(), fallo.clone());
        Rc::new(move || {
            let Some(partes) = debil.upgrade() else { return false };
            if preguntando.replace(true) {
                return true;
            }
            let (ultimo, preguntando, fallo) = (ultimo.clone(), preguntando.clone(), fallo.clone());
            glib::spawn_future_local(async move {
                let ajustes = ajustes::actuales();
                let anterior = ultimo.borrow().clone().filter(|g| vale(g, &ajustes) || g.automatica);
                let nuevo = preguntar(&ajustes, anterior.as_ref()).await;
                preguntando.set(false);
                fallo.set(nuevo.is_none());
                match nuevo {
                    Some(g) => {
                        pintar(&partes, &g);
                        ultimo.replace(Some(g));
                    }
                    None => {
                        let hay_algo = ultimo.borrow().as_ref().is_some_and(|g| vale(g, &ajustes));
                        if !hay_algo {
                            mostrar_aviso(&partes, "No se ha podido ver el tiempo.\nKaze lo volverá a intentar en un rato.");
                        }
                    }
                }
            });
            true
        })
    };
    // Si lo guardado es reciente, no hace falta preguntar ya
    let reciente = ultimo
        .borrow()
        .as_ref()
        .is_some_and(|g| vale(g, &ajustes_ahora) && comun::ahora_segundos() - g.hora < CADA.as_secs() as i64);
    if !reciente {
        refrescar();
    }
    {
        let refrescar = refrescar.clone();
        let raiz = tarjeta.raiz.downgrade();
        glib::timeout_add_local(CADA, move || {
            if raiz.upgrade().is_none() {
                return glib::ControlFlow::Break;
            }
            refrescar();
            glib::ControlFlow::Continue
        });
    }
    {
        let refrescar = refrescar.clone();
        let raiz = tarjeta.raiz.downgrade();
        glib::timeout_add_local(Duration::from_secs(60), move || {
            if raiz.upgrade().is_none() {
                return glib::ControlFlow::Break;
            }
            if fallo.get() {
                refrescar();
            }
            glib::ControlFlow::Continue
        });
    }
    {
        let refrescar = refrescar.clone();
        PEDIDOS.with(|p| p.borrow_mut().push(Box::new(move || refrescar())));
    }
    // Si eliges otra ciudad o cambias a Fahrenheit, se pregunta otra vez
    {
        let refrescar = refrescar.clone();
        let antes = RefCell::new((ajustes_ahora.ubicacion.clone(), ajustes_ahora.fahrenheit));
        let debil = Rc::downgrade(&partes);
        ajustes::al_cambiar(move |a| {
            let ahora = (a.ubicacion.clone(), a.fahrenheit);
            if *antes.borrow() != ahora && debil.upgrade().is_some() {
                antes.replace(ahora);
                if let Some(partes) = debil.upgrade() {
                    mostrar_aviso(&partes, "Buscando el tiempo…");
                }
                refrescar();
            }
        });
    }
    // Las partes viven mientras viva la tarjeta
    tarjeta.raiz.connect_unrealize(move |_| {
        let _ = &partes;
    });
    tarjeta.raiz.upcast()
}

fn dibujo_icono(tamano: i32, codigo: Rc<Cell<(u32, bool)>>) -> gtk::DrawingArea {
    let dibujo = gtk::DrawingArea::new();
    dibujo.set_content_width(tamano);
    dibujo.set_content_height(tamano);
    dibujo.set_valign(gtk::Align::Center);
    dibujo.set_draw_func(move |_, cairo, ancho, alto| {
        let (c, dia) = codigo.get();
        let lado = ancho.min(alto) as f64;
        pintar_icono(cairo, c, dia, (ancho as f64 - lado) / 2.0, (alto as f64 - lado) / 2.0, lado);
    });
    dibujo
}

fn mostrar_aviso(partes: &Partes, texto: &str) {
    partes.principal.set_visible(false);
    partes.aviso.set_visible(true);
    partes.aviso.set_label(texto);
    if partes.lugar.label().is_empty() {
        partes.lugar.set_label("Tiempo");
    }
    (partes.tenir)(None);
}

fn grados(valor: f64) -> String {
    if valor.is_nan() { "–".into() } else { format!("{}°", valor.round() as i64) }
}

fn pintar(partes: &Partes, guardado: &Guardado) {
    let Some(tiempo) = analizar(&guardado.respuesta) else { return };
    partes.principal.set_visible(true);
    partes.aviso.set_visible(false);
    partes.lugar.set_label(&guardado.lugar);
    partes.temperatura.set_label(&grados(tiempo.temperatura));
    partes.estado.set_label(descripcion(tiempo.codigo));
    if let Some(hoy) = tiempo.dias.first() {
        partes.extremos.set_label(&format!("Máx {} · Mín {}", grados(hoy.maxima), grados(hoy.minima)));
    }
    let viento = if tiempo.viento.is_nan() { String::new() } else { format!(" · Viento {} km/h", tiempo.viento.round() as i64) };
    partes.sensacion.set_label(&format!("Sensación {}{viento}", grados(tiempo.sensacion)));
    partes.icono_codigo.set((tiempo.codigo, tiempo.de_dia));
    partes.icono.queue_draw();
    (partes.tenir)(Some(color_tinte(tiempo.codigo, tiempo.de_dia)));

    // Los próximos días empiezan mañana (hoy ya está arriba)
    let hoy = comun::hoy();
    let siguientes: Vec<&Dia> = tiempo.dias.iter().filter(|d| d.fecha > hoy).take(partes.dias.len()).collect();
    for (i, (nombre, dibujo, codigo, texto)) in partes.dias.iter().enumerate() {
        match siguientes.get(i) {
            Some(dia) => {
                let (a, m, d) = dia.fecha;
                let semana = comun::DIAS_CORTOS[comun::dia_de_la_semana(a, m, d) as usize];
                nombre.set_label(&if i == 0 { "Mañana".to_string() } else { semana.to_string() });
                codigo.set((dia.codigo, true));
                dibujo.queue_draw();
                texto.set_label(&format!("{} {}", grados(dia.maxima), grados(dia.minima)));
            }
            None => {
                nombre.set_label("");
                texto.set_label("");
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_open_meteo() {
        let respuesta: Value = serde_json::from_str(
            r#"{"current":{"temperature_2m":12.4,"apparent_temperature":10.1,"weather_code":2,"is_day":0,
                "wind_speed_10m":9.7,"relative_humidity_2m":71},
               "daily":{"time":["2026-11-29","2026-11-30"],"weather_code":[2,61],
                "temperature_2m_max":[15.2,13.0],"temperature_2m_min":[6.1,7.4]}}"#,
        )
        .unwrap();
        let tiempo = analizar(&respuesta).unwrap();
        assert_eq!(tiempo.codigo, 2);
        assert!(!tiempo.de_dia);
        assert_eq!(tiempo.dias.len(), 2);
        assert_eq!(tiempo.dias[1].fecha, (2026, 11, 30));
        assert_eq!(tiempo.dias[1].codigo, 61);
        assert_eq!(grados(tiempo.temperatura), "12°");
        assert_eq!(descripcion(61), "Lluvia débil");
    }

    #[test]
    fn la_cache_solo_vale_para_lo_mismo() {
        let guardado = Guardado {
            lugar: "Granollers".into(),
            latitud: 41.6,
            longitud: 2.29,
            automatica: true,
            fahrenheit: false,
            hora: 0,
            respuesta: Value::Null,
        };
        let mut ajustes = ajustes::Ajustes::default();
        assert!(vale(&guardado, &ajustes));
        ajustes.fahrenheit = true;
        assert!(!vale(&guardado, &ajustes));
        ajustes.fahrenheit = false;
        ajustes.ubicacion = Ubicacion::Ciudad { nombre: "Madrid".into(), latitud: 40.4, longitud: -3.7 };
        assert!(!vale(&guardado, &ajustes));
    }
}
