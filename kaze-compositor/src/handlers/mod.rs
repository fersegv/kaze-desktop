pub mod capas;
mod compositor;
mod xdg_shell;

use crate::Kaze;

//
// Wl Seat
//

use smithay::input::dnd::{DnDGrab, DndGrabHandler, GrabType, Source};
use smithay::input::pointer::{Focus, PointerHandle};
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::Serial;
use smithay::wayland::output::OutputHandler;
use smithay::wayland::pointer_constraints::{PointerConstraintsHandler, with_pointer_constraint};
use smithay::wayland::selection::SelectionHandler;
use smithay::wayland::selection::data_device::{
    DataDeviceHandler, DataDeviceState, WaylandDndGrabHandler, set_data_device_focus,
};

impl SeatHandler for Kaze {
    type KeyboardFocus = crate::foco::Foco;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Kaze> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _seat: &Seat<Self>, image: smithay::input::pointer::CursorImageStatus) {
        self.cambiar_cursor(image);
    }

    fn led_state_changed(&mut self, _seat: &Seat<Self>, luces: smithay::input::keyboard::LedState) {
        crate::sesion::luces_teclado(self, luces);
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&crate::foco::Foco>) {
        let dh = &self.display_handle;
        let client = focused.and_then(|f| f.superficie()).and_then(|s| dh.get_client(s.id()).ok());
        set_data_device_focus(dh, seat, client);
        if let Some(foco) = focused {
            self.apuntar_usada(foco);
        }
        // El ratón solo se lo queda la app que se está usando: al cambiar de
        // ventana (Alt+Tab, el menú inicio…) queda libre, y al volver, suyo otra vez
        let sigue = seat
            .get_pointer()
            .and_then(|puntero| puntero.current_focus())
            .is_some_and(|bajo_el_raton| self.es_de_quien_tiene_el_teclado(focused, &bajo_el_raton));
        if sigue {
            self.conceder_raton(focused);
        } else {
            self.soltar_raton();
        }
    }
}

impl PointerConstraintsHandler for Kaze {
    fn new_constraint(&mut self, superficie: &WlSurface, _puntero: &PointerHandle<Self>) {
        if let Some(ventana) = self.ventana_de_superficie(superficie) {
            ventana.user_data().insert_if_missing(|| crate::juegos::PideRaton);
        }
        self.activar_restriccion();
    }

    /// Con el ratón fijo, la app dice dónde pinta ella su puntero: ahí se deja
    /// el de verdad, para que al soltarlo no dé un salto.
    fn cursor_position_hint(
        &mut self,
        superficie: &WlSurface,
        puntero: &PointerHandle<Self>,
        donde: smithay::utils::Point<f64, smithay::utils::Logical>,
    ) {
        let fijo = with_pointer_constraint(superficie, puntero, |pedido| pedido.is_some_and(|p| p.is_active()));
        let origen = self
            .space
            .elements()
            .find(|ventana| crate::ventana::Ventana::es(*ventana, superficie))
            .and_then(|ventana| Some(self.space.element_location(ventana)? - ventana.geometry().loc));
        if fijo && let Some(origen) = origen {
            puntero.set_location(origen.to_f64() + donde);
            self.pedir_fotograma();
        }
    }
}

/// No hay tabletas de dibujo todavía, pero el protocolo de formas de puntero lo pide.
impl smithay::input::tablet::TabletSeatHandler for Kaze {
    type ToolFocus = WlSurface;
}

//
// Xdg Activation: una app pide que una ventana pase al frente
//

impl smithay::wayland::xdg_activation::XdgActivationHandler for Kaze {
    fn activation_state(&mut self) -> &mut smithay::wayland::xdg_activation::XdgActivationState {
        &mut self.activacion
    }

    fn request_activation(
        &mut self,
        token: smithay::wayland::xdg_activation::XdgActivationToken,
        datos: smithay::wayland::xdg_activation::XdgActivationTokenData,
        superficie: WlSurface,
    ) {
        // Solo vale si la petición es reciente (que una app no se ponga delante
        // por su cuenta mucho después)
        let reciente = datos.timestamp.elapsed() < std::time::Duration::from_secs(10);
        self.activacion.remove_token(&token);
        if !reciente || self.bloqueo.activo {
            return;
        }
        if let Some(ventana) = self.ventana_de_superficie(&superficie) {
            self.activar(&ventana);
        }
    }
}

//
// Wl Data Device
//

impl SelectionHandler for Kaze {
    type SelectionUserData = crate::captura::Seleccion;

    /// Algo copiado en una app Wayland: se lo ofrecemos también a las apps X11
    fn new_selection(
        &mut self,
        tipo: smithay::wayland::selection::SelectionTarget,
        origen: Option<smithay::wayland::selection::SelectionSource>,
        _seat: Seat<Self>,
    ) {
        if let Some(xwm) = self.xwm.as_mut()
            && let Err(error) = xwm.new_selection(tipo, origen.map(|o| o.mime_types()))
        {
            eprintln!("Kaze: no se pudo pasar el portapapeles a X11: {error}");
        }
    }

    /// Una app Wayland pega algo que se copió en una app X11 (o una captura de Kaze)
    fn send_selection(
        &mut self,
        tipo: smithay::wayland::selection::SelectionTarget,
        formato: String,
        fd: std::os::fd::OwnedFd,
        _seat: Seat<Self>,
        datos: &crate::captura::Seleccion,
    ) {
        if let crate::captura::Seleccion::Imagen(bytes) = datos {
            crate::captura::enviar_bytes(bytes.clone(), fd);
            return;
        }
        if let Some(xwm) = self.xwm.as_mut()
            && let Err(error) = xwm.send_selection(tipo, formato, fd)
        {
            eprintln!("Kaze: no se pudo leer el portapapeles de X11: {error}");
        }
    }
}

impl DataDeviceHandler for Kaze {
    fn data_device_state(&mut self) -> &mut DataDeviceState {
        &mut self.data_device_state
    }
}

impl DndGrabHandler for Kaze {}
impl WaylandDndGrabHandler for Kaze {
    fn dnd_requested<S: Source>(
        &mut self,
        source: S,
        _icon: Option<WlSurface>,
        seat: Seat<Self>,
        serial: Serial,
        type_: GrabType,
    ) {
        match type_ {
            GrabType::Pointer => {
                let ptr = seat.get_pointer().unwrap();
                let start_data = ptr.grab_start_data().unwrap();

                // create a dnd grab to start the operation
                let grab = DnDGrab::new_pointer(&self.display_handle, start_data, source, seat);
                ptr.set_grab(self, grab, serial, Focus::Keep);
            }
            GrabType::Touch => {
                // kaze lacks touch handling
                source.cancel();
            }
        }
    }
}

//
// Wl Output & Xdg Output
//

impl OutputHandler for Kaze {}

smithay::delegate_dispatch2!(Kaze);
