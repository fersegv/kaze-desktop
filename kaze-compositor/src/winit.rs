use std::time::Duration;

use smithay::{
    backend::{
        renderer::{
            damage::OutputDamageTracker,
            element::{
                AsRenderElements, surface::WaylandSurfaceRenderElement, texture::TextureRenderElement,
                utils::RescaleRenderElement,
            },
            gles::{GlesRenderer, GlesTexture},
        },
        winit::{self, WinitEvent},
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::EventLoop,
    desktop::Window,
    utils::{Point, Rectangle, Transform},
};

use crate::Kaze;

smithay::backend::renderer::element::render_elements! {
    /// Todo lo que Kaze sabe dibujar. De momento: ventanas (que pueden crecer y desvanecerse).
    pub KazeElemento<=GlesRenderer>;
    Ventana=RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>,
    Cierre=RescaleRenderElement<TextureRenderElement<GlesTexture>>,
    Forma=smithay::backend::renderer::gles::element::PixelShaderElement,
    Fondo=TextureRenderElement<GlesTexture>,
    Capa=WaylandSurfaceRenderElement<GlesRenderer>,
}

/// Elementos de una capa (Overlay, Top, Bottom o Background) en este fotograma.
fn elementos_capa(
    renderer: &mut GlesRenderer,
    salida: &Output,
    capa: smithay::wayland::shell::wlr_layer::Layer,
    escala: f64,
) -> Vec<KazeElemento> {
    let mapa = smithay::desktop::layer_map_for_output(salida);
    let mut elementos = Vec::new();
    // De delante hacia atrás
    for superficie in mapa.layers_on(capa).rev() {
        let Some(geometria) = mapa.layer_geometry(superficie) else { continue };
        let donde = geometria.loc.to_physical_precise_round(escala);
        let partes: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            superficie.render_elements(renderer, donde, escala.into(), 1.0);
        elementos.extend(partes.into_iter().map(KazeElemento::Capa));
    }
    elementos
}

/// Color de fondo de reserva, si la imagen de fondo no se pudiera cargar (gris casi negro).
/// Formato: [rojo, verde, azul, opacidad], cada uno de 0.0 a 1.0.
const KAZE_FONDO: [f32; 4] = [0.055, 0.055, 0.063, 1.0];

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
    output.change_current_state(Some(mode), Some(Transform::Flipped180), None, Some((0, 0).into()));
    output.set_preferred(mode);

    state.space.map_output(&output, (0, 0));

    let mut damage_tracker = OutputDamageTracker::from_output(&output);

    // El backend (ventana + GPU) vive en el estado de Kaze, para que otras partes
    // (como la animación de cierre) puedan usar la GPU.
    state.backend = Some(backend);

    event_loop.handle().insert_source(winit, move |event, _, state| {
        match event {
            WinitEvent::Resized { size, .. } => state.pantalla_cambia(size),
            WinitEvent::Input(event) => state.process_input_event(event),
            WinitEvent::Redraw => {
                // ¿Ha cambiado el tamaño sin avisar? (en Wayland, al pedir una resolución,
                // la ventana cambia al momento y no siempre llega el aviso)
                if let Some(real) = state.backend.as_ref().map(|b| b.window_size())
                    && output.current_mode().map(|m| m.size) != Some(real)
                {
                    state.pantalla_cambia(real);
                }
                // Sacamos el backend del estado mientras dibujamos (y lo devolvemos al final)
                let Some(mut backend) = state.backend.take() else { return };
                let size = backend.window_size();
                let damage = Rectangle::from_size(size);

                let dibujado = 'fotograma: {
                    let (renderer, mut framebuffer) = match backend.bind() {
                        Ok(enlace) => enlace,
                        Err(error) => {
                            // Un fotograma que no se puede dibujar no debe tumbar Kaze
                            eprintln!("Kaze: no se pudo preparar el fotograma: {error:?}");
                            break 'fotograma false;
                        }
                    };
                    let escala_pantalla = output.current_scale().fractional_scale();
                    state.aperturas.limpiar(&state.space);
                    state.cierres.retain(|cierre| !cierre.terminado());

                    // Se dibuja de delante hacia atrás: primero lo que está más arriba.
                    // Las ventanas que se están cerrando van por encima de todo.
                    // Delante de todo: el selector de Alt+Tab (si está abierto)
                    let mut elementos: Vec<KazeElemento> = state.dibujar_selector(renderer, escala_pantalla);
                    elementos.extend(
                        state
                            .cierres
                            .iter()
                            .rev()
                            .map(|cierre| KazeElemento::Cierre(cierre.elemento())),
                    );
                    // Encima de las ventanas: menús y barras (capas Overlay y Top)
                    {
                        use smithay::wayland::shell::wlr_layer::Layer;
                        elementos.extend(elementos_capa(renderer, &output, Layer::Overlay, escala_pantalla));
                        elementos.extend(elementos_capa(renderer, &output, Layer::Top, escala_pantalla));
                    }
                    let ventanas: Vec<Window> = state.space.elements().rev().cloned().collect();

                    for ventana in ventanas {
                        let estado = state.aperturas.progreso(&ventana);

                        // Las ventanas nuevas se colocan en el centro de la pantalla
                        if estado.recien_abierta {
                            let pantalla = output
                                .current_mode()
                                .map(|modo| modo.size.to_f64().to_logical(escala_pantalla).to_i32_round::<i32>())
                                .unwrap_or_default();
                            let tamano = ventana.geometry().size;
                            // En cascada: cada ventana nueva un poco más abajo y a la derecha
                            let otras = (state.space.elements().count() as i32 - 1).max(0);
                            let desplazamiento = (otras % 8) * 32;
                            let centrada: Point<i32, smithay::utils::Logical> = (
                                ((pantalla.w - tamano.w) / 2).max(0) + desplazamiento,
                                ((pantalla.h - tamano.h) / 2).max(0) + desplazamiento,
                            )
                                .into();
                            state.space.map_element(ventana.clone(), centrada, true);
                            // La ventana nueva recibe el teclado
                            state.enfocar(&ventana);
                        }

                        let Some(posicion) = state.space.element_location(&ventana) else {
                            continue;
                        };
                        let geometria = ventana.geometry();
                        // Apertura × efecto de levantar/aterrizar al arrastrar
                        let (opacidad_arrastre, escala_arrastre) = state.efecto_arrastre(&ventana);
                        let opacidad = estado.opacidad * opacidad_arrastre;
                        let escala = estado.escala * escala_arrastre;

                        // Las ventanas crecen desde su centro
                        let centro = (posicion
                            + Point::from((geometria.size.w / 2, geometria.size.h / 2)))
                        .to_physical_precise_round(escala_pantalla);
                        let donde_pintar = (posicion - geometria.loc).to_physical_precise_round(escala_pantalla);

                        let superficies: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                            ventana.render_elements(renderer, donde_pintar, escala_pantalla.into(), opacidad);
                        elementos.extend(superficies.into_iter().map(|superficie| {
                            KazeElemento::Ventana(RescaleRenderElement::from_element(superficie, centro, escala))
                        }));

                        // Justo debajo de la ventana que arrastras: dónde va a encajar
                        let es_la_arrastrada =
                            state.arrastre.as_ref().map(|a| a.ventana == ventana).unwrap_or(false);
                        if es_la_arrastrada
                            && let Some((zona, aparicion)) = state.vista_previa_encaje()
                            && let Some(forma) = state.asegurar_forma(renderer)
                        {
                            let a = aparicion as f32;
                            elementos.push(KazeElemento::Forma(crate::atajos::rectangulo_redondeado(
                                &forma,
                                zona,
                                [0.85, 0.85, 0.9, 0.16 * a],
                                16.0,
                            )));
                        }
                    }

                    // Debajo de las ventanas: capas Bottom y Background (escritorio, widgets…)
                    {
                        use smithay::wayland::shell::wlr_layer::Layer;
                        elementos.extend(elementos_capa(renderer, &output, Layer::Bottom, escala_pantalla));
                        elementos.extend(elementos_capa(renderer, &output, Layer::Background, escala_pantalla));
                    }

                    // Al fondo de todo: el fondo de pantalla
                    if let Some(modo) = output.current_mode() {
                        elementos.extend(state.elementos_fondo(renderer, modo.size, escala_pantalla));
                    }

                    if let Err(error) =
                        damage_tracker.render_output(renderer, &mut framebuffer, 0, &elementos, KAZE_FONDO)
                    {
                        eprintln!("Kaze: no se pudo dibujar el fotograma: {error:?}");
                        break 'fotograma false;
                    }
                    true
                };
                if !dibujado || backend.submit(Some(&[damage])).is_err() {
                    // Lo intentamos otra vez en el siguiente fotograma
                    backend.window().request_redraw();
                    state.backend = Some(backend);
                    return;
                }

                state.space.elements().for_each(|window| {
                    window.send_frame(
                        &output,
                        state.start_time.elapsed(),
                        Some(Duration::ZERO),
                        |_, _| Some(output.clone()),
                    )
                });

                // Las barras y menús también necesitan saber cuándo pintar
                {
                    let mapa = smithay::desktop::layer_map_for_output(&output);
                    for capa in mapa.layers() {
                        capa.send_frame(&output, state.start_time.elapsed(), Some(Duration::ZERO), |_, _| {
                            Some(output.clone())
                        });
                    }
                }

                // Contamos a la barra de tareas si ha cambiado algo
                state.publicar_ipc();

                state.space.refresh();
                state.popups.cleanup();
                let _ = state.display_handle.flush_clients();

                // Pedimos el siguiente fotograma
                backend.window().request_redraw();
                state.backend = Some(backend);
            }
            WinitEvent::CloseRequested => {
                state.loop_signal.stop();
            }
            _ => (),
        };
    })?;

    Ok(())
}
