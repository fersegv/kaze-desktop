//! Modo desarrollo: Kaze dentro de una ventana de tu escritorio actual (KDE).

use std::time::Duration;

use smithay::{
    backend::{
        renderer::damage::OutputDamageTracker,
        winit::{self, WinitEvent},
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::{
        EventLoop,
        timer::{TimeoutAction, Timer},
    },
    utils::{Rectangle, Transform},
};

use crate::{Kaze, render::KAZE_FONDO};

/// Cuando no hay nada nuevo que enseñar, avisamos a las apps a este ritmo (60 por segundo)
/// en vez de al instante, para no gastar CPU dando vueltas.
const RITMO: Duration = Duration::from_micros(16_667);

pub fn init_winit(
    event_loop: &mut EventLoop<Kaze>,
    state: &mut Kaze,
) -> Result<(), Box<dyn std::error::Error>> {
    // La ventana de desarrollo donde vive Kaze: título y tamaño inicial
    let atributos = smithay::reexports::winit::window::WindowAttributes::default()
        .with_title("Kaze")
        .with_surface_size(smithay::reexports::winit::dpi::LogicalSize::new(1280.0, 800.0))
        .with_visible(true);
    let (backend, winit) = winit::init_from_attributes(atributos)?;

    let mode = Mode {
        size: backend.window_size(),
        refresh: 60_000,
    };

    let output = Output::new(
        "kaze-ventana".to_string(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "Kaze".into(),
            model: "Ventana de desarrollo".into(),
            serial_number: "Unknown".into(),
        },
    );
    let _global = output.create_global::<Kaze>(&state.display_handle);
    let escala = smithay::output::Scale::Fractional(crate::pantalla::escala_guardada());
    output.change_current_state(Some(mode), Some(Transform::Flipped180), Some(escala), Some((0, 0).into()));
    output.set_preferred(mode);

    state.space.map_output(&output, (0, 0));

    state.lienzo = Some(Lienzo {
        pintor: OutputDamageTracker::from_output(&output),
        salida: output,
    });

    // El backend (ventana + GPU) vive en el estado de Kaze, para que otras partes
    // (como la animación de cierre) puedan usar la GPU.
    state.backend = Some(backend);
    state.modo_ventana = true;
    // Las apps pueden darnos sus imágenes directamente en la GPU
    state.iniciar_dmabuf();

    event_loop.handle().insert_source(winit, move |event, _, state| {
        match event {
            WinitEvent::Resized { size, .. } => state.pantalla_cambia(size),
            WinitEvent::Input(event) => state.process_input_event(event),
            WinitEvent::Redraw => {
                state.pedir_fotograma();
            }
            WinitEvent::CloseRequested => state.loop_signal.stop(),
            _ => (),
        };
    })?;

    Ok(())
}

/// La pantalla de la ventana de desarrollo y lo necesario para pintarla.
pub struct Lienzo {
    salida: Output,
    pintor: OutputDamageTracker,
}

/// Hay algo que pintar: lo programamos en nuestro propio bucle.
///
/// (No esperamos al aviso de "redibujar" de la ventana: dentro de KDE ese aviso
/// solo llega cuando la ventana recibe algo, como el ratón, y Kaze se quedaba
/// enseñando imágenes viejas.)
pub fn despertar(state: &mut Kaze) {
    if state.lienzo.is_some() {
        programar(state, Duration::ZERO, false);
    }
}

/// Pinta dentro de un rato (y, si hace falta, avisa antes a las apps).
fn programar(state: &mut Kaze, espera: Duration, avisar_apps: bool) {
    if std::mem::replace(&mut state.espera_ventana, true) {
        return;
    }
    let _ = state.handle.insert_source(Timer::from_duration(espera), move |_, _, state| {
        state.espera_ventana = false;
        if avisar_apps && let Some(salida) = state.lienzo.as_ref().map(|l| l.salida.clone()) {
            state.enviar_fotogramas(&salida);
        }
        if state.hay_que_dibujar() {
            pintar(state);
        }
        let _ = state.display_handle.flush_clients();
        TimeoutAction::Drop
    });
}

/// Pinta un fotograma (si hay algo nuevo) y avisa a las apps.
fn pintar(state: &mut Kaze) {
    let Some(mut lienzo) = state.lienzo.take() else { return };
    let output = lienzo.salida.clone();
    // ¿Ha cambiado el tamaño sin avisar? (en Wayland, al pedir una resolución,
    // la ventana cambia al momento y no siempre llega el aviso)
    if let Some(real) = state.backend.as_ref().map(|b| b.window_size())
        && output.current_mode().map(|m| m.size) != Some(real)
    {
        state.lienzo = Some(lienzo);
        state.pantalla_cambia(real);
        let Some(otra_vez) = state.lienzo.take() else { return };
        lienzo = otra_vez;
    }
    state.preparar_fotograma();

    // Sacamos el backend del estado mientras dibujamos (y lo devolvemos al final)
    let Some(mut backend) = state.backend.take() else {
        state.lienzo = Some(lienzo);
        return;
    };
    // En una ventana pintamos siempre la pantalla entera mientras hay movimiento
    // (como antes de la Fase 1: dentro de KDE en una máquina virtual, repintar solo
    // trozos dejaba rayas). Lo que ahorra CPU es que, cuando todo está quieto, no
    // se pinta nada. Con KAZE_EDAD_BUFFER=1 se repintan solo los trozos que cambian.
    let usar_edad = std::env::var_os("KAZE_EDAD_BUFFER").is_some();
    let edad = if std::mem::replace(&mut state.primer_fotograma, false) || !usar_edad {
        0
    } else {
        backend.buffer_age().unwrap_or(0)
    };
    let danado = 'fotograma: {
        let (renderer, mut framebuffer) = match backend.bind() {
            Ok(enlace) => enlace,
            Err(error) => {
                // Un fotograma que no se puede dibujar no debe tumbar Kaze
                eprintln!("Kaze: no se pudo preparar el fotograma: {error:?}");
                break 'fotograma None;
            }
        };
        let elementos = state.elementos_salida(renderer, &output);
        match lienzo.pintor.render_output(renderer, &mut framebuffer, edad, &elementos, KAZE_FONDO) {
            Ok(resultado) => resultado.damage.cloned(),
            Err(error) => {
                eprintln!("Kaze: no se pudo dibujar el fotograma: {error:?}");
                None
            }
        }
    };
    // Se manda la ventana entera: así tu escritorio nunca enseña trozos viejos
    let enviado = match danado {
        Some(_) => {
            let entera = Rectangle::from_size(backend.window_size());
            backend.submit(Some(&[entera])).is_ok()
        }
        None => false,
    };
    state.backend = Some(backend);
    state.lienzo = Some(lienzo);

    if enviado {
        // Las apps ya pueden preparar su siguiente fotograma
        state.enviar_fotogramas(&output);
    }
    // Si sigue habiendo movimiento, el siguiente fotograma dentro de un momento.
    // Si no se ha enseñado nada nuevo, las apps reciben el aviso entonces (no al
    // instante, para no dar vueltas sin parar).
    if state.hay_que_dibujar() || !enviado {
        programar(state, RITMO, !enviado);
    }
    state.despues_de_pintar();
}
