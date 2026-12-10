//! Modo desarrollo: Kaze dentro de una ventana de tu escritorio actual (KDE).

use smithay::{
    backend::{
        renderer::damage::OutputDamageTracker,
        winit::{self, WinitEvent},
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::EventLoop,
    utils::Transform,
};

use crate::{Kaze, render::KAZE_FONDO};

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
        contador: OutputDamageTracker::from_output(&output),
        salida: output,
    });

    // El backend (ventana + GPU) vive en el estado de Kaze, para que otras partes
    // (como la animación de cierre) puedan usar la GPU.
    state.backend = Some(backend);
    state.modo_ventana = true;
    // Las apps pueden darnos sus imágenes directamente en la GPU (solo si hay
    // aceleración gráfica: pintando por software no aporta nada)
    let por_software = std::env::var_os("LIBGL_ALWAYS_SOFTWARE").is_some() || pinta_por_software(state);
    state.preparar_pintado(std::path::Path::new(""), "");
    state.aplicar_pintado(por_software);
    if !por_software {
        state.iniciar_dmabuf();
    }

    event_loop.handle().insert_source(winit, move |event, _, state| {
        match event {
            WinitEvent::Resized { size, .. } => state.pantalla_cambia(size),
            WinitEvent::Input(event) => state.process_input_event(event),
            WinitEvent::Redraw => pintar(state),
            WinitEvent::CloseRequested => state.loop_signal.stop(),
            _ => (),
        };
    })?;

    Ok(())
}

/// ¿La "GPU" es en realidad el procesador? (máquina virtual sin aceleración)
fn pinta_por_software(state: &mut Kaze) -> bool {
    let Some(renderer) = state.renderer() else { return true };
    smithay::backend::egl::EGLDevice::device_for_display(renderer.egl_context().display())
        .map(|dispositivo| dispositivo.is_software())
        .unwrap_or(true)
}

/// La pantalla de la ventana de desarrollo y lo necesario para pintarla.
pub struct Lienzo {
    salida: Output,
    pintor: OutputDamageTracker,
    /// Para contar las imágenes que cambian de verdad (Configuración → Kaze)
    contador: OutputDamageTracker,
}

/// Hay algo que pintar: se lo pedimos a la ventana.
pub fn despertar(state: &mut Kaze) {
    if let Some(backend) = state.backend.as_ref() {
        backend.window().request_redraw();
    }
}

/// Pinta un fotograma entero y, mientras haya movimiento, pide el siguiente.
///
/// Igual que antes de la Fase 1 (pantalla entera en cada fotograma: dentro de KDE,
/// en una máquina virtual, repintar solo trozos dejaba rayas). La diferencia es
/// que, cuando todo está quieto, se para y no gasta nada.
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
    if !state.hay_que_dibujar() && std::env::var_os("KAZE_AHORRO").is_some() {
        state.lienzo = Some(lienzo);
        return;
    }
    state.preparar_fotograma();

    // Sacamos el backend del estado mientras dibujamos (y lo devolvemos al final)
    let Some(mut backend) = state.backend.take() else {
        state.lienzo = Some(lienzo);
        return;
    };
    let mut cambiado = false;
    let midiendo = state.efectos.midiendo();
    let dibujado = 'fotograma: {
        let (renderer, mut framebuffer) = match backend.bind() {
            Ok(enlace) => enlace,
            Err(error) => {
                // Un fotograma que no se puede dibujar no debe tumbar Kaze
                eprintln!("Kaze: no se pudo preparar el fotograma: {error:?}");
                break 'fotograma false;
            }
        };
        let elementos = state.elementos_salida(renderer, &output);
        // Aquí se pinta siempre entero: lo que ha cambiado de verdad se mira aparte,
        // y solo mientras alguien lo está midiendo
        if midiendo {
            cambiado = lienzo.contador.damage_output(1, &elementos).is_ok_and(|(zonas, _)| zonas.is_some());
        }
        if let Err(error) = lienzo.pintor.render_output(renderer, &mut framebuffer, 0, &elementos, KAZE_FONDO) {
            eprintln!("Kaze: no se pudo dibujar el fotograma: {error:?}");
            break 'fotograma false;
        }
        true
    };
    if cambiado {
        state.efectos.imagen_pintada();
    }
    // Se manda la imagen entera, sin zonas (la forma más simple y segura)
    let enviado = dibujado && backend.submit(None).is_ok();
    state.backend = Some(backend);
    state.lienzo = Some(lienzo);

    if enviado {
        state.enviar_fotogramas(&output);
    }
    state.despues_de_pintar();

    // El siguiente fotograma. En modo ventana pintamos siempre, como antes de la
    // Fase 1 (a 60 por segundo, al ritmo de tu escritorio): gasta algo más, pero
    // dentro de KDE en una máquina virtual es lo único que se ve siempre bien.
    // Con KAZE_AHORRO=1 se para cuando todo está quieto.
    if state.hay_que_dibujar() || !enviado || std::env::var_os("KAZE_AHORRO").is_none() {
        despertar(state);
    }
}
