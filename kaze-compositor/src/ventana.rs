//! Lo que Kaze sabe hacer con cualquier ventana, sea de una app Wayland o de una
//! app antigua de X11 (por XWayland). Así el resto del código no tiene que preguntar
//! cada vez "¿de qué tipo es?".

use smithay::{
    desktop::Window,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel, wayland_server::protocol::wl_surface::WlSurface,
    },
    utils::{Logical, Rectangle},
    wayland::{
        compositor::with_states,
        shell::xdg::{SurfaceCachedState, XdgToplevelSurfaceData},
    },
};

use smithay::wayland::seat::WaylandFocus;

use crate::atajos::Colocacion;
use crate::foco::Foco;

pub trait Ventana {
    /// Su superficie Wayland (en X11, cuando ya está asociada).
    fn superficie(&self) -> Option<WlSurface>;
    /// ¿Es la ventana de esta superficie?
    fn es(&self, superficie: &WlSurface) -> bool;
    /// Lo que recibe el teclado cuando esta ventana está activa.
    fn foco(&self) -> Option<Foco>;
    /// Ventanas sueltas de X11 (menús, desplegables, avisos): las coloca la propia app
    /// y no son ventanas "de verdad" (ni barra de tareas, ni Alt+Tab, ni animaciones).
    fn es_suelta(&self) -> bool;
    /// ¿Sale en la barra de tareas y en Alt+Tab? (no: menús, avisos, ventanas
    /// auxiliares invisibles de algunos programas X11…)
    fn en_barra(&self) -> bool;
    /// ¿Es una ventana de X11?
    fn es_x11(&self) -> bool;
    /// Pide a la app que se cierre (puede preguntar "¿guardar cambios?").
    fn cerrar(&self);
    /// Título y nombre de la app (para la barra de tareas).
    fn titulo_y_app(&self) -> (String, String);
    /// Le pide un tamaño (y en X11 también la posición, que es parte de su geometría).
    fn pedir_zona(&self, zona: Rectangle<i32, Logical>, maximizada: bool);
    /// Como `pedir_zona`, diciéndole a la app si queda maximizada o pegada a un lado.
    fn pedir_encaje(&self, zona: Rectangle<i32, Logical>, colocacion: Colocacion);
    /// Manda a la app los cambios pendientes (activa, tamaño…). En X11 no hace falta.
    fn enviar_pendiente(&self);
    /// ¿Está a pantalla completa?
    fn a_pantalla_completa(&self) -> bool;
    /// ¿Es de un tamaño que no se puede cambiar? (pantallas de carga, avisos,
    /// ventanitas de progreso): ni se maximiza ni se recuerda cómo estaba.
    fn de_tamano_fijo(&self) -> bool;
}

impl Ventana for Window {
    fn superficie(&self) -> Option<WlSurface> {
        self.wl_surface().map(|s| s.into_owned())
    }

    fn es(&self, superficie: &WlSurface) -> bool {
        self.wl_surface().as_deref() == Some(superficie)
    }

    fn foco(&self) -> Option<Foco> {
        if let Some(x11) = self.x11_surface() {
            return Some(Foco::X11(x11.clone()));
        }
        self.toplevel().map(|t| Foco::Superficie(t.wl_surface().clone()))
    }

    fn es_suelta(&self) -> bool {
        self.x11_surface().is_some_and(|x| x.is_override_redirect())
    }

    fn es_x11(&self) -> bool {
        self.x11_surface().is_some()
    }

    fn en_barra(&self) -> bool {
        if self.es_suelta() {
            return false;
        }
        let (titulo, app) = self.titulo_y_app();
        if let Some(x11) = self.x11_surface() {
            use smithay::xwayland::xwm::WmWindowType as Tipo;
            let auxiliar = matches!(
                x11.window_type(),
                Some(
                    Tipo::Toolbar
                        | Tipo::Splash
                        | Tipo::Menu
                        | Tipo::DropdownMenu
                        | Tipo::PopupMenu
                        | Tipo::Tooltip
                        | Tipo::Notification
                        | Tipo::Combo
                        | Tipo::Dnd
                        | Tipo::Desktop
                        | Tipo::Dock
                )
            );
            let geometria = x11.geometry();
            // Ventanas de 1×1 o sin nombre ni clase: ayudantes invisibles (VirtualBox, Wine…)
            // (o que no pintan nada: ventanas solo para recibir eventos)
            let invisible = geometria.size.w <= 2
                || geometria.size.h <= 2
                || (titulo.is_empty() && app.is_empty())
                || x11.wl_surface().is_none();
            return !(auxiliar || invisible || x11.is_skip_taskbar() || x11.is_transient_for().is_some());
        }
        !(titulo.is_empty() && app.is_empty())
    }

    fn cerrar(&self) {
        if let Some(toplevel) = self.toplevel() {
            toplevel.send_close();
        } else if let Some(x11) = self.x11_surface() {
            let _ = x11.close();
        }
    }

    fn titulo_y_app(&self) -> (String, String) {
        if let Some(x11) = self.x11_surface() {
            // En X11 el "nombre de la app" es su clase (ej. "steam", "Wine")
            return (x11.title(), x11.class());
        }
        let Some(toplevel) = self.toplevel() else { return Default::default() };
        with_states(toplevel.wl_surface(), |estados| {
            estados
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|d| d.lock().ok())
                .map(|d| (d.title.clone().unwrap_or_default(), d.app_id.clone().unwrap_or_default()))
                .unwrap_or_default()
        })
    }

    fn pedir_zona(&self, zona: Rectangle<i32, Logical>, maximizada: bool) {
        use xdg_toplevel::State;
        if let Some(toplevel) = self.toplevel() {
            toplevel.with_pending_state(|estado| {
                estado.size = Some(zona.size);
                for borde in [State::TiledLeft, State::TiledRight, State::TiledTop, State::TiledBottom] {
                    estado.states.unset(borde);
                }
                if maximizada {
                    estado.states.set(State::Maximized);
                } else {
                    estado.states.unset(State::Maximized);
                }
            });
            toplevel.send_configure();
        } else if let Some(x11) = self.x11_surface() {
            let _ = x11.set_maximized(maximizada);
            let _ = x11.configure(zona);
        }
    }

    fn pedir_encaje(&self, zona: Rectangle<i32, Logical>, colocacion: Colocacion) {
        use xdg_toplevel::State;
        if colocacion == Colocacion::Maximizada {
            return self.pedir_zona(zona, true);
        }
        let Some(toplevel) = self.toplevel() else { return self.pedir_zona(zona, false) };
        // Pegada a un lado: la app quita la sombra y las esquinas redondas de los
        // bordes que tocan la pantalla
        let suelto = if colocacion == Colocacion::Izquierda { State::TiledRight } else { State::TiledLeft };
        toplevel.with_pending_state(|estado| {
            estado.size = Some(zona.size);
            estado.states.unset(State::Maximized);
            for borde in [State::TiledLeft, State::TiledRight, State::TiledTop, State::TiledBottom] {
                if borde == suelto {
                    estado.states.unset(borde);
                } else {
                    estado.states.set(borde);
                }
            }
        });
        toplevel.send_configure();
    }

    fn enviar_pendiente(&self) {
        if let Some(toplevel) = self.toplevel() {
            toplevel.send_pending_configure();
        }
    }

    fn de_tamano_fijo(&self) -> bool {
        if let Some(x11) = self.x11_surface() {
            return matches!((x11.min_size(), x11.max_size()), (Some(minimo), Some(maximo)) if minimo == maximo && minimo.w > 0 && minimo.h > 0);
        }
        self.toplevel().is_some_and(|t| {
            with_states(t.wl_surface(), |estados| {
                let mut guardado = estados.cached_state.get::<SurfaceCachedState>();
                let datos = guardado.current();
                datos.min_size == datos.max_size && datos.min_size.w > 0 && datos.min_size.h > 0
            })
        })
    }

    fn a_pantalla_completa(&self) -> bool {
        if let Some(x11) = self.x11_surface() {
            return x11.is_fullscreen();
        }
        self.toplevel().is_some_and(|t| {
            t.with_committed_state(|estado| {
                estado.is_some_and(|e| e.states.contains(xdg_toplevel::State::Fullscreen))
            })
        })
    }
}
