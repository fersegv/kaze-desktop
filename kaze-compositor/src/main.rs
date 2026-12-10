//! Kaze Compositor — el corazón visual de Kaze OS.
//!
//! Un compositor Wayland es el programa que dibuja todas las ventanas en pantalla,
//! recibe el ratón y el teclado y decide a qué ventana va cada cosa.
//! De momento corre "anidado": dentro de una ventana de tu escritorio actual,
//! para poder probarlo sin reiniciar nada.

#![allow(irrefutable_let_patterns)]

mod animacion;
mod arrastre;
mod atajos;
mod bloqueo;
mod captura;
mod cierre;
mod compartir;
mod cursor;
mod decoracion;
mod dialogos;
mod disposicion;
mod efectos;
mod energia;
mod espia;
mod foco;
mod fondo;
mod gpu;
mod handlers;
mod ipc;
mod juegos;
mod memoria;
mod pantalla;
mod render;
mod selector;
mod sesion;
mod ventana;
mod xwayland;

mod grabs;
mod input;
mod state;
mod suelo;
pub mod winit;

use smithay::reexports::{calloop::EventLoop, wayland_server::Display};
pub use state::Kaze;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    init_logging();
    cursor::preparar_entorno();

    let mut event_loop: EventLoop<Kaze> = EventLoop::try_new()?;

    let display: Display<Kaze> = Display::new()?;

    let mut state = Kaze::new(&mut event_loop, display);

    // ¿Sesión real (sobre la tarjeta gráfica) o dentro de una ventana de tu escritorio?
    let sesion_real = sesion::pedida();
    if sesion_real {
        if let Err(error) = sesion::iniciar(&mut event_loop, &mut state) {
            eprintln!("Kaze: no se pudo arrancar la sesión: {error}");
            std::process::exit(1);
        }
    } else {
        crate::winit::init_winit(&mut event_loop, &mut state)?;
    }
    // El fondo se lee en otro hilo y entra con un fundido
    state.iniciar_fondos(&mut event_loop);
    state.actualizar_modos();

    // Las apps que lancemos desde aquí se conectarán a Kaze y no a tu escritorio actual
    unsafe { std::env::set_var("WAYLAND_DISPLAY", &state.socket_name) };
    // Las apps antiguas de X11 (Steam, juegos, Wine…) por XWayland. Pone DISPLAY.
    state.iniciar_xwayland();
    if sesion_real {
        anunciar_sesion();
    }

    // Canal para hablar con la shell; le pasamos su ruta en KAZE_IPC
    if let Some(ruta) = ipc::iniciar(&mut event_loop, &state.socket_name.to_string_lossy()) {
        unsafe { std::env::set_var(kaze_ipc::VARIABLE_SOCKET, ruta) };
    }

    // Arranca la barra de tareas (kaze-shell) y, en desarrollo, una app de prueba.
    // Si la shell se cae, se vuelve a arrancar (como explorer.exe en Windows)
    vigilar_shell(&mut event_loop);
    if !sesion_real {
        spawn_client();
    }

    // Bloquear, apagar la pantalla y suspender tras un rato sin usar el equipo (si se ha elegido)
    let _ = event_loop.handle().insert_source(
        smithay::reexports::calloop::timer::Timer::from_duration(energia::REVISION),
        |_, _, state| {
            state.revisar_inactividad();
            state.revisar_corriente();
            smithay::reexports::calloop::timer::TimeoutAction::ToDuration(energia::REVISION)
        },
    );

    println!("🌬  Kaze está en marcha en {:?}", state.socket_name);
    state.pedir_fotograma();

    // El bucle principal: Kaze se queda aquí atendiendo apps, teclado y ratón
    event_loop.run(None, &mut state, move |state| {
        // Después de atender cualquier cosa: ordenar y mandar las respuestas a las apps
        // (si no, una app nueva puede quedarse esperando hasta el siguiente fotograma)
        state.space.refresh();
        state.popups.cleanup();
        state.ajustar_x11();
        let _ = state.display_handle.flush_clients();
    })?;

    if sesion_real {
        terminar_sesion();
    }
    Ok(())
}

/// En la sesión real, le contamos al resto del sistema (portales, apps de Flatpak,
/// servicios del usuario…) que el escritorio es Kaze y dónde está, y arrancamos lo
/// que necesita una sesión: el llavero de contraseñas y los servicios del usuario.
fn anunciar_sesion() {
    unsafe {
        // "Kaze:GNOME": las apps buscan primero lo de Kaze (portales, apps por defecto)
        // y, para lo que no conocen, se portan como en GNOME. Sobre todo Chrome, Discord
        // y demás apps de navegador: solo guardan las contraseñas en el llavero si
        // reconocen el escritorio (si no, las guardan sin cifrar).
        std::env::set_var("XDG_CURRENT_DESKTOP", "Kaze:GNOME");
        std::env::set_var("XDG_SESSION_DESKTOP", "kaze");
        std::env::set_var("XDG_SESSION_TYPE", "wayland");
        // Que las apps usen Wayland siempre que puedan (X11 queda para las que no saben)
        std::env::set_var("MOZ_ENABLE_WAYLAND", "1");
        std::env::set_var("QT_QPA_PLATFORM", "wayland;xcb");
        std::env::set_var("ELECTRON_OZONE_PLATFORM_HINT", "auto");
        // A los juegos (SDL) no se les fuerza Wayland: el panel de Steam dentro del
        // juego (Mayús+Tab) y su grabación solo funcionan si el juego usa X11
        // Las apps de KDE (Okular, Gwenview…) con su aspecto de siempre, y no el de GNOME
        if std::env::var_os("QT_QPA_PLATFORMTHEME").is_none() && hay_tema_kde() {
            std::env::set_var("QT_QPA_PLATFORMTHEME", "kde");
        }
    }
    let mut variables: Vec<String> = [
        "WAYLAND_DISPLAY",
        "DISPLAY",
        "XDG_CURRENT_DESKTOP",
        "XDG_SESSION_DESKTOP",
        "XDG_SESSION_TYPE",
        "MOZ_ENABLE_WAYLAND",
        "QT_QPA_PLATFORM",
        "QT_QPA_PLATFORMTHEME",
        "ELECTRON_OZONE_PLATFORM_HINT",
        "XCURSOR_THEME",
        "XCURSOR_SIZE",
        kaze_ipc::VARIABLE_SOCKET,
    ]
    .into_iter()
    .map(String::from)
    .collect();
    // Con qué pintan las apps (si esta vez toca con la gráfica, que no se quede
    // puesto lo de una sesión anterior)
    let de_pintar: Vec<&str> = suelo::VARIABLES.iter().map(|(variable, _)| *variable).collect();
    let sobran: Vec<&str> = de_pintar.iter().copied().filter(|v| std::env::var_os(v).is_none()).collect();
    if !sobran.is_empty() {
        let _ = std::process::Command::new("systemctl").args(["--user", "unset-environment"]).args(&sobran).status();
    }
    variables.extend(de_pintar.into_iter().map(String::from));
    variables.extend(arrancar_llavero());
    let variables: Vec<String> = variables.into_iter().filter(|v| std::env::var_os(v).is_some()).collect();

    // Los servicios del usuario (portales, llavero…) y los programas que arranca D-Bus
    // tienen que saber dónde está Kaze
    let _ = std::process::Command::new("dbus-update-activation-environment")
        .arg("--systemd")
        .args(&variables)
        .status();
    let _ = std::process::Command::new("systemctl")
        .args(["--user", "import-environment"])
        .args(&variables)
        .status();
    // "La sesión gráfica ha empezado": arranca lo que espera a una (graphical-session.target)
    let _ = std::process::Command::new("systemctl")
        .args(["--user", "start", "--no-block", "kaze-session.target"])
        .status();
    // Si los portales seguían en marcha de otra sesión (la anterior de Kaze, Plasma…), se
    // reinician para que usen esta. Sin esperarlos: el escritorio no depende de ellos
    let _ = std::process::Command::new("systemctl")
        .args(["--user", "try-restart", "--no-block"])
        .args(PORTALES)
        .status();
}

/// Los servicios por los que las apps piden abrir archivos, compartir pantalla y demás.
const PORTALES: [&str; 3] =
    ["xdg-desktop-portal.service", "xdg-desktop-portal-gtk.service", "xdg-desktop-portal-wlr.service"];

/// Al salir de la sesión: se paran sus servicios y se olvida dónde estaba Kaze.
fn terminar_sesion() {
    // Los portales no se quedan colgando de una sesión que ya no existe
    let _ = std::process::Command::new("systemctl").args(["--user", "stop", "--no-block"]).args(PORTALES).status();
    let _ = std::process::Command::new("systemctl")
        .args(["--user", "stop", "kaze-session.target"])
        .status();
    let _ = std::process::Command::new("systemctl")
        .args(["--user", "unset-environment", "WAYLAND_DISPLAY", "DISPLAY", kaze_ipc::VARIABLE_SOCKET])
        .status();
}

/// ¿Está el tema de Qt de KDE (el que da su aspecto a Okular, Gwenview…)?
fn hay_tema_kde() -> bool {
    ["/usr/lib64/qt6/plugins/platformthemes", "/usr/lib/qt6/plugins/platformthemes"]
        .iter()
        .any(|carpeta| std::path::Path::new(carpeta).join("KDEPlasmaPlatformTheme6.so").exists())
}

/// Arranca el llavero de contraseñas (gnome-keyring) si no lo ha arrancado ya el
/// inicio de sesión. Normalmente ya viene abierto con tu contraseña (el inicio de
/// sesión se la pasa); si no, se abre al desbloquear la pantalla. Devuelve las
/// variables que pone (para que las apps lo encuentren).
fn arrancar_llavero() -> Vec<String> {
    let Ok(salida) = std::process::Command::new("gnome-keyring-daemon")
        .args(["--start", "--components=secrets"])
        .output()
    else {
        return Vec::new();
    };
    let texto = String::from_utf8_lossy(&salida.stdout);
    let mut puestas = Vec::new();
    for linea in texto.lines() {
        if let Some((clave, valor)) = linea.split_once('=')
            && !clave.is_empty()
            && clave.chars().all(|c| c.is_ascii_uppercase() || c == '_')
        {
            unsafe { std::env::set_var(clave, valor) };
            puestas.push(clave.to_string());
        }
    }
    println!("🔑 Llavero de contraseñas en marcha");
    abrir_llavero_primera_vez();
    puestas
}

/// La primera vez, al terminar la Bienvenida, entras sin escribir la contraseña:
/// `kaze-bienvenida-fin` la deja (solo en memoria, solo para ti) en
/// /run/kaze-primera-vez/llave para abrir —o crear— tu llavero con ella. Se borra
/// nada más leerla.
fn abrir_llavero_primera_vez() {
    use std::{io::Write, os::unix::fs::MetadataExt, process::Stdio};
    let ruta = std::path::Path::new("/run/kaze-primera-vez/llave");
    let Ok(datos) = std::fs::symlink_metadata(ruta) else { return };
    let mia = datos.is_file() && std::fs::metadata("/proc/self").is_ok_and(|yo| yo.uid() == datos.uid()) && datos.mode() & 0o077 == 0;
    let llave = if mia { std::fs::read(ruta).ok() } else { None };
    let _ = std::fs::remove_file(ruta);
    let Some(llave) = llave.filter(|l| !l.is_empty()) else { return };
    let Ok(mut proceso) = std::process::Command::new("gnome-keyring-daemon")
        .arg("--unlock")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    if let Some(mut entrada) = proceso.stdin.take() {
        let _ = entrada.write_all(&llave);
    }
    let _ = proceso.wait();
    println!("🔑 Llavero abierto (primera vez)");
}

fn init_logging() {
    if let Ok(env_filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(env_filter).init();
    } else {
        tracing_subscriber::fmt().init();
    }
}

fn spawn_client() {
    let mut args = std::env::args().skip(1);
    let flag = args.next();
    let arg = args.next();

    match (flag.as_deref(), arg) {
        (Some("-c") | Some("--command"), Some(command)) => {
            std::process::Command::new(command).spawn().ok();
        }
        _ => {
            // Por defecto abrimos "foot", una terminal ligera para Wayland
            std::process::Command::new("foot").spawn().ok();
        }
    }
}

/// Arranca kaze-shell (la barra de tareas). Tiene que estar en la misma carpeta
/// que el compositor, que es donde lo deja `cargo build`.
/// Con KAZE_SIN_SHELL=1 se arranca Kaze sin barra.
fn lanzar_shell() -> Option<std::process::Child> {
    if std::env::var_os("KAZE_SIN_SHELL").is_some() {
        return None;
    }
    let carpeta = std::env::current_exe().ok().and_then(|ruta| ruta.parent().map(|c| c.to_path_buf()))?;
    let shell = carpeta.join("kaze-shell");
    if !shell.exists() {
        eprintln!("Kaze: no encuentro kaze-shell (compílalo con ./kaze.sh o cargo build)");
        return None;
    }
    std::process::Command::new(&shell)
        .spawn()
        .map_err(|error| eprintln!("Kaze: no se pudo arrancar kaze-shell: {error}"))
        .ok()
}

/// Arranca la shell y la vigila: si se cierra o se cae, se vuelve a arrancar al
/// momento (como mucho 5 veces en un minuto, por si falla nada más empezar).
fn vigilar_shell(event_loop: &mut EventLoop<Kaze>) {
    use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
    use std::time::{Duration, Instant};
    const VIGILANCIA: Duration = Duration::from_millis(250);
    let mut shell = lanzar_shell();
    let mut arranques: Vec<Instant> = vec![Instant::now()];
    let _ = event_loop
        .handle()
        .insert_source(Timer::from_duration(VIGILANCIA), move |_, _, _| {
            let caida = shell.as_mut().is_some_and(|hijo| !matches!(hijo.try_wait(), Ok(None)));
            if caida {
                arranques.retain(|cuando| cuando.elapsed() < Duration::from_secs(60));
                if arranques.len() < 5 {
                    eprintln!("Kaze: kaze-shell se ha cerrado; la vuelvo a arrancar");
                    shell = lanzar_shell();
                    arranques.push(Instant::now());
                } else {
                    eprintln!("Kaze: kaze-shell se cae una y otra vez; no la arranco más");
                    shell = None;
                }
            }
            TimeoutAction::ToDuration(VIGILANCIA)
        });
}
