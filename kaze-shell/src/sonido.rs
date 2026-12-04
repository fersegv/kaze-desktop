//! Sonido: el volumen de cada app por separado y la página Sonido de Configuración.
//!
//! Lo que suena en el equipo lo lleva PipeWire. Cada app que hace ruido tiene allí
//! uno o varios "flujos" (un navegador, uno por pestaña): aquí se juntan por app,
//! con su nombre y su icono, y cada una tiene su deslizador. El volumen que le
//! pongas a una app se queda guardado: lo recuerda el propio sistema de sonido.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::{glib, prelude::*};
use kaze_ui::iconos;

use crate::{
    apps::App,
    centro::servicios as s,
    iconos_apps, ventanas,
    widgets::pagina::{nota, subtitulo, titulo},
};

/// Cada cuánto se mira qué está sonando mientras se ve la lista.
const REFRESCO: Duration = Duration::from_millis(1500);
/// Tras mover tú un deslizador, este rato no se pisa con lo que diga el sistema.
const RESPETAR_TOQUE: Duration = Duration::from_millis(1500);

/// Una app que está sonando.
#[derive(Debug, Clone, PartialEq)]
pub struct Flujo {
    pub nombre: String,
    /// Nombre de icono o ruta (vacío: uno genérico)
    pub icono: String,
    /// Sus flujos en PipeWire
    pub ids: Vec<u32>,
    /// De 0.0 a 1.0
    pub nivel: f64,
    pub silencio: bool,
}

/// Saca de lo que cuenta `pw-dump` las apps que están sonando.
pub fn analizar_flujos(json: &str, apps: &[App]) -> Vec<Flujo> {
    let Ok(serde_json::Value::Array(objetos)) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let mut flujos: Vec<Flujo> = Vec::new();
    for objeto in &objetos {
        let Some(id) = objeto.get("id").and_then(|id| id.as_u64()) else { continue };
        let Some(info) = objeto.get("info") else { continue };
        let dato = |nombre: &str| {
            info.get("props").and_then(|props| props.get(nombre)).and_then(|valor| valor.as_str()).unwrap_or_default()
        };
        if dato("media.class") != "Stream/Output/Audio" {
            continue;
        }
        let (portal, programa, dicho) =
            (dato("pipewire.access.portal.app_id"), dato("application.process.binary"), dato("application.name"));
        // De quién es: lo más fiable es su identificador de Flatpak; luego, el
        // programa; y por último el nombre que dice ella (los Electron dicen "Chromium")
        let app = apps
            .iter()
            .find(|app| !portal.is_empty() && app.id == portal)
            .or_else(|| ventanas::app_de(programa, apps))
            .or_else(|| ventanas::app_de(dicho, apps))
            .or_else(|| apps.iter().find(|app| !dicho.is_empty() && app.nombre.eq_ignore_ascii_case(dicho)));
        let nombre = match app {
            Some(app) => app.nombre.clone(),
            None => [dicho, programa, dato("node.name")]
                .into_iter()
                .find(|texto| !texto.is_empty())
                .unwrap_or("Sonido")
                .to_string(),
        };
        let icono = app.map(|app| app.icono.clone()).unwrap_or_else(|| dato("application.icon-name").to_string());

        let propiedades = info.get("params").and_then(|params| params.get("Props")).and_then(|props| props.get(0));
        let numero = |nombre: &str| propiedades.and_then(|props| props.get(nombre));
        let canales = numero("channelVolumes")
            .and_then(|canales| canales.as_array())
            .map(|canales| canales.iter().filter_map(|canal| canal.as_f64()).fold(0.0, f64::max));
        let lineal = match canales {
            Some(volumen) if numero("channelVolumes").and_then(|c| c.as_array()).is_some_and(|c| !c.is_empty()) => volumen,
            _ => numero("volume").and_then(|volumen| volumen.as_f64()).unwrap_or(1.0),
        };
        // El oído no oye en línea recta: el sistema guarda el volumen "al cubo"
        let nivel = lineal.max(0.0).cbrt().min(1.0);
        let silencio = numero("mute").and_then(|mudo| mudo.as_bool()).unwrap_or(false);

        match flujos.iter_mut().find(|flujo| flujo.nombre == nombre) {
            Some(flujo) => {
                flujo.ids.push(id as u32);
                flujo.nivel = flujo.nivel.max(nivel);
                flujo.silencio &= silencio;
            }
            None => flujos.push(Flujo { nombre, icono, ids: vec![id as u32], nivel, silencio }),
        }
    }
    flujos.sort_by_key(|flujo| flujo.nombre.to_lowercase());
    flujos
}

async fn flujos() -> Vec<Flujo> {
    let Ok(json) = s::ejecutar_con_tiempo(&["pw-dump"], 4).await else { return Vec::new() };
    analizar_flujos(&json, &ventanas::instaladas())
}

/// El nombre de la salida de sonido de ahora (para grabar lo que suena).
pub async fn nombre_salida() -> Option<String> {
    let texto = s::ejecutar_con_tiempo(&["wpctl", "inspect", s::SALIDA], 4).await.ok()?;
    nombre_de_nodo(&texto)
}

/// Lee `node.name = "…"` de lo que cuenta `wpctl inspect`.
pub fn nombre_de_nodo(texto: &str) -> Option<String> {
    texto.lines().find_map(|linea| {
        let resto = linea.trim().trim_start_matches('*').trim().strip_prefix("node.name")?;
        let valor = resto.trim().strip_prefix('=')?.trim().trim_matches('"');
        (!valor.is_empty()).then(|| valor.to_string())
    })
}

/// Un deslizador de volumen con su botón de silencio, que manda los cambios sin
/// atascar (al arrastrar, solo el último valor).
#[derive(Clone)]
struct Mando {
    fila: gtk::Box,
    boton: gtk::Button,
    icono: gtk::Image,
    escala: gtk::Scale,
    /// Mientras se pone un valor desde el código, no es un cambio tuyo
    bloqueo: Rc<Cell<bool>>,
    tocado: Rc<Cell<Option<Instant>>>,
}

impl Mando {
    fn nuevo(icono: gtk::Image, nombre: Option<&str>) -> Self {
        let fila = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        fila.add_css_class("deslizador");
        fila.add_css_class("mando-sonido");
        let boton = gtk::Button::builder().child(&icono).tooltip_text("Silenciar").build();
        boton.add_css_class("kaze-boton-icono");
        boton.add_css_class("deslizador-icono");
        let escala = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        escala.set_hexpand(true);
        escala.set_draw_value(false);
        escala.set_increments(2.0, 10.0);
        let porcentaje = gtk::Label::new(Some("0"));
        porcentaje.add_css_class("deslizador-valor");
        porcentaje.set_width_chars(3);
        porcentaje.set_xalign(1.0);
        escala.connect_value_changed({
            let porcentaje = porcentaje.clone();
            move |escala| porcentaje.set_text(&escala.value().round().to_string())
        });
        fila.append(&boton);
        match nombre {
            Some(nombre) => {
                let etiqueta = gtk::Label::builder()
                    .label(nombre)
                    .xalign(0.0)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .build();
                etiqueta.add_css_class("mando-nombre");
                let centro = gtk::Box::new(gtk::Orientation::Vertical, 0);
                centro.set_hexpand(true);
                centro.append(&etiqueta);
                centro.append(&escala);
                fila.append(&centro);
            }
            None => fila.append(&escala),
        }
        fila.append(&porcentaje);
        Mando { fila, boton, icono, escala, bloqueo: Rc::default(), tocado: Rc::default() }
    }

    /// Pone lo que dice el sistema, salvo que lo estés moviendo tú.
    fn poner(&self, nivel: f64, silencio: bool) {
        self.fila.set_opacity(if silencio { 0.55 } else { 1.0 });
        self.boton.set_tooltip_text(Some(if silencio { "Activar sonido" } else { "Silenciar" }));
        if self.tocado.get().is_some_and(|cuando| cuando.elapsed() < RESPETAR_TOQUE) {
            return;
        }
        self.bloqueo.set(true);
        self.escala.set_value(nivel * 100.0);
        self.bloqueo.set(false);
    }

    /// Al mover el deslizador (tú): se manda el valor; mientras viaja uno, solo
    /// se guarda el último.
    fn al_mover<F, Fut>(&self, mandar: F)
    where
        F: Fn(f64) -> Fut + 'static,
        Fut: Future<Output = ()> + 'static,
    {
        let (bloqueo, tocado) = (self.bloqueo.clone(), self.tocado.clone());
        let pendiente: Rc<Cell<Option<f64>>> = Rc::default();
        let enviando = Rc::new(Cell::new(false));
        let mandar = Rc::new(mandar);
        self.escala.connect_value_changed(move |escala| {
            if bloqueo.get() {
                return;
            }
            tocado.set(Some(Instant::now()));
            pendiente.set(Some(escala.value() / 100.0));
            if enviando.replace(true) {
                return;
            }
            let (pendiente, enviando, mandar) = (pendiente.clone(), enviando.clone(), mandar.clone());
            glib::spawn_future_local(async move {
                while let Some(nivel) = pendiente.take() {
                    mandar(nivel).await;
                }
                enviando.set(false);
            });
        });
    }
}

struct FilaFlujo {
    nombre: String,
    ids: Rc<RefCell<Vec<u32>>>,
    silencio: Rc<Cell<bool>>,
    mando: Mando,
}

/// La lista de apps que suenan, cada una con su volumen. Se pone al día sola
/// mientras se ve.
pub fn mezclador() -> gtk::Box {
    let caja = gtk::Box::new(gtk::Orientation::Vertical, 2);
    caja.add_css_class("mezclador");
    let vacio = nota("Ahora mismo no suena ninguna app.");
    vacio.add_css_class("mezclador-vacio");
    caja.append(&vacio);
    let filas: Rc<RefCell<Vec<FilaFlujo>>> = Rc::default();

    let refrescar = {
        let (caja, filas, vacio) = (caja.downgrade(), filas.clone(), vacio.clone());
        move || {
            let (caja, filas, vacio) = (caja.clone(), filas.clone(), vacio.clone());
            glib::spawn_future_local(async move {
                let flujos = flujos().await;
                let Some(caja) = caja.upgrade() else { return };
                let iguales = {
                    let filas = filas.borrow();
                    filas.len() == flujos.len() && filas.iter().zip(&flujos).all(|(fila, flujo)| fila.nombre == flujo.nombre)
                };
                if !iguales {
                    for fila in filas.borrow_mut().drain(..) {
                        caja.remove(&fila.mando.fila);
                    }
                    for flujo in &flujos {
                        let fila = fila_flujo(flujo);
                        caja.append(&fila.mando.fila);
                        filas.borrow_mut().push(fila);
                    }
                }
                vacio.set_visible(flujos.is_empty());
                for (fila, flujo) in filas.borrow().iter().zip(&flujos) {
                    fila.ids.replace(flujo.ids.clone());
                    fila.silencio.set(flujo.silencio);
                    iconos_apps::poner(&fila.mando.icono, if flujo.icono.is_empty() { "audio-x-generic" } else { &flujo.icono }, 22);
                    fila.mando.poner(flujo.nivel, flujo.silencio);
                }
            });
        }
    };
    cada_mientras_se_ve(&caja, REFRESCO, refrescar);
    caja
}

fn fila_flujo(flujo: &Flujo) -> FilaFlujo {
    let icono = gtk::Image::builder().pixel_size(22).build();
    let mando = Mando::nuevo(icono, Some(&flujo.nombre));
    let ids = Rc::new(RefCell::new(flujo.ids.clone()));
    let silencio = Rc::new(Cell::new(flujo.silencio));
    mando.al_mover({
        let (ids, silencio) = (ids.clone(), silencio.clone());
        move |nivel| {
            let ids = ids.borrow().clone();
            // Al subirle el volumen, deja de estar en silencio (como en Windows)
            let quitar_silencio = silencio.get() && nivel > 0.0;
            if quitar_silencio {
                silencio.set(false);
            }
            async move {
                for id in ids {
                    let id = id.to_string();
                    let _ = s::poner_volumen(&id, nivel).await;
                    if quitar_silencio {
                        let _ = s::poner_silencio(&id, false).await;
                    }
                }
            }
        }
    });
    mando.boton.connect_clicked({
        let (ids, silencio, mando) = (ids.clone(), silencio.clone(), mando.clone());
        move |_| {
            let nuevo = !silencio.get();
            silencio.set(nuevo);
            mando.fila.set_opacity(if nuevo { 0.55 } else { 1.0 });
            let ids = ids.borrow().clone();
            glib::spawn_future_local(async move {
                for id in ids {
                    let _ = s::poner_silencio(&id.to_string(), nuevo).await;
                }
            });
        }
    });
    FilaFlujo { nombre: flujo.nombre.clone(), ids, silencio, mando }
}

/// Hace algo al aparecer un widget y luego cada cierto tiempo, solo mientras se ve.
fn cada_mientras_se_ve(widget: &impl IsA<gtk::Widget>, cada: Duration, funcion: impl Fn() + 'static) {
    let funcion = Rc::new(funcion);
    widget.connect_map({
        let funcion = funcion.clone();
        move |_| funcion()
    });
    let debil = widget.as_ref().downgrade();
    glib::timeout_add_local(cada, move || {
        let Some(widget) = debil.upgrade() else { return glib::ControlFlow::Break };
        if widget.is_mapped() {
            funcion();
        }
        glib::ControlFlow::Continue
    });
}

// ───────────────────────────── Configuración → Sonido ─────────────────────────────

/// Algo que hacer cuando cambia lo que hay (volver a leerlo).
type Accion = Rc<dyn Fn()>;

/// Una tarjeta con la lista de altavoces (o micrófonos) para elegir uno, y el
/// volumen del elegido.
struct Dispositivos {
    tarjeta: gtk::Box,
    lista: gtk::Box,
    mando: Mando,
    silencio: Rc<Cell<bool>>,
}

fn dispositivos(objetivo: &'static str, icono: &str, al_cambiar: Accion) -> Dispositivos {
    let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 8);
    tarjeta.add_css_class("ajustes-tarjeta");
    let lista = gtk::Box::new(gtk::Orientation::Vertical, 4);
    tarjeta.append(&lista);
    let mando = Mando::nuevo(iconos::imagen(icono, 18), None);
    let silencio = Rc::new(Cell::new(false));
    mando.al_mover({
        let silencio = silencio.clone();
        move |nivel| {
            let quitar_silencio = silencio.get() && nivel > 0.0;
            if quitar_silencio {
                silencio.set(false);
            }
            async move {
                let _ = s::poner_volumen(objetivo, nivel).await;
                if quitar_silencio {
                    let _ = s::poner_silencio(objetivo, false).await;
                }
            }
        }
    });
    mando.boton.connect_clicked({
        let silencio = silencio.clone();
        move |_| {
            let nuevo = !silencio.get();
            silencio.set(nuevo);
            let al_cambiar = al_cambiar.clone();
            glib::spawn_future_local(async move {
                let _ = s::poner_silencio(objetivo, nuevo).await;
                al_cambiar();
            });
        }
    });
    tarjeta.append(&mando.fila);
    Dispositivos { tarjeta, lista, mando, silencio }
}

impl Dispositivos {
    fn pintar(&self, lista: &[s::DispositivoAudio], volumen: s::Volumen, vacio: &str, al_cambiar: &Accion) {
        while let Some(hijo) = self.lista.first_child() {
            self.lista.remove(&hijo);
        }
        if lista.is_empty() {
            self.lista.append(&nota(vacio));
        }
        for dispositivo in lista {
            let fila = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let nombre = gtk::Label::builder()
                .label(dispositivo.nombre.as_str())
                .xalign(0.0)
                .hexpand(true)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            fila.append(&nombre);
            let marca = iconos::imagen("marca", 16);
            marca.set_opacity(if dispositivo.predeterminado { 1.0 } else { 0.0 });
            fila.append(&marca);
            let boton = gtk::Button::builder().child(&fila).build();
            boton.add_css_class("ajustes-opcion");
            boton.add_css_class("sonido-dispositivo");
            if dispositivo.predeterminado {
                boton.add_css_class("elegida");
            }
            let (id, al_cambiar) = (dispositivo.id, al_cambiar.clone());
            boton.connect_clicked(move |_| {
                let al_cambiar = al_cambiar.clone();
                glib::spawn_future_local(async move {
                    let _ = s::elegir_audio(id).await;
                    al_cambiar();
                });
            });
            self.lista.append(&boton);
        }
        self.silencio.set(volumen.silencio);
        self.mando.fila.set_sensitive(volumen.disponible);
        self.mando.poner(volumen.nivel, volumen.silencio);
    }
}

/// La página "Sonido" de Configuración.
pub fn pagina() -> gtk::Box {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("ajustes-pagina");
    pagina.append(&titulo("Sonido"));

    // Lo que se hace cuando cambias algo: volver a leerlo todo
    let releer: Rc<RefCell<Option<Accion>>> = Rc::default();
    let al_cambiar: Accion = Rc::new({
        let releer = releer.clone();
        move || {
            let funcion = releer.borrow().clone();
            if let Some(funcion) = funcion {
                funcion();
            }
        }
    });

    pagina.append(&subtitulo("Salida"));
    let salidas = Rc::new(dispositivos(s::SALIDA, "volumen_2", al_cambiar.clone()));
    let probar = gtk::Button::with_label("Probar los altavoces");
    probar.add_css_class("ajustes-opcion");
    probar.set_halign(gtk::Align::Start);
    probar.set_tooltip_text(Some("Suena una voz por el altavoz izquierdo y luego por el derecho"));
    probar.connect_clicked(|boton| {
        boton.set_sensitive(false);
        let boton = boton.clone();
        glib::spawn_future_local(async move {
            if s::ejecutar_con_tiempo(&["speaker-test", "-t", "wav", "-c", "2", "-l", "1"], 10).await.is_err() {
                let _ = s::ejecutar_con_tiempo(&["pw-play", "/usr/share/sounds/freedesktop/stereo/bell.oga"], 5).await;
            }
            boton.set_sensitive(true);
        });
    });
    salidas.tarjeta.append(&probar);
    pagina.append(&salidas.tarjeta);

    pagina.append(&subtitulo("Entrada"));
    let entradas = Rc::new(dispositivos(s::ENTRADA, "microfono", al_cambiar.clone()));
    pagina.append(&entradas.tarjeta);

    pagina.append(&subtitulo("Aplicaciones"));
    let explicacion = nota("El volumen de cada app que está sonando. Kaze recuerda el que le pongas a cada una.");
    explicacion.set_margin_bottom(8);
    pagina.append(&explicacion);
    let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 0);
    tarjeta.add_css_class("ajustes-tarjeta");
    tarjeta.append(&mezclador());
    pagina.append(&tarjeta);

    let leer: Accion = Rc::new({
        let (salidas, entradas, al_cambiar) = (salidas.clone(), entradas.clone(), al_cambiar.clone());
        move || {
            let (salidas, entradas, al_cambiar) = (salidas.clone(), entradas.clone(), al_cambiar.clone());
            glib::spawn_future_local(async move {
                let (lista_salidas, lista_entradas) = s::dispositivos_audio().await;
                let (altavoz, microfono) = (s::leer_volumen(s::SALIDA).await, s::leer_volumen(s::ENTRADA).await);
                salidas.pintar(&lista_salidas, altavoz, "No hay ninguna salida de sonido.", &al_cambiar);
                entradas.pintar(&lista_entradas, microfono, "No hay ningún micrófono.", &al_cambiar);
            });
        }
    });
    releer.replace(Some(leer.clone()));
    cada_mientras_se_ve(&pagina, Duration::from_secs(3), move || leer());
    // Al cerrar Configuración no queda nada dando vueltas
    pagina.connect_destroy(move |_| {
        releer.replace(None);
    });
    pagina
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const VOLCADO: &str = r#"[
      { "id": 34, "type": "PipeWire:Interface:Node", "info": { "props": { "media.class": "Audio/Sink", "node.name": "altavoz" },
        "params": { "Props": [ { "volume": 1.0, "mute": false, "channelVolumes": [ 1.0, 1.0 ] } ] } } },
      { "id": 37, "type": "PipeWire:Interface:Node", "info": { "props": { "media.class": "Stream/Output/Audio",
        "application.name": "Chromium", "application.process.binary": "Discord", "node.name": "Chromium" },
        "params": { "Props": [ { "volume": 1.0, "mute": false, "channelVolumes": [ 0.125, 0.125 ] }, {} ] } } },
      { "id": 38, "type": "PipeWire:Interface:Node", "info": { "props": { "media.class": "Stream/Output/Audio",
        "application.name": "spotify", "application.process.binary": "spotify", "pipewire.access.portal.app_id": "com.spotify.Client" },
        "params": { "Props": [ { "volume": 1.0, "mute": true, "channelVolumes": [] } ] } } },
      { "id": 41, "type": "PipeWire:Interface:Node", "info": { "props": { "media.class": "Stream/Output/Audio",
        "application.name": "spotify", "pipewire.access.portal.app_id": "com.spotify.Client" },
        "params": { "Props": [ { "volume": 0.001, "mute": false, "channelVolumes": [ 0.001, 0.001 ] } ] } } },
      { "id": 50, "type": "PipeWire:Interface:Node", "info": { "props": { "media.class": "Stream/Input/Audio", "application.name": "Discord" } } },
      { "id": 60, "type": "PipeWire:Interface:Client", "info": { "props": { "application.name": "x" } } }
    ]"#;

    #[test]
    fn las_apps_que_suenan() {
        let mut spotify = crate::apps::de_prueba("com.spotify.Client");
        spotify.nombre = "Spotify".into();
        spotify.icono = "com.spotify.Client".into();
        let flujos = analizar_flujos(VOLCADO, &[spotify]);
        assert_eq!(flujos.len(), 2);
        // Sin app instalada que lo reclame: el nombre que dice ella
        assert_eq!(flujos[0].nombre, "Chromium");
        assert_eq!(flujos[0].ids, vec![37]);
        assert!((flujos[0].nivel - 0.5).abs() < 0.001);
        assert!(!flujos[0].silencio);
        // Los dos flujos de Spotify, juntos: suena si alguno suena
        assert_eq!(flujos[1].nombre, "Spotify");
        assert_eq!(flujos[1].icono, "com.spotify.Client");
        assert_eq!(flujos[1].ids, vec![38, 41]);
        assert!((flujos[1].nivel - 1.0).abs() < 0.001);
        assert!(!flujos[1].silencio);
    }

    #[test]
    fn un_volcado_roto_no_rompe_nada() {
        assert!(analizar_flujos("", &[]).is_empty());
        assert!(analizar_flujos("{\"a\":1}", &[]).is_empty());
        assert!(analizar_flujos("[1, 2, {\"id\": 3}]", &[]).is_empty());
    }

    #[test]
    fn el_nombre_de_la_salida() {
        let texto = "id 34, type PipeWire:Interface:Node\n    media.class = \"Audio/Sink\"\n  * node.description = \"Altavoces\"\n  * node.name = \"alsa_output.pci-0000_05_00.6.analog-stereo\"\n";
        assert_eq!(nombre_de_nodo(texto).as_deref(), Some("alsa_output.pci-0000_05_00.6.analog-stereo"));
        assert_eq!(nombre_de_nodo("nada"), None);
    }
}
