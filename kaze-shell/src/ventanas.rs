//! Qué ventana es de qué app.
//!
//! El compositor nos dice de cada ventana un nombre de app ("org.kde.konsole",
//! "google-chrome", "Spotify"…) y las apps instaladas tienen cada una su ficha (su
//! archivo `.desktop`). Juntarlas sirve para tres cosas: que la barra de tareas
//! enseñe el icono de verdad, que abrir una app que ya está abierta traiga su
//! ventana en vez de abrir otra, y poder fijar apps a la barra.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::{gio, glib};

use kaze_ipc::{InfoVentana, Orden};

use crate::{apps, apps::App, ipc::Canal};

/// Cada cuánto se vuelven a leer las apps instaladas por si hay alguna nueva.
const CADUCAN: Duration = Duration::from_secs(60);

type AlLeer = Rc<dyn Fn()>;

thread_local! {
    /// Las ventanas abiertas, tal como las cuenta el compositor
    static ABIERTAS: RefCell<Vec<InfoVentana>> = const { RefCell::new(Vec::new()) };
    /// Las apps instaladas y cuándo se leyeron
    static INSTALADAS: RefCell<Option<(Instant, Vec<App>)>> = const { RefCell::new(None) };
    static LEYENDO: Cell<bool> = const { Cell::new(false) };
    /// A quién avisar cuando la lista cambia
    static AL_LEER: RefCell<Vec<AlLeer>> = const { RefCell::new(Vec::new()) };
    /// Apps que se acaban de pedir y aún no han sacado ventana: (app, nombre, cuándo)
    static ABRIENDO: RefCell<Vec<(String, String, Instant)>> = const { RefCell::new(Vec::new()) };
}

/// Pasado este rato sin ventana, ya no se cuenta (se abrió sin ventana, o falló).
const ESPERA_VENTANA: Duration = Duration::from_secs(90);

/// De las apps que se están abriendo, las que ya tienen ventana (se quitan de
/// la lista, junto con las que llevan demasiado esperando).
pub fn ya_abiertas<T: Clone>(
    abriendo: &mut Vec<(String, T, Instant)>,
    con_ventana: impl Fn(&str) -> bool,
    ahora: Instant,
) -> Vec<(T, Duration)> {
    let mut listas = Vec::new();
    abriendo.retain(|(app, dato, desde)| {
        let lleva = ahora.duration_since(*desde);
        if con_ventana(app) {
            listas.push((dato.clone(), lleva));
            return false;
        }
        lleva < ESPERA_VENTANA
    });
    listas
}

/// El compositor ha contado qué ventanas hay.
pub fn actualizar(lista: &[InfoVentana]) {
    ABIERTAS.with(|a| a.replace(lista.to_vec()));
    if ABRIENDO.with(|abriendo| abriendo.borrow().is_empty()) {
        return;
    }
    // Lo que ha tardado cada app en sacar su ventana queda en el registro: es
    // la medida de verdad de si Kaze abre rápido o no
    let apps = instaladas();
    let con_ventana =
        |id: &str| lista.iter().any(|ventana| app_de(&ventana.app_id, &apps).is_some_and(|duena| duena.id == id));
    let listas = ABRIENDO.with(|abriendo| ya_abiertas(&mut abriendo.borrow_mut(), con_ventana, Instant::now()));
    for (nombre, lleva) in listas {
        println!("Kaze Shell: abrir {nombre} ha llevado {} ms", lleva.as_millis());
    }
}

pub fn abiertas() -> Vec<InfoVentana> {
    ABIERTAS.with(|a| a.borrow().clone())
}

/// Las apps instaladas, tal como se leyeron la última vez. Leerlas del disco
/// cuesta (más con el disco recién arrancado), así que se hace aparte, sin
/// dejar parada la barra: nada más arrancar la lista está vacía, y quien la
/// necesite completa se apunta con `al_leer`.
pub fn instaladas() -> Vec<App> {
    let (apps, caducadas) = INSTALADAS.with(|instaladas| match instaladas.borrow().as_ref() {
        Some((cuando, apps)) => (apps.clone(), cuando.elapsed() >= CADUCAN),
        None => (Vec::new(), true),
    });
    if caducadas {
        leer_aparte();
    }
    apps
}

/// Avisa cada vez que la lista de apps instaladas cambia (y la primera vez que se lee).
pub fn al_leer(avisar: impl Fn() + 'static) {
    AL_LEER.with(|lista| lista.borrow_mut().push(Rc::new(avisar)));
}

/// Vuelve a leer las apps (se acaba de instalar o quitar alguna, o se va a
/// enseñar la lista). Mientras tanto sigue valiendo la que había.
pub fn releer_apps() {
    leer_aparte();
}

fn leer_aparte() {
    if LEYENDO.replace(true) {
        return;
    }
    // Lo que el otro hilo no puede preguntar por sí mismo
    let antes: Option<Vec<App>> = INSTALADAS.with(|instaladas| instaladas.borrow().as_ref().map(|(_, apps)| apps.clone()));
    let tema = crate::iconos_apps::tema_actual();
    let tamanos = [crate::menu::LADO_ICONO, kaze_ui::tema::apariencia_actual().barra.tamano.icono()];
    glib::spawn_future_local(async move {
        let leidas = gio::spawn_blocking(move || {
            let apps = apps::todas();
            let cambia = antes.as_ref().is_none_or(|antes| !mismas(antes, &apps));
            let iconos: Vec<String> = apps.iter().map(|app| app.icono.clone()).collect();
            crate::iconos_apps::preparar(&iconos, &tamanos, &tema, cambia && antes.is_some());
            (apps, cambia)
        })
        .await
        .ok();
        LEYENDO.set(false);
        let Some((leidas, cambia)) = leidas else { return };
        INSTALADAS.with(|instaladas| instaladas.replace(Some((Instant::now(), leidas))));
        if cambia {
            crate::vigia::paso("poner al día las apps instaladas");
            let avisar: Vec<AlLeer> = AL_LEER.with(|lista| lista.borrow().clone());
            for aviso in avisar {
                aviso();
            }
        }
    });
}

fn mismas(antes: &[App], ahora: &[App]) -> bool {
    antes.len() == ahora.len() && antes.iter().zip(ahora).all(|(a, b)| a.id == b.id && a.icono == b.icono && a.nombre == b.nombre)
}

/// Cuánto se parece el nombre de una ventana a una app: 0 = nada que ver; cuanto
/// más alto, más seguro.
pub fn parecido(app: &App, app_id: &str) -> u32 {
    let ventana = app_id.trim().to_lowercase();
    if ventana.is_empty() {
        return 0;
    }
    let id = app.id.to_lowercase();
    let clase = app.clase.to_lowercase();
    let programa = app.programa().to_lowercase();
    let ultimo = |texto: &str| texto.rsplit('.').next().unwrap_or(texto).to_string();
    // Los navegadores se llaman "google-chrome-stable", "brave-browser-beta"…
    let sin_canal = |texto: &str| {
        ["-stable", "-beta", "-dev", "-nightly", "-bin"]
            .iter()
            .fold(texto.to_string(), |t, sufijo| t.strip_suffix(sufijo).map(str::to_string).unwrap_or(t))
    };

    if ventana == id {
        100
    } else if !clase.is_empty() && ventana == clase {
        95
    } else if ventana == programa {
        90
    } else if ultimo(&ventana) == ultimo(&id) {
        80
    } else if !programa.is_empty() && sin_canal(&ventana) == sin_canal(&programa) {
        70
    } else if !clase.is_empty() && ultimo(&ventana) == ultimo(&clase) {
        60
    } else if !programa.is_empty() && ultimo(&ventana) == ultimo(&programa) {
        50
    } else {
        0
    }
}

/// La app a la que pertenece una ventana, si la conocemos.
pub fn app_de<'a>(app_id: &str, apps: &'a [App]) -> Option<&'a App> {
    apps.iter()
        .map(|app| (parecido(app, app_id), app))
        .filter(|(puntos, _)| *puntos > 0)
        // A igualdad, las apps de verdad antes que las herramientas
        .max_by_key(|(puntos, app)| (*puntos, !app.secundaria))
        .map(|(_, app)| app)
}

/// Las ventanas abiertas de una app.
pub fn de_app(app: &App) -> Vec<InfoVentana> {
    let apps = instaladas();
    abiertas()
        .into_iter()
        .filter(|ventana| {
            // Configuración es una ventana de la propia shell: se reconoce por su título
            if app.id == "kaze:configuracion" {
                return es_de_la_shell(&ventana.app_id) && ventana.titulo == "Configuración";
            }
            app_de(&ventana.app_id, &apps).is_some_and(|duena| duena.id == app.id)
        })
        .collect()
}

pub fn es_de_la_shell(app_id: &str) -> bool {
    app_id == "os.kaze.Shell" || app_id == "kaze-shell"
}

/// Abre una app. Si ya tiene una ventana abierta, la trae al frente (aunque
/// estuviera minimizada) en vez de abrir otra; con `otra`, abre una nueva siempre.
/// Devuelve false si la app es una parte de la shell y hay que abrirla desde ella.
pub fn abrir(app: &App, canal: &Canal, otra: bool) -> bool {
    if !otra && let Some(ventana) = de_app(app).into_iter().max_by_key(|v| (v.activa, !v.minimizada)) {
        canal.enviar(&Orden::ActivarVentana { id: ventana.id });
        return true;
    }
    if app.interna().is_some() {
        return false;
    }
    app.abrir();
    ABRIENDO.with(|abriendo| {
        let mut abriendo = abriendo.borrow_mut();
        abriendo.retain(|(id, _, _)| id != &app.id);
        abriendo.push((app.id.clone(), app.nombre.clone(), Instant::now()));
    });
    crate::precalentar::apuntar_uso(&app.id);
    true
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn app(id: &str, clase: &str, comando: &str) -> App {
        let mut app = apps::de_prueba(id);
        app.clase = clase.into();
        app.poner_comando(comando);
        app
    }

    #[test]
    fn lo_que_tarda_cada_app_en_sacar_ventana() {
        let inicio = Instant::now();
        let mut abriendo = vec![
            ("chrome".to_string(), "Chrome", inicio),
            ("steam".to_string(), "Steam", inicio),
            ("vieja".to_string(), "Vieja", inicio),
        ];
        let listas = ya_abiertas(&mut abriendo, |id| id == "chrome", inicio + Duration::from_millis(1800));
        assert_eq!(listas, [("Chrome", Duration::from_millis(1800))]);
        assert_eq!(abriendo.len(), 2);
        // La que no saca ventana deja de esperarse
        let listas = ya_abiertas(&mut abriendo, |id| id == "steam", inicio + Duration::from_secs(120));
        assert_eq!(listas, [("Steam", Duration::from_secs(120))]);
        assert!(abriendo.is_empty());
    }

    fn instaladas() -> Vec<App> {
        vec![
            app("org.kde.konsole", "", "konsole"),
            app("com.google.Chrome", "Google-chrome", "/usr/bin/flatpak run --branch=stable --command=/app/bin/chrome com.google.Chrome @@u %U @@"),
            app("google-chrome", "Google-chrome", "/usr/bin/google-chrome-stable %U"),
            app("com.spotify.Client", "spotify", "/usr/bin/flatpak run --command=spotify com.spotify.Client"),
            app("org.kde.dolphin", "", "dolphin %u"),
            app("org.mozilla.firefox", "firefox", "firefox %u"),
            app("code", "Code", "/usr/share/code/code %F"),
            app("org.kde.kwrite", "", "kwrite %U"),
        ]
    }

    fn duena(ventana: &str) -> Option<String> {
        app_de(ventana, &instaladas()).map(|a| a.id.clone())
    }

    #[test]
    fn cada_ventana_con_su_app() {
        assert_eq!(duena("org.kde.konsole").as_deref(), Some("org.kde.konsole"));
        // Chrome dice "google-chrome" en Wayland y "Google-chrome" en X11
        assert!(duena("google-chrome").is_some_and(|id| id.to_lowercase().contains("chrome")));
        assert!(duena("Google-chrome").is_some_and(|id| id.to_lowercase().contains("chrome")));
        assert_eq!(duena("com.google.Chrome").as_deref(), Some("com.google.Chrome"));
        // Spotify (X11): su clase es "Spotify" o "spotify"
        assert_eq!(duena("Spotify").as_deref(), Some("com.spotify.Client"));
        assert_eq!(duena("spotify").as_deref(), Some("com.spotify.Client"));
        // Apps X11 que solo dicen su nombre corto
        assert_eq!(duena("dolphin").as_deref(), Some("org.kde.dolphin"));
        assert_eq!(duena("firefox").as_deref(), Some("org.mozilla.firefox"));
        assert_eq!(duena("Code").as_deref(), Some("code"));
    }

    #[test]
    fn lo_que_no_se_conoce_no_se_inventa() {
        assert_eq!(duena(""), None);
        assert_eq!(duena("una-app-rara"), None);
        // "kwrite" no es "kate" ni nada parecido
        assert_eq!(duena("org.kde.kate"), None);
    }
}
