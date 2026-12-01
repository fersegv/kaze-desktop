use crate::{Kaze, grabs::resize_grab, state::ClientState};
use smithay::{
    backend::renderer::utils::on_commit_buffer_handler,
    reexports::wayland_server::{
        Client,
        protocol::{wl_buffer, wl_surface::WlSurface},
    },
    wayland::{
        buffer::BufferHandler,
        compositor::{
            CompositorClientState, CompositorHandler, CompositorState, get_parent, is_sync_subsurface,
        },
        shm::{ShmHandler, ShmState},
    },
};

use super::xdg_shell;

impl CompositorHandler for Kaze {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        // XWayland es un cliente especial con sus propios datos
        if let Some(xwayland) = client.get_data::<smithay::xwayland::XWaylandClientData>() {
            return &xwayland.compositor_state;
        }
        &client.get_data::<ClientState>().unwrap().compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(window) = self
                .space
                .elements()
                .find(|w| crate::ventana::Ventana::es(*w, &root))
            {
                window.on_commit();
            }
        };

        self.preparar_primera_vez(surface);
        xdg_shell::handle_commit(&mut self.popups, &self.space, surface);
        resize_grab::handle_commit(&mut self.space, surface);
        self.commit_capa(surface);
        // Algo ha cambiado en pantalla: hay que pintar
        self.pedir_fotograma();
    }
}

impl BufferHandler for Kaze {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for Kaze {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl Kaze {
    /// Justo antes de decirle a una ventana nueva qué tamaño tener: si recordamos
    /// esa app, el de la última vez (o maximizada, si la dejaste así).
    fn preparar_primera_vez(&mut self, superficie: &WlSurface) {
        let Some(ventana) = self
            .space
            .elements()
            .find(|v| v.toplevel().is_some_and(|t| t.wl_surface() == superficie))
            .cloned()
        else {
            return;
        };
        let Some(toplevel) = ventana.toplevel() else { return };
        if toplevel.is_initial_configure_sent() {
            return;
        }
        // La app ya ha pedido salir maximizada o a pantalla completa
        let colocada = self.atajos.antes.iter().any(|(v, _)| v == &ventana)
            || self.antes_completa.iter().any(|(v, _)| v == &ventana);
        if colocada {
            return;
        }
        let Some(recuerdo) = crate::memoria::clave_de(&ventana).and_then(|clave| self.memoria.de(&clave)) else {
            return;
        };
        if recuerdo.maximizada {
            self.colocar_ventana(&ventana, crate::atajos::Colocacion::Maximizada);
            return;
        }
        let raton = self.seat.get_pointer().map(|p| p.current_location()).unwrap_or_default();
        let mut tamano = recuerdo.zona().size;
        if let Some(libre) = self.zona_libre_en(raton) {
            tamano.w = tamano.w.min(libre.size.w);
            tamano.h = tamano.h.min(libre.size.h);
        }
        toplevel.with_pending_state(|estado| estado.size = Some(tamano));
    }
}
