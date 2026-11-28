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
    utils::Transform,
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

    let mut damage_tracker = OutputDamageTracker::from_output(&output);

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
            WinitEvent::Redraw => pintar(state, &output, &mut damage_tracker),
            WinitEvent::CloseRequested => state.loop_signal.stop(),
            _ => (),
        };
    })?;

    Ok(())
}

/// Pinta un fotograma (si hay algo nuevo) y avisa a las apps.
fn pintar(state: &mut Kaze, output: &Output, damage_tracker: &mut OutputDamageTracker) {
    // ¿Ha cambiado el tamaño sin avisar? (en Wayland, al pedir una resolución,
    // la ventana cambia al momento y no siempre llega el aviso)
    if let Some(real) = state.backend.as_ref().map(|b| b.window_size())
        && output.current_mode().map(|m| m.size) != Some(real)
    {
        state.pantalla_cambia(real);
    }
    if !state.hay_que_dibujar() {
        return;
    }
    state.preparar_fotograma();

    // Sacamos el backend del estado mientras dibujamos (y lo devolvemos al final)
    let Some(mut backend) = state.backend.take() else { return };
    // Cuánto se parece el búfer a uno anterior (para repintar solo lo que cambia).
    // En el primer fotograma no hay ninguno anterior: se pinta todo.
    let edad = if std::mem::replace(&mut state.primer_fotograma, false) {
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
        let elementos = state.elementos_salida(renderer, output);
        match damage_tracker.render_output(renderer, &mut framebuffer, edad, &elementos, KAZE_FONDO) {
            Ok(resultado) => resultado.damage.cloned(),
            Err(error) => {
                eprintln!("Kaze: no se pudo dibujar el fotograma: {error:?}");
                None
            }
        }
    };
    // Solo se manda a la pantalla si algo ha cambiado de verdad
    let enviado = match danado {
        Some(zonas) if !zonas.is_empty() => backend.submit(Some(&zonas)).is_ok(),
        _ => false,
    };
    state.backend = Some(backend);

    if enviado {
        // La pantalla marca el ritmo: avisamos a las apps y, si sigue habiendo
        // movimiento, pedimos el siguiente
        state.enviar_fotogramas(output);
        if state.hay_que_dibujar()
            && let Some(backend) = state.backend.as_ref()
        {
            backend.window().request_redraw();
        }
    } else {
        esperar_y_seguir(state, output);
    }
    state.despues_de_pintar();
}

/// No había nada nuevo que enseñar: dentro de un momento avisamos a las apps y miramos otra vez.
fn esperar_y_seguir(state: &mut Kaze, output: &Output) {
    if std::mem::replace(&mut state.espera_ventana, true) {
        return;
    }
    let output = output.clone();
    let _ = state.handle.insert_source(Timer::from_duration(RITMO), move |_, _, state| {
        state.espera_ventana = false;
        state.enviar_fotogramas(&output);
        if state.hay_que_dibujar()
            && let Some(backend) = state.backend.as_ref()
        {
            backend.window().request_redraw();
        }
        let _ = state.display_handle.flush_clients();
        TimeoutAction::Drop
    });
}
