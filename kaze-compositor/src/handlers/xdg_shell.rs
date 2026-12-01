use smithay::{
    desktop::{PopupKind, PopupManager, Space, Window, find_popup_root_surface, get_popup_toplevel_coords},
    input::{
        Seat,
        pointer::{Focus, GrabStartData as PointerGrabStartData},
    },
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            Resource,
            protocol::{wl_seat, wl_surface::WlSurface},
        },
    },
    utils::{Rectangle, Serial},
    wayland::{
        compositor::{BufferAssignment, SurfaceAttributes, add_pre_commit_hook, with_states},
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
            XdgToplevelSurfaceData,
        },
    },
};

use crate::{
    Kaze,
    ventana::Ventana,
    grabs::{MoveSurfaceGrab, ResizeSurfaceGrab},
};

impl XdgShellHandler for Kaze {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        // Muchas apps "vacían" su ventana (quitan su imagen) justo antes de cerrarla.
        // Este gancho se ejecuta ANTES de aplicar cada cambio de la ventana: si viene
        // vacía, le hacemos la foto de despedida mientras todavía tiene imagen.
        add_pre_commit_hook::<Self, _>(surface.wl_surface(), |estado, _, superficie| {
            let se_vacia = with_states(superficie, |states| {
                matches!(
                    states.cached_state.get::<SurfaceAttributes>().pending().buffer,
                    Some(BufferAssignment::Removed)
                )
            });
            if se_vacia {
                estado.fotografiar_cierre(superficie);
            }
        });

        let window = Window::new_wayland_window(surface);
        self.space.map_element(window, (0, 0), false);
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        self.pedir_fotograma();
        // Si la app cierra la ventana sin vaciarla antes, la foto se hace aquí
        self.fotografiar_cierre(surface.wl_surface());
        self.olvidar_minimizada(surface.wl_surface());
        let ventana = self.space.elements().find(|v| v.toplevel() == Some(&surface)).cloned();
        if let Some(ventana) = ventana {
            self.recordar_ventana(&ventana);
            self.space.unmap_elem(&ventana);
            self.antes_completa.retain(|(v, _)| v != &ventana);
            self.atajos.antes.retain(|(v, _)| v != &ventana);
            self.olvidar_barra(&ventana);
        }
        // El teclado pasa a la ventana que queda arriba
        let siguiente = self.space.elements().rev().find(|v| !v.es_suelta()).cloned();
        if let Some(siguiente) = siguiente {
            self.enfocar(&siguiente);
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        self.unconstrain_popup(&surface);
        let _ = self.popups.track_popup(PopupKind::Xdg(surface));
    }

    fn reposition_request(&mut self, surface: PopupSurface, positioner: PositionerState, token: u32) {
        surface.with_pending_state(|state| {
            let geometry = positioner.get_geometry();
            state.geometry = geometry;
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }

    fn move_request(&mut self, surface: ToplevelSurface, seat: wl_seat::WlSeat, serial: Serial) {
        let seat = Seat::from_resource(&seat).unwrap();

        let wl_surface = surface.wl_surface();

        if let Some(start_data) = check_grab(&seat, wl_surface, serial) {
            let pointer = seat.get_pointer().unwrap();

            let Some(window) = self.ventana_de(wl_surface) else { return };
            let Some(initial_window_location) = self.space.element_location(&window) else { return };

            self.empezar_arrastre(&window);
            let grab = MoveSurfaceGrab {
                start_data,
                window,
                initial_window_location,
                desencajada: false,
            };

            pointer.set_grab(self, grab, serial, Focus::Clear);
        }
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        seat: wl_seat::WlSeat,
        serial: Serial,
        edges: xdg_toplevel::ResizeEdge,
    ) {
        let seat = Seat::from_resource(&seat).unwrap();

        let wl_surface = surface.wl_surface();

        if let Some(start_data) = check_grab(&seat, wl_surface, serial) {
            let pointer = seat.get_pointer().unwrap();

            let Some(window) = self.ventana_de(wl_surface) else { return };
            let Some(initial_window_location) = self.space.element_location(&window) else { return };
            let initial_window_size = window.geometry().size;

            surface.with_pending_state(|state| {
                state.states.set(xdg_toplevel::State::Resizing);
            });

            surface.send_pending_configure();

            let grab = ResizeSurfaceGrab::start(
                start_data,
                window,
                edges.into(),
                Rectangle::new(initial_window_location, initial_window_size),
            );

            pointer.set_grab(self, grab, serial, Focus::Clear);
        }
    }

    /// Botón de maximizar de la app (o doble clic en su barra de título).
    fn maximize_request(&mut self, surface: ToplevelSurface) {
        if let Some(ventana) = self.ventana_de(surface.wl_surface()) {
            self.colocar_ventana(&ventana, crate::atajos::Colocacion::Maximizada);
        } else {
            surface.send_configure();
        }
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        if let Some(ventana) = self.ventana_de(surface.wl_surface())
            && self.restaurar_ventana(&ventana)
        {
            return;
        }
        surface.send_configure();
    }

    /// La app pide pantalla completa (juegos, vídeos, F11 en el navegador…).
    fn fullscreen_request(&mut self, surface: ToplevelSurface, _salida: Option<smithay::reexports::wayland_server::protocol::wl_output::WlOutput>) {
        match self.ventana_de(surface.wl_surface()) {
            Some(ventana) => self.pantalla_completa(&ventana, true),
            None => {
                surface.send_configure();
            }
        }
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        match self.ventana_de(surface.wl_surface()) {
            Some(ventana) => self.pantalla_completa(&ventana, false),
            None => {
                surface.send_configure();
            }
        }
    }

    /// Botón de minimizar de la app.
    fn minimize_request(&mut self, surface: ToplevelSurface) {
        if let Some(ventana) = self.ventana_de(surface.wl_surface()) {
            self.minimizar(&ventana);
        }
    }

    /// Menús de las apps (click derecho, desplegables): mientras están abiertos, el ratón
    /// y el teclado son suyos, y un clic fuera los cierra (como en Windows).
    fn grab(&mut self, surface: PopupSurface, seat: wl_seat::WlSeat, serial: Serial) {
        use smithay::desktop::{PopupKeyboardGrab, PopupPointerGrab, PopupUngrabStrategy};
        let Some(seat) = Seat::<Kaze>::from_resource(&seat) else { return };
        let menu = PopupKind::Xdg(surface);
        let Ok(raiz) = find_popup_root_surface(&menu) else { return };
        let Ok(mut agarre) = self.popups.grab_popup(raiz.into(), menu, &seat, serial) else { return };

        if let Some(teclado) = seat.get_keyboard() {
            if teclado.is_grabbed()
                && !(teclado.has_grab(serial) || teclado.has_grab(agarre.previous_serial().unwrap_or(serial)))
            {
                agarre.ungrab(PopupUngrabStrategy::All);
                return;
            }
            teclado.set_focus(self, agarre.current_grab(), serial);
            teclado.set_grab(self, PopupKeyboardGrab::new(&agarre), serial);
        }
        if let Some(puntero) = seat.get_pointer() {
            if puntero.is_grabbed()
                && !(puntero.has_grab(serial)
                    || puntero.has_grab(agarre.previous_serial().unwrap_or_else(|| agarre.serial())))
            {
                agarre.ungrab(PopupUngrabStrategy::All);
                return;
            }
            puntero.set_grab(self, PopupPointerGrab::new(&agarre), serial, Focus::Keep);
        }
    }
}

impl Kaze {
    fn ventana_de(&self, superficie: &WlSurface) -> Option<Window> {
        self.space.elements().find(|v| v.es(superficie)).cloned()
    }
}

fn check_grab(
    seat: &Seat<Kaze>,
    surface: &WlSurface,
    serial: Serial,
) -> Option<PointerGrabStartData<Kaze>> {
    let pointer = seat.get_pointer()?;

    // Check that this surface has a click grab.
    if !pointer.has_grab(serial) {
        return None;
    }

    let start_data = pointer.grab_start_data()?;

    let (focus, _) = start_data.focus.as_ref()?;
    // If the focus was for a different surface, ignore the request.
    if !focus.id().same_client_as(&surface.id()) {
        return None;
    }

    Some(start_data)
}

/// Should be called on `WlSurface::commit`
pub fn handle_commit(popups: &mut PopupManager, space: &Space<Window>, surface: &WlSurface) {
    // Handle toplevel commits.
    if let Some(window) = space
        .elements()
        .find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == surface))
        .cloned()
    {
        let initial_configure_sent = with_states(surface, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .unwrap()
                .lock()
                .unwrap()
                .initial_configure_sent
        });

        if !initial_configure_sent {
            window.toplevel().unwrap().send_configure();
        }
    }

    // Handle popup commits.
    popups.commit(surface);
    if let Some(popup) = popups.find_popup(surface) {
        match popup {
            PopupKind::Xdg(ref xdg) => {
                if !xdg.is_initial_configure_sent() {
                    // NOTE: This should never fail as the initial configure is always
                    // allowed.
                    xdg.send_configure().expect("initial configure failed");
                }
            }
            PopupKind::InputMethod(ref _input_method) => {}
        }
    }
}

impl Kaze {
    pub fn unconstrain_popup(&self, popup: &PopupSurface) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else {
            return;
        };
        let Some(window) = self.space.elements().find(|w| w.es(&root)) else {
            // No es de una ventana: ¿de una capa (la barra, el centro de control…)?
            self.unconstrain_popup_capa(popup, &root);
            return;
        };

        let window_geo = self.space.element_geometry(window).unwrap();
        // Dentro de la pantalla donde está la ventana (su centro)
        let centro = window_geo.loc + smithay::utils::Point::from((window_geo.size.w / 2, window_geo.size.h / 2));
        let Some(output_geo) = self.salida_en(centro.to_f64()).and_then(|s| self.space.output_geometry(&s)) else {
            return;
        };

        // The target geometry for the positioner should be relative to its parent's geometry, so
        // we will compute that here.
        let mut target = output_geo;
        target.loc -= get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
        target.loc -= window_geo.loc;

        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }

    /// Un globo de una capa (el texto de ayuda de la barra, un desplegable…): que no
    /// se salga de la pantalla (si no cabe debajo de la barra, sale encima).
    fn unconstrain_popup_capa(&self, popup: &PopupSurface, raiz: &WlSurface) {
        for salida in self.space.outputs() {
            let mapa = smithay::desktop::layer_map_for_output(salida);
            let Some(capa) = mapa.layers().find(|c| c.wl_surface() == raiz) else { continue };
            let (Some(geometria), Some(pantalla)) = (mapa.layer_geometry(capa), self.space.output_geometry(salida)) else {
                continue;
            };
            let mut objetivo = smithay::utils::Rectangle::from_size(pantalla.size);
            objetivo.loc -= geometria.loc;
            objetivo.loc -= get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
            popup.with_pending_state(|estado| {
                estado.geometry = estado.positioner.get_unconstrained_geometry(objetivo);
            });
            return;
        }
    }
}

// Barras de título: las apps que lo saben pedir (protocolo xdg-decoration) se las
// dejan a Kaze, así todas se ven iguales (ver decoracion.rs).

use smithay::{
    reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as ModoBarra,
    wayland::shell::xdg::decoration::XdgDecorationHandler,
};

/// Apps que dibujan su propia barra con pestañas: si piden la suya, se la dejamos
/// (como en Windows, donde Chrome o VS Code dibujan su barra).
const CON_BARRA_PROPIA: &[&str] = &["chrome", "chromium", "brave", "edge", "vivaldi", "opera", "code", "codium", "firefox", "zen"];

fn app_de(toplevel: &ToplevelSurface) -> String {
    smithay::wayland::compositor::with_states(toplevel.wl_surface(), |estados| {
        estados
            .data_map
            .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
            .and_then(|d| d.lock().ok().and_then(|d| d.app_id.clone()))
            .unwrap_or_default()
            .to_lowercase()
    })
}

fn poner_modo(toplevel: &ToplevelSurface, modo: ModoBarra) {
    toplevel.with_pending_state(|estado| estado.decoration_mode = Some(modo));
    if toplevel.is_initial_configure_sent() {
        toplevel.send_pending_configure();
    }
}

impl XdgDecorationHandler for Kaze {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        // De serie, la barra la pone Kaze
        poner_modo(&toplevel, ModoBarra::ServerSide);
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, modo: ModoBarra) {
        let app = app_de(&toplevel);
        let modo = if modo == ModoBarra::ClientSide && CON_BARRA_PROPIA.iter().any(|a| app.contains(a)) {
            ModoBarra::ClientSide
        } else {
            ModoBarra::ServerSide
        };
        poner_modo(&toplevel, modo);
        self.pedir_fotograma();
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        poner_modo(&toplevel, ModoBarra::ServerSide);
        self.pedir_fotograma();
    }

    fn decoration_destroyed(&mut self, toplevel: ToplevelSurface) {
        // La app vuelve a dibujar su barra
        toplevel.with_pending_state(|estado| estado.decoration_mode = Some(ModoBarra::ClientSide));
        self.pedir_fotograma();
    }
}
