use std::{ffi::OsString, sync::Arc};

use smithay::{
    desktop::{PopupManager, Space, Window, WindowSurfaceType},
    input::{Seat, SeatState},
    reexports::{
        calloop::{EventLoop, Interest, LoopSignal, Mode, PostAction, generic::Generic},
        wayland_server::{
            Display, DisplayHandle,
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::wl_surface::WlSurface,
        },
    },
    utils::{Logical, Point},
    wayland::{
        compositor::{CompositorClientState, CompositorState},
        output::OutputManagerState,
        selection::data_device::DataDeviceState,
        shell::{wlr_layer::WlrLayerShellState, xdg::XdgShellState},
        shm::ShmState,
        socket::ListeningSocketSource,
    },
};

pub struct Kaze {
    pub start_time: std::time::Instant,
    pub socket_name: OsString,
    pub display_handle: DisplayHandle,

    pub space: Space<Window>,
    pub loop_signal: LoopSignal,

    // Smithay State
    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    /// Barras y menús (layer-shell)
    pub capas_state: WlrLayerShellState,
    pub shm_state: ShmState,
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<Kaze>,
    pub data_device_state: DataDeviceState,
    pub popups: PopupManager,

    pub seat: Seat<Self>,

    /// Animaciones de apertura de ventanas
    pub aperturas: crate::animacion::Aperturas,
    /// Ventanas que se están cerrando (sus "fotos" animándose)
    pub cierres: Vec<crate::cierre::Cierre>,
    /// Atajos de teclado y selector de ventanas (Alt+Tab)
    pub atajos: crate::atajos::Atajos,
    /// true = Kaze corre dentro de una ventana (desarrollo); Ctrl+Alt hace de tecla Windows
    pub modo_ventana: bool,
    /// Ventana que se está arrastrando (si hay alguna)
    pub arrastre: Option<crate::arrastre::Arrastre>,
    /// Ventanas recién soltadas que están "aterrizando"
    pub aterrizajes: Vec<(Window, std::time::Instant)>,
    /// Canal con la shell y ventanas minimizadas
    pub ipc: crate::ipc::Ipc,
    /// Fondo de pantalla (imagen o color, con fundido al cambiar)
    pub fondos: crate::fondo::Fondos,
    /// Resoluciones posibles y pantalla completa
    pub pantalla: crate::pantalla::Pantalla,
    /// Quién tenía el teclado antes de que un menú se lo quedara (para devolvérselo)
    pub foco_previo: Option<crate::foco::Foco>,
    /// Modo claro u oscuro (cambia el fondo de Kaze y el selector de Alt+Tab)
    pub tema: kaze_ipc::Tema,
    /// Para programar cosas en el bucle de Kaze (temporizadores, tareas)
    pub handle: smithay::reexports::calloop::LoopHandle<'static, Kaze>,
    /// Hasta cuándo hay que seguir pintando (ver render.rs)
    pub animar_hasta: std::time::Instant,
    /// Modo ventana: su pantalla y lo necesario para pintarla
    pub lienzo: Option<crate::winit::Lienzo>,
    /// La forma del puntero que pide la app de debajo
    pub cursor: smithay::input::pointer::CursorImageStatus,
    /// Imágenes de punteros (sesión real)
    pub cursores: crate::cursor::Cursores,
    /// Imágenes de las apps en la GPU (ver gpu.rs)
    pub dmabuf: Option<(smithay::wayland::dmabuf::DmabufState, smithay::wayland::dmabuf::DmabufGlobal)>,
    /// Las capas de la shell que no han pedido una pantalla concreta (van en la principal)
    pub capas_libres: Vec<WlSurface>,
    /// Arrastrando una ventana: lo que se lleva empujado contra el borde de la pantalla
    pub empuje: f64,
    /// La pantalla de la última captura (ahí sale el recorte)
    pub captura_en: Option<smithay::output::Output>,
    /// Sincronización explícita con las apps (la necesitan los drivers de NVIDIA)
    pub sincronia: Option<smithay::wayland::drm_syncobj::DrmSyncobjState>,
    pub viewporter_state: Option<smithay::wayland::viewporter::ViewporterState>,
    pub escalas_state: Option<smithay::wayland::fractional_scale::FractionalScaleManagerState>,
    /// Ajustes del ratón y el touchpad
    pub entrada: kaze_ipc::Entrada,
    /// La sesión real: tarjeta gráfica, pantallas, teclado y ratón (ver sesion.rs)
    pub sesion: Option<crate::sesion::Sesion>,
    /// La pantalla de bloqueo y el bloqueo por no usar el equipo
    pub bloqueo: crate::bloqueo::Bloqueo,
    /// Apagar la pantalla y suspender tras un rato sin usar el equipo
    pub energia: crate::energia::Energia,
    /// Barras de título que pinta Kaze (y sus sombras)
    pub decoraciones: crate::decoracion::Decoraciones,
    pub xdg_decoration_state: smithay::wayland::shell::xdg::decoration::XdgDecorationState,
    /// Gestor de ventanas X11 (XWayland), cuando ya está en marcha
    pub xwm: Option<smithay::xwayland::X11Wm>,
    /// Lo que vigila el arranque de XWayland, y cuándo se ha caído últimamente
    pub xwayland_fuente: Option<smithay::reexports::calloop::RegistrationToken>,
    pub xwayland_caidas: Vec<std::time::Instant>,
    pub xwayland_shell_state: smithay::wayland::xwayland_shell::XWaylandShellState,
    /// Dónde dejaste cada app la última vez (posición, tamaño, maximizada)
    pub memoria: crate::memoria::Memoria,
    /// Para que una app pueda pedir pasar al frente (al abrir un enlace, al
    /// volver a lanzarla estando ya abierta…)
    pub activacion: smithay::wayland::xdg_activation::XdgActivationState,
    /// Los programas que están viendo la pantalla (grabar, compartir)
    pub compartir: crate::compartir::Compartir,
    /// Diálogos: de qué ventana es cada uno y cuáles palpitan
    pub dialogos: crate::dialogos::Dialogos,
    /// Qué ventanas son juegos y si hay uno delante
    pub juegos: crate::juegos::Juegos,
    /// Cuánto se mueve Kaze: lo elegido en Configuración y cómo está el equipo
    pub efectos: crate::efectos::Efectos,
    /// Con qué se pinta: con la gráfica o con el procesador
    pub grafica: crate::suelo::Grafica,
    /// Modo ventana: dónde estaba el ratón de tu escritorio la última vez (para
    /// saber cuánto se ha movido cuando un juego se queda con él)
    pub raton_anterior: Option<Point<f64, Logical>>,
    /// Ventanas a pantalla completa y dónde estaban antes
    pub antes_completa: Vec<(Window, smithay::utils::Rectangle<i32, Logical>)>,
    /// La ventana de desarrollo y la GPU
    pub backend: Option<
        smithay::backend::winit::WinitGraphicsBackend<smithay::backend::renderer::gles::GlesRenderer>,
    >,
}

impl Kaze {
    pub fn new(event_loop: &mut EventLoop<'static, Self>, display: Display<Self>) -> Self {
        let start_time = std::time::Instant::now();

        let dh = display.handle();

        // Here we initialize implementations of some wayland protocols
        // Some of them require us to implement traits on the Kaze state,
        // you can find those implementations in the `crate::handlers` module

        // Initialize protocols needed for displaying windows
        let compositor_state = CompositorState::new::<Self>(&dh);
        // Les decimos a las apps que aquí se puede minimizar, maximizar y poner a
        // pantalla completa: las que dibujan su barra (Chrome…) enseñan esos botones
        let xdg_shell_state = {
            use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::WmCapabilities;
            XdgShellState::new_with_capabilities::<Self>(
                &dh,
                [WmCapabilities::Maximize, WmCapabilities::Minimize, WmCapabilities::Fullscreen],
            )
        };
        let capas_state = WlrLayerShellState::new::<Self>(&dh);
        // Además de los formatos de siempre, el que usan las fotos de la pantalla
        // (grabar y compartir), para que los programas puedan preparar dónde recibirlas
        let shm_state = ShmState::new::<Self>(
            &dh,
            vec![
                smithay::reexports::wayland_server::protocol::wl_shm::Format::Xbgr8888,
                smithay::reexports::wayland_server::protocol::wl_shm::Format::Abgr8888,
            ],
        );
        let popups = PopupManager::default();
        // Escalado fraccionado (125 %, 150 %…): las apps pintan a la resolución justa.
        // Con KAZE_SIN_FRACCIONAL=1 no se ofrece (por si alguna app se ve mal con él)
        // En modo ventana (desarrollo) no se ofrece: ahí manda la escala de tu escritorio
        let fraccional = std::env::var_os("KAZE_SIN_FRACCIONAL").is_none() && crate::sesion::pedida();
        let viewporter_state = fraccional.then(|| smithay::wayland::viewporter::ViewporterState::new::<Self>(&dh));
        let escalas_state =
            fraccional.then(|| smithay::wayland::fractional_scale::FractionalScaleManagerState::new::<Self>(&dh));
        // Movimiento "en crudo" del ratón (lo usan los juegos)
        smithay::wayland::relative_pointer::RelativePointerManagerState::new::<Self>(&dh);
        // Grabar y compartir la pantalla
        crate::compartir::iniciar(&dh);
        // Los diálogos pueden decir que hay que contestarlos antes de seguir
        smithay::wayland::shell::xdg::dialog::XdgDialogState::new::<Self>(&dh);
        // Y quedarse con el ratón: fijo en el sitio (mover la cámara) o sin
        // dejarlo salir de la ventana
        smithay::wayland::pointer_constraints::PointerConstraintsState::new::<Self>(&dh);

        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&dh);
        // Para asociar cada ventana X11 con su superficie Wayland
        let xwayland_shell_state = smithay::wayland::xwayland_shell::XWaylandShellState::new::<Self>(&dh);
        // Para que las apps dejen a Kaze ponerles la barra de título
        let xdg_decoration_state = smithay::wayland::shell::xdg::decoration::XdgDecorationState::new::<Self>(&dh);

        let activacion = smithay::wayland::xdg_activation::XdgActivationState::new::<Self>(&dh);
        // Las apps piden la forma del puntero por su nombre (flecha, mano, "I"…) y
        // lo pinta Kaze: el mismo puntero y el mismo tamaño en todas
        smithay::wayland::cursor_shape::CursorShapeManagerState::new::<Self>(&dh);

        // Las apps que reproducen vídeo o están en una llamada pueden pedir que no se bloquee
        smithay::wayland::idle_inhibit::IdleInhibitManagerState::new::<Self>(&dh);

        // Data device is responsible for clipboard and drag-and-drop
        let data_device_state = DataDeviceState::new::<Self>(&dh);

        // A seat is a group of keyboards, pointer and touch devices.
        // A seat typically has a pointer and maintains a keyboard focus and a pointer focus.
        let mut seat_state = SeatState::new();
        let mut seat: Seat<Self> = seat_state.new_wl_seat(&dh, "winit");

        // Teclado: el del sistema (o español). Se puede cambiar con la variable KAZE_TECLADO
        // (ej: "us", "es,us", "es:cat" para una variante). La Bienvenida lo cambia al momento.
        // 200 = ms antes de que una tecla mantenida empiece a repetirse; 25 = repeticiones por segundo.
        let (distribucion, variante) = std::env::var("KAZE_TECLADO")
            .ok()
            .map(|valor| match valor.split_once(':') {
                Some((d, v)) => (d.to_string(), v.to_string()),
                None => (valor, String::new()),
            })
            .or_else(distribucion_del_sistema)
            .unwrap_or_else(|| ("es".to_string(), String::new()));
        let teclado = smithay::input::keyboard::XkbConfig {
            layout: &distribucion,
            variant: &variante,
            ..Default::default()
        };
        seat.add_keyboard(teclado, 200, 25).unwrap();

        // Notify clients that we have a pointer (mouse)
        // Here we assume that there is always pointer plugged in
        seat.add_pointer();

        // A space represents a two-dimensional plane. Windows and Outputs can be mapped onto it.
        //
        // Windows get a position and stacking order through mapping.
        // Outputs become views of a part of the Space and can be rendered via Space::render_output.
        let space = Space::default();

        // Setup a wayland socket that will be used to accept clients
        let socket_name = Self::init_wayland_listener(display, event_loop);

        // Get the loop signal, used to stop the event loop
        let loop_signal = event_loop.get_signal();

        Self {
            start_time,
            display_handle: dh,

            space,
            loop_signal,
            socket_name,

            compositor_state,
            xdg_shell_state,
            capas_state,
            shm_state,
            output_manager_state,
            seat_state,
            data_device_state,
            popups,
            seat,
            aperturas: Default::default(),
            cierres: Vec::new(),
            atajos: Default::default(),
            modo_ventana: true,
            fondos: Default::default(),
            pantalla: crate::pantalla::Pantalla::guardada(),
            foco_previo: None,
            tema: crate::fondo::tema_guardado(),
            ipc: Default::default(),
            arrastre: None,
            aterrizajes: Vec::new(),
            handle: event_loop.handle(),
            animar_hasta: std::time::Instant::now(),
            lienzo: None,
            cursor: smithay::input::pointer::CursorImageStatus::default_named(),
            cursores: Default::default(),
            bloqueo: Default::default(),
            energia: Default::default(),
            sesion: None,
            dmabuf: None,
            sincronia: None,
            capas_libres: Vec::new(),
            empuje: 0.0,
            captura_en: None,
            viewporter_state,
            escalas_state,
            entrada: crate::sesion::entrada_guardada(),
            backend: None,
            decoraciones: crate::decoracion::Decoraciones::nuevas(),
            xdg_decoration_state,
            xwm: None,
            xwayland_fuente: None,
            xwayland_caidas: Vec::new(),
            xwayland_shell_state,
            antes_completa: Vec::new(),
            compartir: Default::default(),
            dialogos: Default::default(),
            juegos: Default::default(),
            efectos: crate::efectos::Efectos::nuevos(),
            grafica: Default::default(),
            raton_anterior: None,
            memoria: Default::default(),
            activacion,
        }
    }

    fn init_wayland_listener(display: Display<Kaze>, event_loop: &mut EventLoop<Self>) -> OsString {
        // Creates a new listening socket, automatically choosing the next available `wayland` socket name.
        let listening_socket = ListeningSocketSource::new_auto().unwrap();

        // Get the name of the listening socket.
        // Clients will connect to this socket.
        let socket_name = listening_socket.socket_name().to_os_string();

        let loop_handle = event_loop.handle();

        loop_handle
            .insert_source(listening_socket, move |client_stream, _, state| {
                // Inside the callback, you should insert the client into the display.
                //
                // You may also associate some data with the client when inserting the client.
                let cliente = state
                    .display_handle
                    .insert_client(client_stream, Arc::new(ClientState::default()))
                    .unwrap();
                if let Ok(credenciales) = cliente.get_credentials(&state.display_handle)
                    && let Some(datos) = cliente.get_data::<ClientState>()
                {
                    let programa = std::fs::read_to_string(format!("/proc/{}/comm", credenciales.pid))
                        .map(|t| t.trim().to_string())
                        .unwrap_or_default();
                    let _ = datos.programa.set(programa);
                    let en_caja = std::fs::read_to_string(format!("/proc/{}/cgroup", credenciales.pid))
                        .is_ok_and(|grupo| crate::compartir::en_caja(&grupo));
                    let _ = datos.en_caja.set(en_caja);
                }
            })
            .expect("Failed to init the wayland event source.");

        // You also need to add the display itself to the event loop, so that client events will be processed by wayland-server.
        loop_handle
            .insert_source(
                Generic::new(display, Interest::READ, Mode::Level),
                |_, display, state| {
                    // Safety: we don't drop the display
                    unsafe {
                        display.get_mut().dispatch_clients(state).unwrap();
                    }
                    Ok(PostAction::Continue)
                },
            )
            .unwrap();

        socket_name
    }

    /// ¿Está el ratón encima de una barra o un menú (capas que van por encima de las ventanas)?
    pub fn sobre_capa_superior(&self, pos: Point<f64, Logical>) -> bool {
        use smithay::{desktop::layer_map_for_output, wayland::shell::wlr_layer::Layer};
        let Some(salida) = self.salida_en(pos) else { return false };
        let Some(pantalla) = self.space.output_geometry(&salida) else { return false };
        let mapa = layer_map_for_output(&salida);
        let local = pos - pantalla.loc.to_f64();
        mapa.layer_under(Layer::Overlay, local).is_some()
            || (self.completa_arriba(&salida).is_none() && mapa.layer_under(Layer::Top, local).is_some())
    }

    /// La ventana a pantalla completa que tapa las barras de esta pantalla: la
    /// que está arriba del todo (sin contar sus menús sueltos), si lo está.
    pub fn completa_arriba(&self, salida: &smithay::output::Output) -> Option<Window> {
        use crate::ventana::Ventana;
        let zona = self.space.output_geometry(salida)?;
        self.space
            .elements()
            .rev()
            .filter(|ventana| !ventana.es_suelta())
            .find(|ventana| self.space.element_bbox(ventana).is_some_and(|caja| caja.overlaps(zona)))
            .filter(|ventana| ventana.a_pantalla_completa())
            .cloned()
    }

    /// La capa de abajo (el escritorio) que hay bajo el ratón, si quiere teclado.
    pub fn escritorio_bajo(&self, pos: Point<f64, Logical>) -> Option<WlSurface> {
        use smithay::{
            desktop::layer_map_for_output,
            wayland::shell::wlr_layer::{KeyboardInteractivity, Layer},
        };
        let salida = self.salida_en(pos)?;
        let pantalla = self.space.output_geometry(&salida)?;
        let mapa = layer_map_for_output(&salida);
        let local = pos - pantalla.loc.to_f64();
        let capa = mapa
            .layer_under(Layer::Bottom, local)
            .or_else(|| mapa.layer_under(Layer::Background, local))?;
        (capa.cached_state().keyboard_interactivity != KeyboardInteractivity::None)
            .then(|| capa.wl_surface().clone())
    }

    /// Ninguna ventana queda activa (por ejemplo, al hacer clic en el escritorio).
    pub fn desactivar_ventanas(&mut self) {
        self.space.elements().for_each(|window| {
            window.set_activated(false);
            crate::ventana::Ventana::enviar_pendiente(window);
        });
    }

    /// ¿Tiene el teclado una capa (un menú) en vez de una ventana?
    pub fn teclado_en_capa(&self) -> bool {
        use smithay::desktop::{WindowSurfaceType, layer_map_for_output};
        let Some(foco) = self.seat.get_keyboard().and_then(|teclado| teclado.current_focus()) else {
            return false;
        };
        let Some(foco) = foco.superficie() else { return false };
        self.space.outputs().any(|salida| {
            layer_map_for_output(salida)
                .layer_for_surface(&foco, WindowSurfaceType::TOPLEVEL)
                .is_some()
        })
    }

    /// Qué hay debajo del ratón: primero menús y barras, luego ventanas, luego el fondo.
    pub fn surface_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        use smithay::{desktop::layer_map_for_output, wayland::shell::wlr_layer::Layer};

        // Con la pantalla bloqueada solo existe la pantalla de bloqueo
        if self.bloqueo.activo {
            return self.superficie_bloqueo_en(pos);
        }

        let salida = self.salida_en(pos)?;
        let pantalla = self.space.output_geometry(&salida)?;
        let mapa = layer_map_for_output(&salida);
        let local = pos - pantalla.loc.to_f64();
        let en_capa = |capa: Layer| {
            let superficie = mapa.layer_under(capa, local)?;
            let geometria = mapa.layer_geometry(superficie)?;
            superficie
                .surface_under(local - geometria.loc.to_f64(), WindowSurfaceType::ALL)
                .map(|(s, p)| (s, (p + geometria.loc + pantalla.loc).to_f64()))
        };
        let en_ventana = || {
            self.space.element_under(pos).and_then(|(window, location)| {
                window
                    .surface_under(pos - location.to_f64(), WindowSurfaceType::ALL)
                    .map(|(s, p)| (s, (p + location).to_f64()))
            })
        };
        // Encima de una barra de título de Kaze no hay ninguna app
        let sobre_barra = || self.decoracion_en(pos).is_some();
        // Debajo de un juego o un vídeo a pantalla completa, la barra de tareas no se toca
        let barras_tapadas = self.completa_arriba(&salida).is_some();
        en_capa(Layer::Overlay).or_else(|| if barras_tapadas { None } else { en_capa(Layer::Top) }).or_else(|| {
            if sobre_barra() {
                return None;
            }
            en_ventana()
                .or_else(|| en_capa(Layer::Bottom))
                .or_else(|| en_capa(Layer::Background))
        })
    }
}

/// La distribución de teclado elegida en el sistema (la que pone `localectl`), si hay.
fn distribucion_del_sistema() -> Option<(String, String)> {
    let texto = std::fs::read_to_string("/etc/X11/xorg.conf.d/00-keyboard.conf").ok()?;
    leer_teclado_xorg(&texto)
}

/// Option "XkbLayout" "es" y Option "XkbVariant" "cat" → ("es", "cat")
fn leer_teclado_xorg(texto: &str) -> Option<(String, String)> {
    let valor = |clave: &str| {
        texto
            .lines()
            .find(|l| l.contains(clave))
            .and_then(|l| l.split('"').nth(3))
            .map(|v| v.trim().to_string())
            .unwrap_or_default()
    };
    let distribucion = valor("XkbLayout");
    (!distribucion.is_empty()).then(|| (distribucion, valor("XkbVariant")))
}

impl Kaze {
    /// Otra distribución de teclado, al momento (sin cerrar las apps).
    pub fn cambiar_teclado(&mut self, distribucion: &str, variante: &str) {
        let Some(teclado) = self.seat.get_keyboard() else { return };
        let config = smithay::input::keyboard::XkbConfig {
            layout: distribucion,
            variant: variante,
            ..Default::default()
        };
        if teclado.set_xkb_config(self, config).is_err() {
            eprintln!("Kaze: no conozco el teclado «{distribucion}» («{variante}»)");
        }
    }
}

#[cfg(test)]
mod pruebas_teclado {
    #[test]
    fn lee_distribucion_y_variante() {
        let texto = "Section \"InputClass\"\n    Option \"XkbLayout\" \"es\"\n    Option \"XkbVariant\" \"cat\"\nEndSection\n";
        assert_eq!(super::leer_teclado_xorg(texto), Some(("es".into(), "cat".into())));
        assert_eq!(super::leer_teclado_xorg("Option \"XkbLayout\" \"us\""), Some(("us".into(), String::new())));
        assert_eq!(super::leer_teclado_xorg(""), None);
    }
}

/// Data associated with a wayland client that connects to Kaze.
/// One instance of this type per client.
#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
    /// El programa que se ha conectado (para el registro)
    pub programa: std::sync::OnceLock<String>,
    /// ¿Es una app de Flatpak (vive en su caja)?
    pub en_caja: std::sync::OnceLock<bool>,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, motivo: DisconnectReason) {
        // Si la barra se va, que quede apuntado por qué
        if self.programa.get().is_some_and(|p| p == "kaze-shell") {
            println!("Kaze: kaze-shell se ha desconectado ({motivo:?})");
        }
    }
}
