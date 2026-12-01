pub mod capas;
mod compositor;
mod xdg_shell;

use crate::Kaze;

//
// Wl Seat
//

use smithay::input::dnd::{DnDGrab, DndGrabHandler, GrabType, Source};
use smithay::input::pointer::Focus;
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::Serial;
use smithay::wayland::output::OutputHandler;
use smithay::wayland::pointer_constraints::PointerConstraintsHandler;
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
    }
}

impl PointerConstraintsHandler for Kaze {}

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
