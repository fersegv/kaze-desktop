use crate::{Kaze, grabs::resize_grab, state::ClientState};
use smithay::{
    backend::renderer::utils::on_commit_buffer_handler,
    reexports::{
        calloop::Interest,
        wayland_server::{
            Client, Resource,
            protocol::{wl_buffer, wl_surface::WlSurface},
        },
    },
    wayland::{
        buffer::BufferHandler,
        compositor::{
            BufferAssignment, CompositorClientState, CompositorHandler, CompositorState, SurfaceAttributes,
            add_blocker, add_pre_commit_hook, get_parent, is_sync_subsurface, with_states,
        },
        dmabuf::get_dmabuf,
        drm_syncobj::{DrmSyncobjCachedState, DrmSyncobjHandler, DrmSyncobjState},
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

    /// Las apps que pintan con la gráfica mandan su imagen antes de que la gráfica
    /// haya terminado de dibujarla. Cada imagen nueva se retiene hasta que está
    /// acabada; si no, se verían trozos a medias o de fotogramas viejos (parpadeos).
    /// Con los drivers de NVIDIA la app avisa de cuándo acaba con una señal propia
    /// (sincronización explícita); con los demás va en la propia imagen.
    fn new_surface(&mut self, surface: &WlSurface) {
        add_pre_commit_hook::<Self, _>(surface, |kaze, _dh, surface| {
            let mut senal = None;
            let imagen = with_states(surface, |datos| {
                senal.clone_from(&datos.cached_state.get::<DrmSyncobjCachedState>().pending().acquire_point);
                datos.cached_state.get::<SurfaceAttributes>().pending().buffer.as_ref().and_then(|asignada| {
                    match asignada {
                        BufferAssignment::NewBuffer(buffer) => get_dmabuf(buffer).cloned().ok(),
                        _ => None,
                    }
                })
            });
            let Some(imagen) = imagen else { return };
            let Some(cliente) = surface.client() else { return };
            if let Some(senal) = senal
                && let Ok((bloqueo, fuente)) = senal.generate_blocker()
            {
                let cliente = cliente.clone();
                let puesto = kaze.handle.insert_source(fuente, move |_, _, kaze| {
                    let dh = kaze.display_handle.clone();
                    kaze.client_compositor_state(&cliente).blocker_cleared(kaze, &dh);
                    Ok(())
                });
                if puesto.is_ok() {
                    add_blocker(surface, bloqueo);
                    return;
                }
            }
            if let Ok((bloqueo, fuente)) = imagen.generate_blocker(Interest::READ) {
                let puesto = kaze.handle.insert_source(fuente, move |_, _, kaze| {
                    let dh = kaze.display_handle.clone();
                    kaze.client_compositor_state(&cliente).blocker_cleared(kaze, &dh);
                    Ok(())
                });
                if puesto.is_ok() {
                    add_blocker(surface, bloqueo);
                }
            }
        });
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
        crate::sesion::imagen_nueva(self, surface);
    }
}

impl DrmSyncobjHandler for Kaze {
    fn drm_syncobj_state(&mut self) -> Option<&mut DrmSyncobjState> {
        self.sincronia.as_mut()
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
