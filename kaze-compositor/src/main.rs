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
mod cursor;
mod decoracion;
mod foco;
mod fondo;
mod gpu;
mod handlers;
mod ipc;
mod pantalla;
mod render;
mod sesion;
mod ventana;
mod xwayland;

mod grabs;
mod input;
mod state;
pub mod winit;

use smithay::reexports::{calloop::EventLoop, wayland_server::Display};
pub use state::Kaze;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    init_logging();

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

    // Bloquear tras un rato sin usar el equipo (si se ha elegido)
    let _ = event_loop.handle().insert_source(
        smithay::reexports::calloop::timer::Timer::from_duration(bloqueo::REVISION),
        |_, _, state| {
            state.revisar_inactividad();
            smithay::reexports::calloop::timer::TimeoutAction::ToDuration(bloqueo::REVISION)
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

    Ok(())
}

/// En la sesión real, le contamos al resto del sistema (portales, apps de Flatpak,
/// servicios del usuario…) que el escritorio es Kaze y dónde está.
fn anunciar_sesion() {
    unsafe {
        std::env::set_var("XDG_CURRENT_DESKTOP", "Kaze");
        std::env::set_var("XDG_SESSION_DESKTOP", "kaze");
        std::env::set_var("XDG_SESSION_TYPE", "wayland");
        // Que las apps usen Wayland siempre que puedan (X11 queda para las que no saben)
        std::env::set_var("MOZ_ENABLE_WAYLAND", "1");
        std::env::set_var("QT_QPA_PLATFORM", "wayland;xcb");
        std::env::set_var("ELECTRON_OZONE_PLATFORM_HINT", "auto");
        std::env::set_var("SDL_VIDEODRIVER", "wayland,x11");
    }
    let variables = [
        "WAYLAND_DISPLAY",
        "DISPLAY",
        "XDG_CURRENT_DESKTOP",
        "XDG_SESSION_DESKTOP",
        "XDG_SESSION_TYPE",
        "MOZ_ENABLE_WAYLAND",
        "QT_QPA_PLATFORM",
        "ELECTRON_OZONE_PLATFORM_HINT",
    ];
    let _ = std::process::Command::new("dbus-update-activation-environment")
        .arg("--systemd")
        .args(variables)
        .status();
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

/// Arranca la shell y la vigila: si se cierra o se cae, se vuelve a arrancar (como
/// mucho 5 veces en un minuto, por si falla nada más empezar).
fn vigilar_shell(event_loop: &mut EventLoop<Kaze>) {
    use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
    use std::time::{Duration, Instant};
    let mut shell = lanzar_shell();
    let mut arranques: Vec<Instant> = vec![Instant::now()];
    let _ = event_loop
        .handle()
        .insert_source(Timer::from_duration(Duration::from_secs(2)), move |_, _, _| {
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
            TimeoutAction::ToDuration(Duration::from_secs(2))
        });
}
