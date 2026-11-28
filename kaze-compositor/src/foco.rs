//! Quién tiene el teclado.
//!
//! Casi siempre es una superficie Wayland (una ventana, un menú, la barra…), pero las
//! apps antiguas de X11 (las que van por XWayland: Steam, juegos, Wine…) necesitan algo
//! más: además de recibir las teclas, su servidor X tiene que saber que esa ventana es
//! la activa. Por eso el foco es "una superficie" o "una ventana X11".

use std::borrow::Cow;

use smithay::{
    backend::input::KeyState,
    desktop::PopupKind,
    input::{
        Seat,
        keyboard::{KeyboardTarget, KeysymHandle, ModifiersState},
    },
    reexports::wayland_server::{backend::ObjectId, protocol::wl_surface::WlSurface},
    utils::{IsAlive, Serial},
    wayland::seat::WaylandFocus,
    xwayland::X11Surface,
};

use crate::Kaze;

#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum Foco {
    /// Una app Wayland, un menú o una barra
    Superficie(WlSurface),
    /// Una ventana de X11 (por XWayland)
    X11(X11Surface),
}

impl Foco {
    /// La superficie Wayland que hay detrás (en X11, cuando ya está asociada).
    pub fn superficie(&self) -> Option<WlSurface> {
        match self {
            Foco::Superficie(s) => Some(s.clone()),
            Foco::X11(x) => x.wl_surface(),
        }
    }

    /// ¿Es esta superficie?
    pub fn es(&self, superficie: &WlSurface) -> bool {
        self.superficie().as_ref() == Some(superficie)
    }
}

impl From<WlSurface> for Foco {
    fn from(superficie: WlSurface) -> Self {
        Foco::Superficie(superficie)
    }
}

impl From<PopupKind> for Foco {
    fn from(menu: PopupKind) -> Self {
        Foco::Superficie(menu.wl_surface().clone())
    }
}

/// Los menús de las apps (que solo existen en Wayland) piden convertir el foco en superficie.
impl From<Foco> for WlSurface {
    fn from(foco: Foco) -> Self {
        match foco {
            Foco::Superficie(s) => s,
            Foco::X11(x) => x
                .wl_surface()
                .expect("una ventana X11 con foco siempre tiene su superficie Wayland"),
        }
    }
}

impl IsAlive for Foco {
    fn alive(&self) -> bool {
        match self {
            Foco::Superficie(s) => s.alive(),
            Foco::X11(x) => x.alive(),
        }
    }
}

impl WaylandFocus for Foco {
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        match self {
            Foco::Superficie(s) => Some(Cow::Borrowed(s)),
            Foco::X11(x) => x.wl_surface().map(Cow::Owned),
        }
    }

    fn same_client_as(&self, object_id: &ObjectId) -> bool {
        match self {
            Foco::Superficie(s) => s.same_client_as(object_id),
            Foco::X11(x) => x.same_client_as(object_id),
        }
    }
}

impl KeyboardTarget<Kaze> for Foco {
    fn enter(&self, seat: &Seat<Kaze>, data: &mut Kaze, keys: Vec<KeysymHandle<'_>>, serial: Serial) {
        match self {
            Foco::Superficie(s) => KeyboardTarget::enter(s, seat, data, keys, serial),
            Foco::X11(x) => KeyboardTarget::enter(x, seat, data, keys, serial),
        }
    }

    fn leave(&self, seat: &Seat<Kaze>, data: &mut Kaze, serial: Serial) {
        match self {
            Foco::Superficie(s) => KeyboardTarget::leave(s, seat, data, serial),
            Foco::X11(x) => KeyboardTarget::leave(x, seat, data, serial),
        }
    }

    fn key(
        &self,
        seat: &Seat<Kaze>,
        data: &mut Kaze,
        key: KeysymHandle<'_>,
        state: KeyState,
        serial: Serial,
        time: smithay::backend::input::InputTime,
    ) {
        match self {
            Foco::Superficie(s) => KeyboardTarget::key(s, seat, data, key, state, serial, time),
            Foco::X11(x) => KeyboardTarget::key(x, seat, data, key, state, serial, time),
        }
    }

    fn modifiers(&self, seat: &Seat<Kaze>, data: &mut Kaze, modifiers: ModifiersState, serial: Serial) {
        match self {
            Foco::Superficie(s) => KeyboardTarget::modifiers(s, seat, data, modifiers, serial),
            Foco::X11(x) => KeyboardTarget::modifiers(x, seat, data, modifiers, serial),
        }
    }
}
