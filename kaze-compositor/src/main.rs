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
mod cierre;
mod fondo;
mod handlers;
mod ipc;
mod pantalla;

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

    // Abre una ventana en tu escritorio actual donde vivirá Kaze
    crate::winit::init_winit(&mut event_loop, &mut state)?;
    // El fondo se lee en otro hilo y entra con un fundido
    state.iniciar_fondos(&mut event_loop);
    state.actualizar_modos();

    // Las apps que lancemos desde aquí se conectarán a Kaze y no a tu escritorio actual
    unsafe { std::env::set_var("WAYLAND_DISPLAY", &state.socket_name) };

    // Canal para hablar con la shell; le pasamos su ruta en KAZE_IPC
    if let Some(ruta) = ipc::iniciar(&mut event_loop, &state.socket_name.to_string_lossy()) {
        unsafe { std::env::set_var(kaze_ipc::VARIABLE_SOCKET, ruta) };
    }

    // Arranca la barra de tareas (kaze-shell) y una app de prueba
    lanzar_shell();
    spawn_client();

    println!("🌬  Kaze está en marcha en {:?}", state.socket_name);

    // El bucle principal: Kaze se queda aquí atendiendo apps, teclado y ratón
    event_loop.run(None, &mut state, move |_| {})?;

    Ok(())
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
fn lanzar_shell() {
    if std::env::var_os("KAZE_SIN_SHELL").is_some() {
        return;
    }
    let Some(carpeta) = std::env::current_exe().ok().and_then(|ruta| ruta.parent().map(|c| c.to_path_buf())) else {
        return;
    };
    let shell = carpeta.join("kaze-shell");
    if shell.exists() {
        if let Err(error) = std::process::Command::new(&shell).spawn() {
            eprintln!("Kaze: no se pudo arrancar kaze-shell: {error}");
        }
    } else {
        eprintln!("Kaze: no encuentro kaze-shell (compílalo con ./kaze.sh o cargo build)");
    }
}
