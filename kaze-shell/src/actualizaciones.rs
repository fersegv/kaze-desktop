//! Configuración → Actualizaciones: qué versión de Kaze OS hay puesta, si hay una
//! nueva, qué trae, y volver a la anterior.
//!
//! Kaze OS se actualiza entero, como una sola pieza: la versión nueva se descarga
//! mientras sigues usando el equipo y se activa al reiniciar; la que tenías se
//! queda guardada por si hay que volver. El trabajo lo hace
//! `sistema/usr/libexec/kaze-actualizar`; aquí se le pide y se enseña cómo va.

use std::{path::PathBuf, time::Duration};

use gtk::{glib, prelude::*};

use crate::widgets::pagina::{izquierda, nota, subtitulo, titulo};

const CARPETA: &str = "/run/kaze-actualizar";
/// Las versiones de Kaze OS y lo que trae cada una: la lista que viene con el
/// sistema y la publicada (que puede ir por delante de la que tienes).
const NOVEDADES: &str = "/usr/share/kaze/novedades.json";
const NOVEDADES_PUBLICADAS: &str =
    "https://raw.githubusercontent.com/fersegv/kaze-desktop/main/sistema/usr/share/kaze/novedades.json";
/// Desde qué versión se enseñan enteras en la lista: las de antes van plegadas.
const DESDE: [u32; 3] = [0, 8, 0];

/// Una versión de Kaze OS (la puesta, la descargada, la anterior…).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Version {
    pub version: String,
    /// Cuándo se hizo (ISO 8601, en UTC)
    pub fecha: String,
    pub huella: String,
    /// Lleva los drivers de NVIDIA dentro
    pub nvidia: bool,
}

/// Cómo está el sistema, según `bootc status --format=json`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sistema {
    pub puesta: Option<Version>,
    /// La que hay publicada, si se ha mirado y es distinta de la puesta
    pub nueva: Option<Version>,
    /// Descargada: se activa al reiniciar
    pub preparada: Option<Version>,
    pub anterior: Option<Version>,
}

fn version_de(imagen: &serde_json::Value) -> Option<Version> {
    let texto = |clave: &str| imagen.get(clave).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let huella = texto("imageDigest");
    if huella.is_empty() {
        return None;
    }
    let nombre = imagen.pointer("/image/image").and_then(|v| v.as_str()).unwrap_or_default();
    Some(Version { version: texto("version"), fecha: texto("timestamp"), huella, nvidia: nombre.contains("-nvidia") })
}

pub fn leer_sistema(json: &str) -> Option<Sistema> {
    let datos: serde_json::Value = serde_json::from_str(json).ok()?;
    let estado = datos.get("status")?;
    let puesta = estado.pointer("/booted/image").and_then(version_de);
    let nueva = estado
        .pointer("/booted/cachedUpdate")
        .and_then(version_de)
        .filter(|nueva| puesta.as_ref().is_some_and(|p| p.huella != nueva.huella));
    Some(Sistema {
        nueva,
        preparada: estado.pointer("/staged/image").and_then(version_de),
        anterior: estado.pointer("/rollback/image").and_then(version_de),
        puesta,
    })
}

/// Lo que cuenta `kaze-actualizar` de lo que está haciendo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paso {
    Comprobando,
    Comprobado,
    Descargando,
    Lista,
    Volviendo,
    ListaAnterior,
    Fallo(Que),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Que {
    Comprobar,
    Aplicar,
    Volver,
}

pub fn leer_paso(texto: &str) -> Option<Paso> {
    let mut palabras = texto.split_whitespace();
    Some(match (palabras.next()?, palabras.next()) {
        ("comprobando", _) => Paso::Comprobando,
        ("comprobado", _) => Paso::Comprobado,
        ("descargando", _) => Paso::Descargando,
        ("listo", Some("anterior")) => Paso::ListaAnterior,
        ("listo", _) => Paso::Lista,
        ("volviendo", _) => Paso::Volviendo,
        ("fallo", Some("aplicar")) => Paso::Fallo(Que::Aplicar),
        ("fallo", Some("volver")) => Paso::Fallo(Que::Volver),
        ("fallo", _) => Paso::Fallo(Que::Comprobar),
        _ => return None,
    })
}

/// Una versión de Kaze OS con nombre y apellidos: su número, su nombre (un
/// viento), de qué va y qué cambia.
#[derive(Debug, Clone, PartialEq)]
pub struct Lanzamiento {
    pub version: String,
    pub nombre: String,
    pub titulo: String,
    /// Día en que salió (AAAA-MM-DD)
    pub fecha: String,
    pub cambios: Vec<String>,
}

/// La lista de versiones (de la más nueva a la más vieja).
pub fn leer_lanzamientos(json: &str) -> Vec<Lanzamiento> {
    let Ok(datos) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    let Some(versiones) = datos.get("versiones").and_then(|v| v.as_array()) else { return Vec::new() };
    let mut lista: Vec<Lanzamiento> = versiones
        .iter()
        .filter_map(|una| {
            let texto = |clave: &str| una.get(clave).and_then(|v| v.as_str()).unwrap_or_default().trim().to_string();
            let version = texto("version");
            (!numeros(&version).is_empty()).then(|| Lanzamiento {
                version,
                nombre: texto("nombre"),
                titulo: texto("titulo"),
                fecha: texto("fecha"),
                cambios: una
                    .get("cambios")
                    .and_then(|c| c.as_array())
                    .map(|c| c.iter().filter_map(|t| t.as_str()).map(str::to_string).collect())
                    .unwrap_or_default(),
            })
        })
        .collect();
    lista.sort_by_key(|una| std::cmp::Reverse(numeros(&una.version)));
    lista
}

/// "0.6.1" → [0, 6, 1], para saber cuál es más nueva.
pub fn numeros(version: &str) -> Vec<u32> {
    version.split('.').map(|parte| parte.trim().parse().ok()).collect::<Option<Vec<u32>>>().unwrap_or_default()
}

/// Cuántas versiones de la lista (de la más nueva a la más vieja) se enseñan
/// enteras: desde la 0.8.0 y, si la que tienes es más vieja, hasta la tuya.
pub fn a_la_vista(lista: &[Lanzamiento], mia: Option<&str>) -> usize {
    let limite = match mia.map(numeros).filter(|mia| !mia.is_empty()) {
        Some(mia) => mia.min(DESDE.to_vec()),
        None => DESDE.to_vec(),
    };
    lista.iter().take_while(|lanzamiento| numeros(&lanzamiento.version) >= limite).count().max(1).min(lista.len())
}

/// "0.6.0 «Tramontana»"
fn con_nombre(lanzamiento: &Lanzamiento) -> String {
    if lanzamiento.nombre.is_empty() {
        lanzamiento.version.clone()
    } else {
        format!("{} «{}»", lanzamiento.version, lanzamiento.nombre)
    }
}

/// Cada vez que se monta Kaze OS sale una compilación con su número, aunque la
/// versión no cambie (por ejemplo, con las mejoras diarias de Fedora):
/// "2026-12-01T12:06:59Z" → "20261201.1206".
pub fn compilacion(iso: &str) -> String {
    let cifras: String = iso.chars().filter(char::is_ascii_digit).collect();
    if cifras.len() < 12 {
        return String::new();
    }
    format!("{}.{}", &cifras[..8], &cifras[8..12])
}

/// "2026-12-01" → "1 dic 2026".
fn dia_legible(dia: &str) -> String {
    glib::DateTime::from_iso8601(&format!("{dia}T12:00:00Z"), None)
        .and_then(|fecha| fecha.format("%-d %b %Y"))
        .map(|texto| texto.to_string())
        .unwrap_or_else(|_| dia.to_string())
}

/// "2026-12-01T12:06:59Z" → "1 dic 2026, 13:06" (en tu hora).
fn fecha_legible(iso: &str) -> String {
    glib::DateTime::from_iso8601(iso, None)
        .and_then(|fecha| fecha.to_local())
        .and_then(|fecha| fecha.format("%-d %b %Y, %H:%M"))
        .map(|texto| texto.to_string())
        .unwrap_or_else(|_| iso.to_string())
}

/// Para probar la página sin tocar el sistema: `KAZE_ACTUALIZAR_PRUEBA=carpeta`,
/// con `sistema.json`, `estado` y `novedades.json` dentro.
fn de_prueba() -> Option<PathBuf> {
    std::env::var_os("KAZE_ACTUALIZAR_PRUEBA").map(PathBuf::from)
}

fn carpeta() -> PathBuf {
    de_prueba().unwrap_or_else(|| PathBuf::from(CARPETA))
}

pub(crate) fn pedir(que: &'static str) {
    if de_prueba().is_some() {
        return;
    }
    let _ = std::process::Command::new("systemctl")
        .args(["start", "--no-block", &format!("kaze-actualizar@{que}.service")])
        .spawn()
        .map(|mut hijo| std::thread::spawn(move || hijo.wait()));
}

/// Las versiones que conoce el sistema que hay puesto: la primera es la suya.
fn lanzamientos_puestos() -> Vec<Lanzamiento> {
    let ruta = de_prueba().map(|p| p.join("puestas.json")).unwrap_or_else(|| PathBuf::from(NOVEDADES));
    std::fs::read_to_string(ruta).map(|t| leer_lanzamientos(&t)).unwrap_or_default()
}

async fn bajar_lanzamientos() -> Vec<Lanzamiento> {
    if let Some(prueba) = de_prueba() {
        return std::fs::read_to_string(prueba.join("novedades.json")).map(|t| leer_lanzamientos(&t)).unwrap_or_default();
    }
    let orden = ["curl", "-fsSL", "--max-time", "8", NOVEDADES_PUBLICADAS];
    match crate::centro::servicios::ejecutar_con_tiempo(&orden, 10).await {
        Ok(texto) => leer_lanzamientos(&texto),
        Err(_) => Vec::new(),
    }
}

/// Qué versión de Kaze OS era cada compilación por la que ha pasado este equipo
/// (para poder decir a cuál se vuelve con "versión anterior").
fn archivo_historial() -> PathBuf {
    de_prueba().unwrap_or_else(kaze_ui::sistema::carpeta_config).join("versiones.json")
}

fn leer_historial() -> std::collections::HashMap<String, String> {
    std::fs::read_to_string(archivo_historial())
        .ok()
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default()
}

fn apuntar_en_historial(huella: &str, version: &str) {
    let mut historial = leer_historial();
    if historial.get(huella).is_some_and(|v| v == version) {
        return;
    }
    historial.insert(huella.to_string(), version.to_string());
    let ruta = archivo_historial();
    if let Some(carpeta) = ruta.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    if let Ok(texto) = serde_json::to_string(&historial) {
        let _ = std::fs::write(ruta, texto);
    }
}

/// Cómo se llama una compilación que no es la puesta: con su versión si se
/// sabe, y siempre con su número de compilación.
fn nombre_de(version: &Version, conocida: Option<&str>) -> String {
    let numero = compilacion(&version.fecha);
    match conocida {
        Some(conocida) if !conocida.is_empty() => format!("Kaze OS {conocida} (compilación {numero})"),
        _ => format!("Kaze OS, compilación {numero}"),
    }
}

/// La función que vuelve a pintar la página (se la pasan los botones a sí mismos).
type Repintar = std::rc::Rc<std::cell::RefCell<Option<std::rc::Rc<dyn Fn()>>>>;

/// Algo que se acaba de pedir desde la página y aún no ha contestado.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pedido {
    /// Cuándo se había tocado el archivo de estado al pedirlo: en cuanto cambia, ya está en marcha
    estado: Option<std::time::SystemTime>,
    cuando: std::time::Instant,
}

/// Si lo pedido no da señales en este tiempo, se deja de esperar.
const ESPERA_PEDIDO: Duration = Duration::from_secs(20);

fn tocado() -> Option<std::time::SystemTime> {
    std::fs::metadata(carpeta().join("estado")).and_then(|datos| datos.modified()).ok()
}

fn tarjeta(nombre: &str, detalle: &str, boton: Option<gtk::Widget>) -> gtk::Box {
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    fila.add_css_class("ajustes-tarjeta");
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_hexpand(true);
    textos.set_valign(gtk::Align::Center);
    textos.append(&izquierda(gtk::Label::new(Some(nombre))));
    if !detalle.is_empty() {
        textos.append(&nota(detalle));
    }
    fila.append(&textos);
    if let Some(boton) = boton {
        boton.set_valign(gtk::Align::Center);
        fila.append(&boton);
    }
    fila
}

fn boton(texto: &str, principal: bool, al_pulsar: impl Fn() + 'static) -> gtk::Widget {
    let boton = gtk::Button::with_label(texto);
    boton.add_css_class("ajustes-opcion");
    if principal {
        boton.add_css_class("elegida");
    }
    boton.connect_clicked(move |boton| {
        boton.set_sensitive(false);
        al_pulsar();
    });
    boton.upcast()
}

fn girando() -> gtk::Widget {
    let rueda = gtk::Spinner::new();
    rueda.start();
    rueda.upcast()
}

fn reiniciar() {
    let _ = std::process::Command::new("systemctl").arg("reboot").spawn();
}

/// La página "Actualizaciones" de Configuración.
pub fn pagina() -> gtk::Box {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("ajustes-pagina");
    pagina.append(&titulo("Actualizaciones"));
    let contenido = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.append(&contenido);

    let novedades: std::rc::Rc<std::cell::RefCell<Vec<Lanzamiento>>> = Default::default();
    // Lo último que se ha pedido desde aquí (para enseñar "un momento…" hasta que conteste)
    let pedido: std::rc::Rc<std::cell::Cell<Option<Pedido>>> = Default::default();
    let confirmar_volver = std::rc::Rc::new(std::cell::Cell::new(false));
    let anteriores_abiertas = std::rc::Rc::new(std::cell::Cell::new(false));
    let pintado: std::rc::Rc<std::cell::RefCell<String>> = Default::default();
    let repintar: Repintar = Default::default();

    let pintar: std::rc::Rc<dyn Fn()> = {
        let (contenido, novedades, pedido, confirmar_volver, anteriores_abiertas, pintado, repintar) = (
            contenido.clone(),
            novedades.clone(),
            pedido.clone(),
            confirmar_volver.clone(),
            anteriores_abiertas.clone(),
            pintado.clone(),
            repintar.clone(),
        );
        std::rc::Rc::new(move || {
            let sistema = std::fs::read_to_string(carpeta().join("sistema.json")).ok().and_then(|t| leer_sistema(&t));
            let paso = std::fs::read_to_string(carpeta().join("estado")).ok().and_then(|t| leer_paso(&t));
            // Lo pedido ya está en marcha (o ha terminado): deja de estar "pedido"
            if pedido.get().is_some_and(|p| p.estado != tocado() || p.cuando.elapsed() > ESPERA_PEDIDO) {
                pedido.set(None);
            }
            let huella = format!(
                "{sistema:?}{paso:?}{:?}{}{}",
                pedido.get(),
                confirmar_volver.get(),
                novedades.borrow().len()
            );
            if *pintado.borrow() == huella {
                return;
            }
            pintado.replace(huella);
            while let Some(hijo) = contenido.first_child() {
                contenido.remove(&hijo);
            }
            let de_nuevo = move |repintar: &Repintar| {
                let pintar = repintar.borrow().clone();
                if let Some(pintar) = pintar {
                    pintar();
                }
            };
            let pedir_y_pintar = |que: &'static str| {
                let (pedido, repintar) = (pedido.clone(), repintar.clone());
                move || {
                    pedido.set(Some(Pedido { estado: tocado(), cuando: std::time::Instant::now() }));
                    pedir(que);
                    de_nuevo(&repintar);
                }
            };

            let Some(sistema) = sistema else {
                contenido.append(&tarjeta(
                    "Mirando qué versión tienes…",
                    "Si esto no cambia, es que este equipo no se actualiza por aquí (pasa al probar Kaze en otro sistema).",
                    None,
                ));
                return;
            };

            // La versión puesta
            let puestos = lanzamientos_puestos();
            let mia = puestos.first();
            let publicados = novedades.borrow();
            let ultima = publicados.first().filter(|ultima| {
                mia.is_some_and(|mia| numeros(&ultima.version) > numeros(&mia.version))
            });
            let historial = leer_historial();
            if let Some(puesta) = &sistema.puesta {
                if let Some(mia) = mia {
                    apuntar_en_historial(&puesta.huella, &con_nombre(mia));
                }
                let caja = gtk::Box::new(gtk::Orientation::Horizontal, 14);
                caja.add_css_class("ajustes-tarjeta");
                caja.append(&kaze_ui::iconos::envuelto("actualizar", 24));
                let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
                let version = mia.map(con_nombre).unwrap_or_default();
                let nombre = izquierda(gtk::Label::new(Some(format!("Kaze OS {version}").trim())));
                nombre.add_css_class("grafica-nombre");
                textos.append(&nombre);
                let variante = if puesta.nvidia { " · con los drivers de NVIDIA" } else { "" };
                textos.append(&nota(&format!(
                    "Compilación {} · {}{variante}",
                    compilacion(&puesta.fecha),
                    fecha_legible(&puesta.fecha)
                )));
                caja.append(&textos);
                contenido.append(&caja);
            }
            let conocida = |version: &Version| historial.get(&version.huella).cloned();
            // La que hay publicada: si la lista ya anuncia una versión más nueva, es esa;
            // si no, es la misma versión vuelta a montar con las mejoras del sistema base
            let nombre_nueva = |version: &Version| match (conocida(version), ultima) {
                (Some(sabida), _) => nombre_de(version, Some(&sabida)),
                (None, Some(ultima)) => nombre_de(version, Some(&con_nombre(ultima))),
                (None, None) => nombre_de(version, mia.map(|m| m.version.as_str())),
            };

            // Qué toca
            let ocupado = pedido.get().is_some();
            let fila = match (paso, &sistema.preparada, &sistema.nueva) {
                (Some(Paso::ListaAnterior), _, _) => tarjeta(
                    "Al reiniciar volverás a la versión anterior",
                    "Tus archivos, tus apps y tus ajustes no cambian.",
                    Some(boton("Reiniciar ahora", true, reiniciar)),
                ),
                (Some(Paso::Descargando), _, _) => tarjeta(
                    "Descargando la versión nueva…",
                    "Puedes seguir usando el equipo y cerrar esta ventana. Tarda según tu conexión.",
                    Some(girando()),
                ),
                (Some(Paso::Volviendo), _, _) => tarjeta("Preparando la versión anterior…", "", Some(girando())),
                (_, Some(preparada), _) => tarjeta(
                    "La versión nueva está lista",
                    &format!(
                        "{}. Se activa al reiniciar; la de ahora se queda guardada por si hay que volver.",
                        nombre_nueva(preparada)
                    ),
                    Some(boton("Reiniciar ahora", true, reiniciar)),
                ),
                (Some(Paso::Comprobando), _, _) => tarjeta("Buscando actualizaciones…", "", Some(girando())),
                _ if ocupado => tarjeta("Un momento…", "", Some(girando())),
                (Some(Paso::Fallo(que)), _, _) => {
                    let (texto, accion): (&str, &'static str) = match que {
                        Que::Comprobar => ("No se ha podido mirar si hay actualizaciones", "comprobar"),
                        Que::Aplicar => ("La descarga no ha terminado bien", "aplicar"),
                        Que::Volver => ("No se ha podido preparar la versión anterior", "volver"),
                    };
                    tarjeta(
                        texto,
                        "Comprueba que hay Internet y vuelve a intentarlo.",
                        Some(boton("Reintentar", false, pedir_y_pintar(accion))),
                    )
                }
                (_, _, Some(nueva)) => tarjeta(
                    "Hay una versión nueva",
                    &format!(
                        "{}{}. Se descarga mientras usas el equipo y se activa al reiniciar.",
                        nombre_nueva(nueva),
                        if ultima.is_some() { "" } else { ", con las últimas mejoras del sistema" }
                    ),
                    Some(boton("Descargar e instalar", true, pedir_y_pintar("aplicar"))),
                ),
                (Some(Paso::Comprobado), _, _) => tarjeta(
                    "Kaze OS está al día",
                    "Tienes la última versión.",
                    Some(boton("Buscar otra vez", false, pedir_y_pintar("comprobar"))),
                ),
                _ => tarjeta(
                    "Buscar actualizaciones",
                    "Mira si hay una versión nueva de Kaze OS.",
                    Some(boton("Buscar", true, pedir_y_pintar("comprobar"))),
                ),
            };
            contenido.append(&fila);

            // Novedades: lo publicado si se ha podido bajar; si no, lo que trae el sistema
            let lista: &[Lanzamiento] = if publicados.is_empty() { &puestos } else { &publicados };
            if !lista.is_empty() {
                contenido.append(&subtitulo("Novedades de cada versión"));
                let tarjeta_de = |lanzamiento: &Lanzamiento| {
                    let caja = gtk::Box::new(gtk::Orientation::Vertical, 6);
                    caja.add_css_class("ajustes-tarjeta");
                    let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                    let nombre = izquierda(gtk::Label::new(Some(&format!("Kaze OS {}", con_nombre(lanzamiento)))));
                    nombre.add_css_class("actualizar-version");
                    nombre.set_hexpand(true);
                    cabecera.append(&nombre);
                    let etiqueta = match mia.map(|mia| numeros(&lanzamiento.version).cmp(&numeros(&mia.version))) {
                        Some(std::cmp::Ordering::Greater) => Some("Nueva"),
                        Some(std::cmp::Ordering::Equal) => Some("La que tienes"),
                        _ => None,
                    };
                    if let Some(texto) = etiqueta {
                        let marca = gtk::Label::new(Some(texto));
                        marca.add_css_class(if texto == "Nueva" { "actualizar-nuevo" } else { "actualizar-puesta" });
                        marca.set_valign(gtk::Align::Center);
                        cabecera.append(&marca);
                    }
                    let fecha = gtk::Label::new(Some(&dia_legible(&lanzamiento.fecha)));
                    fecha.add_css_class("ajustes-nota");
                    fecha.set_valign(gtk::Align::Center);
                    cabecera.append(&fecha);
                    caja.append(&cabecera);
                    if !lanzamiento.titulo.is_empty() {
                        caja.append(&nota(&lanzamiento.titulo));
                    }
                    for cambio in &lanzamiento.cambios {
                        let linea = izquierda(gtk::Label::new(Some(&format!("•  {cambio}"))));
                        linea.set_wrap(true);
                        linea.set_xalign(0.0);
                        linea.add_css_class("actualizar-cambio");
                        caja.append(&linea);
                    }
                    caja
                };
                let (recientes, anteriores) = lista.split_at(a_la_vista(lista, mia.map(|mia| mia.version.as_str())));
                for lanzamiento in recientes {
                    contenido.append(&tarjeta_de(lanzamiento));
                }
                // Las de antes, plegadas: están, pero no alargan la página
                if !anteriores.is_empty() {
                    let desplegable = gtk::Expander::new(Some("Versiones anteriores"));
                    desplegable.add_css_class("actualizar-anteriores");
                    desplegable.set_expanded(anteriores_abiertas.get());
                    let abiertas = anteriores_abiertas.clone();
                    desplegable.connect_expanded_notify(move |desplegable| abiertas.set(desplegable.is_expanded()));
                    let caja = gtk::Box::new(gtk::Orientation::Vertical, 0);
                    for lanzamiento in anteriores {
                        caja.append(&tarjeta_de(lanzamiento));
                    }
                    desplegable.set_child(Some(&caja));
                    contenido.append(&desplegable);
                }
            }

            // Volver atrás
            if let Some(anterior) = &sistema.anterior
                && !matches!(paso, Some(Paso::ListaAnterior | Paso::Volviendo))
            {
                contenido.append(&subtitulo("Versión anterior"));
                let detalle = format!(
                    "{}, del {}. Si algo va peor desde la última actualización, puedes volver a ella: \
                     tus archivos, tus apps y tus ajustes no cambian.",
                    nombre_de(anterior, conocida(anterior).as_deref()),
                    fecha_legible(&anterior.fecha)
                );
                let fila = if confirmar_volver.get() {
                    let botones = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                    let (cancelar_estado, cancelar_pintar) = (confirmar_volver.clone(), repintar.clone());
                    botones.append(&boton("Cancelar", false, move || {
                        cancelar_estado.set(false);
                        de_nuevo(&cancelar_pintar);
                    }));
                    let (volver_estado, volver) = (confirmar_volver.clone(), pedir_y_pintar("volver"));
                    botones.append(&boton("Sí, volver", true, move || {
                        volver_estado.set(false);
                        volver();
                    }));
                    tarjeta("¿Volver a la versión anterior?", "Se cambia al reiniciar el equipo.", Some(botones.upcast()))
                } else {
                    let (estado, pintar) = (confirmar_volver.clone(), repintar.clone());
                    tarjeta(
                        "Volver a la versión anterior",
                        &detalle,
                        Some(boton("Volver…", false, move || {
                            estado.set(true);
                            de_nuevo(&pintar);
                        })),
                    )
                };
                contenido.append(&fila);
            }
        })
    };
    repintar.replace(Some(pintar.clone()));

    // Mientras la página se ve: se pregunta qué versión hay y se sigue lo que pase
    let viva = std::rc::Rc::new(std::cell::Cell::new(false));
    let (al_ver, viva_al_ver, novedades_al_ver) = (pintar.clone(), viva.clone(), novedades.clone());
    pagina.connect_map(move |_| {
        if viva_al_ver.replace(true) {
            return;
        }
        pedir("info");
        al_ver();
        let (pintar, viva) = (al_ver.clone(), viva_al_ver.clone());
        glib::spawn_future_local(async move {
            while viva.get() {
                glib::timeout_future(Duration::from_millis(1500)).await;
                pintar();
            }
        });
        let (pintar, novedades) = (al_ver.clone(), novedades_al_ver.clone());
        glib::spawn_future_local(async move {
            let bajadas = bajar_lanzamientos().await;
            if !bajadas.is_empty() {
                novedades.replace(bajadas);
                pintar();
            }
        });
    });
    pagina.connect_unmap(move |_| viva.set(false));
    pagina
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const SISTEMA: &str = r#"{"apiVersion":"org.containers.bootc/v1","kind":"BootcHost","spec":{"image":{"image":"ghcr.io/fersegv/kaze-os-nvidia:latest","transport":"registry"}},
      "status":{"staged":null,
        "booted":{"image":{"image":{"image":"ghcr.io/fersegv/kaze-os-nvidia:latest","transport":"registry"},"version":"45.20261201","timestamp":"2026-12-01T12:06:59Z","imageDigest":"sha256:e77c"},
                  "cachedUpdate":{"image":{"image":"ghcr.io/fersegv/kaze-os-nvidia:latest","transport":"registry"},"version":"45.20261201","timestamp":"2026-12-01T14:01:56Z","imageDigest":"sha256:025b"}},
        "rollback":{"image":{"image":{"image":"ghcr.io/fersegv/kaze-os:latest","transport":"registry"},"version":"45.20261130","timestamp":"2026-11-30T21:50:10Z","imageDigest":"sha256:7128"}}}}"#;

    #[test]
    fn las_versiones_de_antes_van_plegadas() {
        let lista: Vec<Lanzamiento> = ["0.9.2", "0.9.1", "0.9.0", "0.8.0", "0.7.1", "0.7.0", "0.6.1"]
            .iter()
            .map(|version| Lanzamiento {
                version: version.to_string(),
                nombre: String::new(),
                titulo: String::new(),
                fecha: String::new(),
                cambios: Vec::new(),
            })
            .collect();
        assert_eq!(a_la_vista(&lista, Some("0.9.1")), 4);
        assert_eq!(a_la_vista(&lista, None), 4);
        // Con una versión más vieja puesta, se ve hasta la tuya
        assert_eq!(a_la_vista(&lista, Some("0.7.0")), 6);
        assert_eq!(a_la_vista(&lista[4..], Some("0.9.1")), 1);
        assert_eq!(a_la_vista(&[], Some("0.9.1")), 0);
    }

    #[test]
    fn se_entiende_lo_que_cuenta_bootc() {
        let sistema = leer_sistema(SISTEMA).unwrap();
        let puesta = sistema.puesta.unwrap();
        assert_eq!(puesta.version, "45.20261201");
        assert!(puesta.nvidia);
        assert_eq!(sistema.nueva.unwrap().fecha, "2026-12-01T14:01:56Z");
        assert_eq!(sistema.preparada, None);
        let anterior = sistema.anterior.unwrap();
        assert_eq!(anterior.version, "45.20261130");
        assert!(!anterior.nvidia);
        // Si lo publicado es lo que ya hay puesto, no hay nada nuevo
        let al_dia = SISTEMA.replace("sha256:025b", "sha256:e77c");
        assert_eq!(leer_sistema(&al_dia).unwrap().nueva, None);
        assert_eq!(leer_sistema("no es json"), None);
        assert_eq!(leer_sistema("{}"), None);
    }

    #[test]
    fn pasos() {
        assert_eq!(leer_paso("comprobando\n"), Some(Paso::Comprobando));
        assert_eq!(leer_paso("comprobado"), Some(Paso::Comprobado));
        assert_eq!(leer_paso("descargando"), Some(Paso::Descargando));
        assert_eq!(leer_paso("listo"), Some(Paso::Lista));
        assert_eq!(leer_paso("listo anterior"), Some(Paso::ListaAnterior));
        assert_eq!(leer_paso("fallo aplicar"), Some(Paso::Fallo(Que::Aplicar)));
        assert_eq!(leer_paso("fallo volver"), Some(Paso::Fallo(Que::Volver)));
        assert_eq!(leer_paso("fallo comprobar"), Some(Paso::Fallo(Que::Comprobar)));
        assert_eq!(leer_paso(""), None);
    }

    #[test]
    fn versiones_con_su_numero_y_su_nombre() {
        let json = r#"{"versiones":[
            {"version":"0.5.0","nombre":"Mistral","titulo":"Actualizaciones","fecha":"2026-12-01","cambios":["Una","Dos"]},
            {"version":"0.10.0","nombre":"Cierzo","titulo":"Futuro","fecha":"2027-01-01","cambios":[]},
            {"version":"0.6.1","nombre":"","titulo":"","fecha":"2026-12-02"},
            {"version":"rara","nombre":"x"}]}"#;
        let lista = leer_lanzamientos(json);
        let versiones: Vec<&str> = lista.iter().map(|l| l.version.as_str()).collect();
        assert_eq!(versiones, ["0.10.0", "0.6.1", "0.5.0"]);
        assert_eq!(con_nombre(&lista[0]), "0.10.0 «Cierzo»");
        assert_eq!(con_nombre(&lista[1]), "0.6.1");
        assert_eq!(lista[2].cambios, ["Una", "Dos"]);
        assert!(leer_lanzamientos("[]").is_empty());
        assert!(leer_lanzamientos("no es json").is_empty());
        assert!(numeros("0.6.1") > numeros("0.6.0"));
        assert!(numeros("0.10.0") > numeros("0.9.3"));
        assert!(numeros("").is_empty());
    }

    #[test]
    fn cada_compilacion_tiene_su_numero() {
        assert_eq!(compilacion("2026-12-01T12:06:59Z"), "20261201.1206");
        assert_eq!(compilacion("2026-12-01T14:01:56Z"), "20261201.1401");
        assert_eq!(compilacion(""), "");
        let version = Version { fecha: "2026-12-01T12:06:59Z".into(), ..Default::default() };
        assert_eq!(nombre_de(&version, Some("0.6.0 «Tramontana»")), "Kaze OS 0.6.0 «Tramontana» (compilación 20261201.1206)");
        assert_eq!(nombre_de(&version, None), "Kaze OS, compilación 20261201.1206");
    }

    #[test]
    fn la_lista_que_viene_con_kaze_se_lee() {
        let lista = leer_lanzamientos(include_str!("../../sistema/usr/share/kaze/novedades.json"));
        assert!(lista.len() >= 2);
        for lanzamiento in &lista {
            assert!(!lanzamiento.nombre.is_empty() && !lanzamiento.titulo.is_empty() && !lanzamiento.cambios.is_empty());
            assert_eq!(lanzamiento.fecha.len(), 10);
        }
    }
}
