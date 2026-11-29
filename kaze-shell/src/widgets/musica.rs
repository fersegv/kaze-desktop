//! Widget de música: lo que suena en Spotify (o en cualquier reproductor que hable
//! MPRIS, el "idioma" estándar de los reproductores en Linux: Firefox, Chrome, VLC,
//! Rhythmbox…), con la carátula, el progreso y los controles.
//!
//! La tarjeta se tiñe del color de la carátula. Clic en la carátula: trae el
//! reproductor al frente. Clic en la barra de progreso: salta a ese punto.

use std::{
    cell::{Cell, RefCell},
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    path::PathBuf,
    rc::{Rc, Weak},
    time::Duration,
};

use gtk::{gdk, gdk_pixbuf, gio, glib, prelude::*};

use super::{
    ajustes::Id,
    comun::{self, Tarjeta},
};
use crate::centro::servicios;

const RUTA: &str = "/org/mpris/MediaPlayer2";
const REPRODUCTOR: &str = "org.mpris.MediaPlayer2.Player";
const PREFIJO: &str = "org.mpris.MediaPlayer2.";

/// Lo que sabemos de un reproductor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Estado {
    pub bus: String,
    pub app: String,
    pub titulo: String,
    pub artistas: String,
    pub caratula: Option<String>,
    pub pista: Option<String>,
    pub sonando: bool,
    /// En microsegundos
    pub duracion: i64,
    pub posicion: i64,
    pub puede_saltar: bool,
}

struct Interior {
    conexion: RefCell<Option<gio::DBusConnection>>,
    _avisos: RefCell<Vec<gio::SignalSubscription>>,
    actual: RefCell<Option<Estado>>,
    /// El último reproductor elegido (si dos suenan a la vez, nos quedamos con este)
    preferido: RefCell<Option<String>>,
    pidiendo: Cell<bool>,
    caratula_cargada: RefCell<Option<String>>,
    /// La posición se cuenta desde el último dato: (posición, cuándo)
    reloj: Cell<(i64, i64)>,
    // Lo que se ve
    tenir: comun::Tintador,
    pila: gtk::Stack,
    imagen: gtk::Picture,
    nota: gtk::Box,
    app: gtk::Label,
    titulo: gtk::Label,
    artistas: gtk::Label,
    progreso: gtk::DrawingArea,
    fraccion: Rc<Cell<f64>>,
    tiempo: gtk::Label,
    duracion: gtk::Label,
    play_dibujo: gtk::DrawingArea,
    sonando_dibujo: Rc<Cell<bool>>,
    anterior: gtk::Button,
    siguiente: gtk::Button,
}

pub fn crear() -> gtk::Widget {
    let tarjeta = Tarjeta::nueva("widget-musica", Id::Musica.tamano());

    // Sin nada sonando
    let vacio = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    vacio.set_valign(gtk::Align::Center);
    let icono_vacio = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    icono_vacio.add_css_class("musica-caratula-vacia");
    icono_vacio.set_size_request(80, 80);
    let nota_grande = kaze_ui::iconos::imagen("musica", 32);
    nota_grande.set_hexpand(true);
    nota_grande.set_halign(gtk::Align::Center);
    icono_vacio.append(&nota_grande);
    let textos_vacio = gtk::Box::new(gtk::Orientation::Vertical, 3);
    textos_vacio.set_valign(gtk::Align::Center);
    textos_vacio.append(&comun::etiqueta("No suena nada", &["musica-titulo"]));
    let pista_vacio = comun::etiqueta("Pon algo en Spotify o en cualquier reproductor y aparecerá aquí.", &["widget-dim", "widget-pequeno"]);
    pista_vacio.set_wrap(true);
    pista_vacio.set_max_width_chars(26);
    textos_vacio.append(&pista_vacio);
    vacio.append(&icono_vacio);
    vacio.append(&textos_vacio);

    // Sonando
    let lleno = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    let marco_imagen = gtk::Overlay::new();
    marco_imagen.add_css_class("musica-caratula");
    marco_imagen.set_overflow(gtk::Overflow::Hidden);
    marco_imagen.set_size_request(112, 112);
    marco_imagen.set_valign(gtk::Align::Center);
    let nota = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    nota.add_css_class("musica-caratula-vacia");
    let nota_icono = kaze_ui::iconos::imagen("musica", 36);
    nota_icono.set_hexpand(true);
    nota.append(&nota_icono);
    marco_imagen.set_child(Some(&nota));
    let imagen = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).can_shrink(true).build();
    marco_imagen.add_overlay(&imagen);
    marco_imagen.set_tooltip_text(Some("Abrir el reproductor"));
    marco_imagen.set_cursor_from_name(Some("pointer"));

    let derecha = gtk::Box::new(gtk::Orientation::Vertical, 0);
    derecha.set_hexpand(true);
    derecha.set_valign(gtk::Align::Center);
    let app = comun::etiqueta("", &["musica-app"]);
    let titulo = comun::etiqueta("", &["musica-titulo"]);
    titulo.set_ellipsize(gtk::pango::EllipsizeMode::End);
    titulo.set_max_width_chars(1);
    titulo.set_hexpand(true);
    let artistas = comun::etiqueta("", &["widget-dim", "musica-artista"]);
    artistas.set_ellipsize(gtk::pango::EllipsizeMode::End);
    artistas.set_max_width_chars(1);

    let fraccion = Rc::new(Cell::new(0.0_f64));
    let progreso = gtk::DrawingArea::new();
    progreso.set_content_height(14);
    progreso.add_css_class("musica-progreso");
    progreso.set_cursor_from_name(Some("pointer"));
    let fraccion_dibujo = fraccion.clone();
    progreso.set_draw_func(move |area, cairo, ancho, alto| {
        let (ancho, alto) = (ancho as f64, alto as f64);
        let y = alto / 2.0 - 2.0;
        let (r, g, b) = comun::color_texto(area);
        cairo.set_source_rgba(r, g, b, 0.16);
        comun::redondeado(cairo, 0.0, y, ancho, 4.0, 2.0);
        let _ = cairo.fill();
        let lleno = (ancho * fraccion_dibujo.get().clamp(0.0, 1.0)).max(4.0);
        cairo.set_source_rgba(r, g, b, 0.9);
        comun::redondeado(cairo, 0.0, y, lleno, 4.0, 2.0);
        let _ = cairo.fill();
    });
    let tiempos = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let tiempo = comun::etiqueta("0:00", &["widget-dim", "musica-tiempo"]);
    tiempo.set_hexpand(true);
    let duracion = comun::etiqueta("0:00", &["widget-dim", "musica-tiempo"]);
    tiempos.append(&tiempo);
    tiempos.append(&duracion);

    let controles = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    controles.set_halign(gtk::Align::Center);
    controles.add_css_class("musica-controles");
    let anterior = kaze_ui::iconos::boton("anterior", "Anterior");
    let siguiente = kaze_ui::iconos::boton("siguiente", "Siguiente");
    anterior.add_css_class("widget-boton");
    siguiente.add_css_class("widget-boton");
    let sonando_dibujo = Rc::new(Cell::new(false));
    let play_dibujo = gtk::DrawingArea::new();
    play_dibujo.set_content_width(14);
    play_dibujo.set_content_height(14);
    play_dibujo.set_halign(gtk::Align::Center);
    play_dibujo.set_valign(gtk::Align::Center);
    let sonando_para_dibujo = sonando_dibujo.clone();
    play_dibujo.set_draw_func(move |area, cairo, ancho, alto| {
        let (r, g, b) = comun::color_texto(area);
        cairo.set_source_rgb(r, g, b);
        let (w, h) = (ancho as f64, alto as f64);
        if sonando_para_dibujo.get() {
            comun::redondeado(cairo, w * 0.16, h * 0.08, w * 0.24, h * 0.84, 1.2);
            comun::redondeado(cairo, w * 0.60, h * 0.08, w * 0.24, h * 0.84, 1.2);
        } else {
            cairo.move_to(w * 0.22, h * 0.06);
            cairo.line_to(w * 0.92, h * 0.5);
            cairo.line_to(w * 0.22, h * 0.94);
            cairo.close_path();
        }
        let _ = cairo.fill();
    });
    let play = gtk::Button::builder().child(&play_dibujo).tooltip_text("Reproducir o pausar").build();
    play.add_css_class("musica-play");
    controles.append(&anterior);
    controles.append(&play);
    controles.append(&siguiente);

    derecha.append(&app);
    derecha.append(&titulo);
    derecha.append(&artistas);
    derecha.append(&progreso);
    derecha.append(&tiempos);
    derecha.append(&controles);
    lleno.append(&marco_imagen);
    lleno.append(&derecha);

    let pila = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(180)
        .vexpand(true)
        .build();
    pila.add_named(&vacio, Some("vacio"));
    pila.add_named(&lleno, Some("lleno"));
    tarjeta.caja.append(&pila);

    let i = Rc::new(Interior {
        conexion: RefCell::new(None),
        _avisos: RefCell::new(Vec::new()),
        actual: RefCell::new(None),
        preferido: RefCell::new(None),
        pidiendo: Cell::new(false),
        caratula_cargada: RefCell::new(None),
        reloj: Cell::new((0, 0)),
        tenir: Box::new(tarjeta.tintador()),
        pila,
        imagen,
        nota,
        app,
        titulo,
        artistas,
        progreso: progreso.clone(),
        fraccion,
        tiempo,
        duracion,
        play_dibujo,
        sonando_dibujo,
        anterior: anterior.clone(),
        siguiente: siguiente.clone(),
    });

    // Botones
    let pulsar = |metodo: &'static str, debil: Weak<Interior>| {
        move |_: &gtk::Button| {
            if let Some(i) = debil.upgrade() {
                llamar(&i, REPRODUCTOR, metodo, None);
            }
        }
    };
    play.connect_clicked(pulsar("PlayPause", Rc::downgrade(&i)));
    anterior.connect_clicked(pulsar("Previous", Rc::downgrade(&i)));
    siguiente.connect_clicked(pulsar("Next", Rc::downgrade(&i)));
    let clic_caratula = gtk::GestureClick::new();
    let debil = Rc::downgrade(&i);
    clic_caratula.connect_released(move |_, _, _, _| {
        if let Some(i) = debil.upgrade() {
            llamar(&i, "org.mpris.MediaPlayer2", "Raise", None);
        }
    });
    marco_imagen.add_controller(clic_caratula);
    // Saltar a un punto de la canción
    let clic_progreso = gtk::GestureClick::new();
    let debil = Rc::downgrade(&i);
    clic_progreso.connect_released(move |gesto, _, x, _| {
        let Some(i) = debil.upgrade() else { return };
        let ancho = gesto.widget().map(|w| w.width()).unwrap_or(1).max(1) as f64;
        let Some(estado) = i.actual.borrow().clone() else { return };
        let (Some(pista), true) = (estado.pista.clone(), estado.duracion > 0) else { return };
        let Ok(ruta) = glib::variant::ObjectPath::try_from(pista) else { return };
        let destino = ((x / ancho).clamp(0.0, 1.0) * estado.duracion as f64) as i64;
        let parametros = glib::Variant::tuple_from_iter([ruta.to_variant(), destino.to_variant()]);
        llamar(&i, REPRODUCTOR, "SetPosition", Some(parametros));
        i.reloj.set((destino, glib::monotonic_time()));
        pintar_progreso(&i);
    });
    progreso.add_controller(clic_progreso);

    // Conectar con el bus de la sesión y escuchar a los reproductores
    let debil = Rc::downgrade(&i);
    glib::spawn_future_local(async move {
        let Ok(conexion) = gio::bus_get_future(gio::BusType::Session).await else { return };
        let Some(i) = debil.upgrade() else { return };
        let mut avisos = Vec::new();
        let debil = Rc::downgrade(&i);
        avisos.push(conexion.subscribe_to_signal(
            None,
            Some("org.freedesktop.DBus.Properties"),
            Some("PropertiesChanged"),
            Some(RUTA),
            None,
            gio::DBusSignalFlags::NONE,
            move |_| {
                if let Some(i) = debil.upgrade() {
                    pedir_estado(&i);
                }
            },
        ));
        let debil = Rc::downgrade(&i);
        avisos.push(conexion.subscribe_to_signal(
            Some("org.freedesktop.DBus"),
            Some("org.freedesktop.DBus"),
            Some("NameOwnerChanged"),
            Some("/org/freedesktop/DBus"),
            None,
            gio::DBusSignalFlags::NONE,
            move |senal| {
                let nombre = senal.parameters.child_value(0).str().map(str::to_string).unwrap_or_default();
                if nombre.starts_with(PREFIJO)
                    && let Some(i) = debil.upgrade()
                {
                    pedir_estado(&i);
                }
            },
        ));
        let debil = Rc::downgrade(&i);
        avisos.push(conexion.subscribe_to_signal(
            None,
            Some(REPRODUCTOR),
            Some("Seeked"),
            Some(RUTA),
            None,
            gio::DBusSignalFlags::NONE,
            move |senal| {
                if let Some(i) = debil.upgrade()
                    && let Some(posicion) = senal.parameters.child_value(0).get::<i64>()
                {
                    i.reloj.set((posicion, glib::monotonic_time()));
                    pintar_progreso(&i);
                }
            },
        ));
        i.conexion.replace(Some(conexion));
        i._avisos.replace(avisos);
        pedir_estado(&i);
    });

    // El progreso avanza solo; cada 5 s se pregunta la posición de verdad
    let debil = Rc::downgrade(&i);
    let vueltas = Cell::new(0u32);
    comun::repetir(&tarjeta.raiz, Duration::from_millis(500), move |_| {
        let Some(i) = debil.upgrade() else { return };
        let sonando = i.actual.borrow().as_ref().is_some_and(|e| e.sonando);
        if sonando {
            pintar_progreso(&i);
            vueltas.set(vueltas.get() + 1);
            if vueltas.get().is_multiple_of(10) {
                pedir_posicion(&i);
            }
        }
    });

    let todo = i.clone();
    tarjeta.raiz.connect_unrealize(move |_| {
        let _ = &todo;
    });
    // Al cambiar de tema, los dibujos cambian de color
    let (d1, d2) = (progreso.downgrade(), i.play_dibujo.downgrade());
    kaze_ui::tema::al_cambiar_apariencia(move |_| {
        for d in [d1.upgrade(), d2.upgrade()].into_iter().flatten() {
            d.queue_draw();
        }
    });
    tarjeta.raiz.upcast()
}

// ───────────── Hablar con los reproductores ─────────────

fn llamar(i: &Interior, interfaz: &str, metodo: &str, parametros: Option<glib::Variant>) {
    let (Some(conexion), Some(bus)) = (i.conexion.borrow().clone(), i.actual.borrow().as_ref().map(|e| e.bus.clone())) else {
        return;
    };
    let (interfaz, metodo) = (interfaz.to_string(), metodo.to_string());
    glib::spawn_future_local(async move {
        let _ = conexion
            .call_future(Some(&bus), RUTA, &interfaz, &metodo, parametros.as_ref(), None, gio::DBusCallFlags::NONE, 3000)
            .await;
    });
}

/// Pregunta a todos los reproductores cómo están (agrupando avisos seguidos).
fn pedir_estado(i: &Rc<Interior>) {
    if i.pidiendo.replace(true) {
        return;
    }
    let Some(conexion) = i.conexion.borrow().clone() else {
        i.pidiendo.set(false);
        return;
    };
    let debil = Rc::downgrade(i);
    glib::spawn_future_local(async move {
        glib::timeout_future(Duration::from_millis(80)).await;
        let estados = leer_reproductores(&conexion).await;
        let Some(i) = debil.upgrade() else { return };
        i.pidiendo.set(false);
        let elegido = elegir(&estados, i.preferido.borrow().as_deref());
        if let Some(e) = &elegido {
            i.preferido.replace(Some(e.bus.clone()));
            i.reloj.set((e.posicion, glib::monotonic_time()));
        }
        i.actual.replace(elegido.clone());
        pintar(&i, elegido.as_ref());
    });
}

fn pedir_posicion(i: &Rc<Interior>) {
    let (Some(conexion), Some(bus)) = (i.conexion.borrow().clone(), i.actual.borrow().as_ref().map(|e| e.bus.clone())) else {
        return;
    };
    let debil = Rc::downgrade(i);
    glib::spawn_future_local(async move {
        let parametros = (REPRODUCTOR, "Position").to_variant();
        let Ok(respuesta) = conexion
            .call_future(
                Some(&bus),
                RUTA,
                "org.freedesktop.DBus.Properties",
                "Get",
                Some(&parametros),
                None,
                gio::DBusCallFlags::NONE,
                2000,
            )
            .await
        else {
            return;
        };
        let posicion = respuesta.child_value(0).as_variant().and_then(|v| v.get::<i64>());
        if let (Some(i), Some(posicion)) = (debil.upgrade(), posicion)
            && posicion > 0
        {
            i.reloj.set((posicion, glib::monotonic_time()));
            pintar_progreso(&i);
        }
    });
}

async fn leer_reproductores(conexion: &gio::DBusConnection) -> Vec<Estado> {
    let Ok(nombres) = conexion
        .call_future(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "ListNames",
            None,
            None,
            gio::DBusCallFlags::NONE,
            2000,
        )
        .await
    else {
        return Vec::new();
    };
    let nombres: Vec<String> = nombres.child_value(0).get::<Vec<String>>().unwrap_or_default();
    let mut estados = Vec::new();
    for bus in nombres.into_iter().filter(|n| n.starts_with(PREFIJO)) {
        let todo = conexion
            .call_future(
                Some(&bus),
                RUTA,
                "org.freedesktop.DBus.Properties",
                "GetAll",
                Some(&(REPRODUCTOR,).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                2000,
            )
            .await;
        let Ok(todo) = todo else { continue };
        let identidad = conexion
            .call_future(
                Some(&bus),
                RUTA,
                "org.freedesktop.DBus.Properties",
                "Get",
                Some(&("org.mpris.MediaPlayer2", "Identity").to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                2000,
            )
            .await
            .ok()
            .and_then(|v| v.child_value(0).as_variant())
            .and_then(|v| v.str().map(str::to_string));
        if let Some(estado) = analizar(&bus, &todo.child_value(0), identidad) {
            estados.push(estado);
        }
    }
    estados
}

/// Lee las propiedades de un reproductor (un diccionario `a{sv}`).
pub fn analizar(bus: &str, propiedades: &glib::Variant, identidad: Option<String>) -> Option<Estado> {
    let dict = glib::VariantDict::new(Some(propiedades));
    let texto = |d: &glib::VariantDict, clave: &str| d.lookup_value(clave, None).and_then(|v| v.str().map(str::to_string));
    let estado_texto = texto(&dict, "PlaybackStatus").unwrap_or_default();
    let metadatos = dict.lookup_value("Metadata", Some(glib::VariantTy::VARDICT))?;
    let meta = glib::VariantDict::new(Some(&metadatos));
    let titulo = texto(&meta, "xesam:title").unwrap_or_default();
    let artistas = meta
        .lookup_value("xesam:artist", None)
        .and_then(|v| v.get::<Vec<String>>().or_else(|| v.str().map(|s| vec![s.to_string()])))
        .unwrap_or_default()
        .join(", ");
    let entero = |v: Option<glib::Variant>| -> i64 {
        v.and_then(|v| v.get::<i64>().or_else(|| v.get::<u64>().map(|n| n as i64)).or_else(|| v.get::<i32>().map(i64::from)))
            .unwrap_or(0)
    };
    let duracion = entero(meta.lookup_value("mpris:length", None));
    let posicion = entero(dict.lookup_value("Position", None));
    let pista = meta.lookup_value("mpris:trackid", None).and_then(|v| v.str().map(str::to_string));
    let caratula = texto(&meta, "mpris:artUrl").filter(|u| !u.is_empty());
    let puede = |clave: &str| dict.lookup_value(clave, None).and_then(|v| v.get::<bool>()).unwrap_or(true);
    if titulo.is_empty() && estado_texto != "Playing" {
        return None;
    }
    let app = identidad.unwrap_or_else(|| {
        let corto = bus.trim_start_matches(PREFIJO).split('.').next().unwrap_or("");
        let mut letras = corto.chars();
        letras.next().map(|c| c.to_uppercase().chain(letras).collect()).unwrap_or_default()
    });
    Some(Estado {
        bus: bus.to_string(),
        app,
        titulo,
        artistas,
        caratula,
        pista,
        sonando: estado_texto == "Playing",
        duracion,
        posicion,
        puede_saltar: puede("CanGoNext") || puede("CanGoPrevious"),
    })
}

/// Cuál enseñar: el que suena (si suenan varios, el de antes); si no suena ninguno,
/// el de antes; si no, el primero.
pub fn elegir(estados: &[Estado], preferido: Option<&str>) -> Option<Estado> {
    let es_preferido = |e: &Estado| Some(e.bus.as_str()) == preferido;
    let sonando: Vec<&Estado> = estados.iter().filter(|e| e.sonando).collect();
    sonando
        .iter()
        .find(|e| es_preferido(e))
        .or(sonando.first())
        .copied()
        .or_else(|| estados.iter().find(|e| es_preferido(e)))
        .or(estados.first())
        .cloned()
}

// ───────────── Pintar ─────────────

fn minutos(microsegundos: i64) -> String {
    let segundos = (microsegundos.max(0) / 1_000_000) as u64;
    if segundos >= 3600 {
        format!("{}:{:02}:{:02}", segundos / 3600, segundos / 60 % 60, segundos % 60)
    } else {
        format!("{}:{:02}", segundos / 60, segundos % 60)
    }
}

fn pintar_progreso(i: &Interior) {
    let Some(estado) = i.actual.borrow().clone() else { return };
    let (base, cuando) = i.reloj.get();
    let posicion = if estado.sonando {
        base + (glib::monotonic_time() - cuando)
    } else {
        base
    };
    let posicion = if estado.duracion > 0 { posicion.min(estado.duracion) } else { posicion };
    let fraccion = if estado.duracion > 0 { posicion as f64 / estado.duracion as f64 } else { 0.0 };
    i.fraccion.set(fraccion);
    i.progreso.queue_draw();
    i.tiempo.set_label(&minutos(posicion));
    i.duracion.set_label(&if estado.duracion > 0 { minutos(estado.duracion) } else { String::new() });
}

fn pintar(i: &Rc<Interior>, estado: Option<&Estado>) {
    let Some(estado) = estado else {
        i.pila.set_visible_child_name("vacio");
        (i.tenir)(None);
        i.caratula_cargada.replace(None);
        return;
    };
    i.pila.set_visible_child_name("lleno");
    i.app.set_label(&estado.app.to_uppercase());
    i.titulo.set_label(&estado.titulo);
    i.artistas.set_label(&estado.artistas);
    i.artistas.set_visible(!estado.artistas.is_empty());
    i.sonando_dibujo.set(estado.sonando);
    i.play_dibujo.queue_draw();
    i.anterior.set_sensitive(estado.puede_saltar);
    i.siguiente.set_sensitive(estado.puede_saltar);
    pintar_progreso(i);

    if *i.caratula_cargada.borrow() != estado.caratula {
        i.caratula_cargada.replace(estado.caratula.clone());
        match estado.caratula.clone() {
            Some(url) => cargar_caratula(i, url),
            None => {
                i.imagen.set_paintable(None::<&gdk::Texture>);
                i.nota.set_visible(true);
                (i.tenir)(None);
            }
        }
    }
}

fn carpeta_caratulas() -> PathBuf {
    glib::user_cache_dir().join("kaze").join("caratulas")
}

fn cargar_caratula(i: &Rc<Interior>, url: String) {
    let debil = Rc::downgrade(i);
    glib::spawn_future_local(async move {
        let ruta = if let Some(local) = url.strip_prefix("file://") {
            Some(PathBuf::from(glib::Uri::unescape_string(local, None::<&str>).map(|s| s.to_string()).unwrap_or(local.into())))
        } else if url.starts_with("http://") || url.starts_with("https://") {
            let mut h = DefaultHasher::new();
            url.hash(&mut h);
            let carpeta = carpeta_caratulas();
            let _ = std::fs::create_dir_all(&carpeta);
            let ruta = carpeta.join(format!("{:016x}", h.finish()));
            if !ruta.exists() {
                let destino = ruta.to_string_lossy().to_string();
                let bajada = servicios::ejecutar_con_tiempo(&["curl", "-fsSL", "--max-time", "8", "-o", &destino, &url], 10).await;
                if bajada.is_err() {
                    let _ = std::fs::remove_file(&ruta);
                }
            }
            ruta.exists().then_some(ruta)
        } else {
            None
        };
        let Some(i) = debil.upgrade() else { return };
        // Si mientras tanto ya ha cambiado de canción, esta carátula ya no toca
        if i.caratula_cargada.borrow().as_deref() != Some(url.as_str()) {
            return;
        }
        let textura = ruta.as_ref().and_then(|r| gdk::Texture::from_filename(r).ok());
        i.nota.set_visible(textura.is_none());
        i.imagen.set_paintable(textura.as_ref());
        (i.tenir)(ruta.as_ref().and_then(|r| color_dominante(r)));
    });
}

/// El color que más destaca de una imagen (el medio, dando más peso a los colores vivos).
fn color_dominante(ruta: &std::path::Path) -> Option<(f64, f64, f64)> {
    let pixbuf = gdk_pixbuf::Pixbuf::from_file_at_scale(ruta, 24, 24, false).ok()?;
    let (ancho, alto, fila, canales) = (pixbuf.width() as usize, pixbuf.height() as usize, pixbuf.rowstride() as usize, pixbuf.n_channels() as usize);
    let bytes = pixbuf.read_pixel_bytes();
    let (mut r, mut g, mut b, mut peso_total) = (0.0, 0.0, 0.0, 0.0);
    for y in 0..alto {
        for x in 0..ancho {
            let p = y * fila + x * canales;
            let (pr, pg, pb) = (bytes[p] as f64 / 255.0, bytes[p + 1] as f64 / 255.0, bytes[p + 2] as f64 / 255.0);
            let (max, min) = (pr.max(pg).max(pb), pr.min(pg).min(pb));
            // Saturación y que no sea ni casi negro ni casi blanco
            let peso = 0.08 + (max - min) * 2.0 * (1.0 - (max - 0.6).abs());
            r += pr * peso;
            g += pg * peso;
            b += pb * peso;
            peso_total += peso;
        }
    }
    (peso_total > 0.0).then(|| (r / peso_total, g / peso_total, b / peso_total))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn propiedades(estado: &str, titulo: &str) -> glib::Variant {
        let meta = glib::VariantDict::new(None);
        meta.insert_value("xesam:title", &titulo.to_variant());
        meta.insert_value("xesam:artist", &vec!["Bad Bunny".to_string(), "Jhay Cortez".to_string()].to_variant());
        meta.insert_value("mpris:length", &215_000_000i64.to_variant());
        meta.insert_value("mpris:artUrl", &"https://i.scdn.co/image/abc".to_variant());
        let dict = glib::VariantDict::new(None);
        dict.insert_value("PlaybackStatus", &estado.to_variant());
        dict.insert_value("Metadata", &meta.end());
        dict.insert_value("Position", &12_000_000i64.to_variant());
        dict.end()
    }

    #[test]
    fn lee_un_reproductor() {
        let e = analizar("org.mpris.MediaPlayer2.spotify", &propiedades("Playing", "Dákiti"), None).unwrap();
        assert_eq!(e.app, "Spotify");
        assert_eq!(e.titulo, "Dákiti");
        assert_eq!(e.artistas, "Bad Bunny, Jhay Cortez");
        assert!(e.sonando);
        assert_eq!(e.duracion, 215_000_000);
        assert_eq!(minutos(e.duracion), "3:35");
    }

    #[test]
    fn elige_el_que_suena() {
        let a = analizar("org.mpris.MediaPlayer2.firefox", &propiedades("Paused", "Vídeo"), Some("Firefox".into())).unwrap();
        let b = analizar("org.mpris.MediaPlayer2.spotify", &propiedades("Playing", "Canción"), None).unwrap();
        let elegido = elegir(&[a.clone(), b.clone()], Some(&a.bus)).unwrap();
        assert_eq!(elegido.bus, b.bus);
        let pausados = [a.clone(), Estado { sonando: false, ..b.clone() }];
        assert_eq!(elegir(&pausados, Some(&b.bus)).unwrap().bus, b.bus);
        assert!(elegir(&[], None).is_none());
    }
}
