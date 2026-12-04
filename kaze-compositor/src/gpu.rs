//! Las apps comparten su imagen con Kaze directamente en la tarjeta gráfica (dmabuf),
//! sin copiarla a memoria normal: así los juegos, Chrome o los vídeos van fluidos.
//! Aquí también está el escalado fraccionado (125 %, 150 %…) para que las apps pinten
//! a la resolución justa.

use smithay::{
    backend::{
        allocator::dmabuf::Dmabuf,
        egl::EGLDevice,
        renderer::{ImportDma, gles::GlesRenderer},
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::{
        compositor::{get_parent, with_states, with_surface_tree_downward, TraversalAction},
        dmabuf::{DmabufFeedbackBuilder, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
        fractional_scale::{FractionalScaleHandler, with_fractional_scale},
    },
};

use crate::Kaze;

impl Kaze {
    /// La GPU con la que pinta Kaze ahora mismo (en una ventana o en la sesión real).
    pub fn renderer(&mut self) -> Option<&mut GlesRenderer> {
        if let Some(backend) = self.backend.as_mut() {
            return Some(backend.renderer());
        }
        self.sesion.as_mut().map(|sesion| sesion.renderer())
    }

    /// Anuncia a las apps que pueden darnos sus imágenes en la GPU.
    pub fn iniciar_dmabuf(&mut self) {
        let dh = self.display_handle.clone();
        let Some(renderer) = self.renderer() else { return };
        let formatos = renderer.dmabuf_formats();
        let nodo = EGLDevice::device_for_display(renderer.egl_context().display())
            .ok()
            .and_then(|dispositivo| dispositivo.try_get_render_node().ok().flatten());
        let mut estado = DmabufState::new();
        // Con el nodo de la GPU damos la versión moderna (la que necesitan Mesa y Vulkan);
        // sin él, la antigua
        let global = match nodo.and_then(|nodo| DmabufFeedbackBuilder::new(nodo.dev_id(), formatos.clone()).build().ok()) {
            Some(feedback) => estado.create_global_with_default_feedback::<Kaze>(&dh, &feedback),
            None => estado.create_global::<Kaze>(&dh, formatos),
        };
        self.dmabuf = Some((estado, global));
    }

    /// Le dice a cada app a qué escala pintar (la de la pantalla donde está).
    pub fn actualizar_escalas(&self) {
        let poner = |superficie: &WlSurface, escala: f64| {
            with_surface_tree_downward(
                superficie,
                (),
                |_, _, _| TraversalAction::DoChildren(()),
                |_, estados, _| {
                    with_fractional_scale(estados, |fraccion| fraccion.set_preferred_scale(escala));
                },
                |_, _, _| true,
            );
        };
        for ventana in self.space.elements() {
            let salida = self.space.outputs_for_element(ventana).into_iter().next().or_else(|| self.space.outputs().next().cloned());
            if let (Some(salida), Some(superficie)) = (salida, crate::ventana::Ventana::superficie(ventana)) {
                poner(&superficie, salida.current_scale().fractional_scale());
            }
        }
        for salida in self.space.outputs() {
            let escala = salida.current_scale().fractional_scale();
            for capa in smithay::desktop::layer_map_for_output(salida).layers() {
                poner(capa.wl_surface(), escala);
            }
        }
    }

    /// Dice a las ventanas de una pantalla en qué formato conviene que manden su
    /// imagen: a la que puede ir directa al monitor (un juego a pantalla
    /// completa), en uno que el monitor admita; a las demás, en los de siempre.
    pub fn pedir_formatos(
        &self,
        salida: &smithay::output::Output,
        estados: &smithay::backend::renderer::element::RenderElementStates,
        normales: &smithay::wayland::dmabuf::DmabufFeedback,
        directos: &smithay::wayland::dmabuf::DmabufFeedback,
    ) {
        use smithay::backend::renderer::element::utils::select_dmabuf_feedback;
        let completa = self.completa_arriba(salida);
        for ventana in self.space.elements() {
            if !self.space.outputs_for_element(ventana).contains(salida) {
                continue;
            }
            let es_la_completa = completa.as_ref() == Some(ventana);
            ventana.send_dmabuf_feedback(
                salida,
                |_, _| Some(salida.clone()),
                |superficie, _| {
                    if es_la_completa {
                        select_dmabuf_feedback(superficie, estados, normales, directos)
                    } else {
                        normales
                    }
                },
            );
        }
    }
}

impl DmabufHandler for Kaze {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf.as_mut().expect("dmabuf sin iniciar").0
    }

    fn dmabuf_imported(&mut self, _global: &DmabufGlobal, dmabuf: Dmabuf, notifier: ImportNotifier) {
        let importado = self.renderer().is_some_and(|r| r.import_dmabuf(&dmabuf, None).is_ok());
        if importado {
            let _ = notifier.successful::<Kaze>();
        } else {
            notifier.failed();
        }
    }
}

impl FractionalScaleHandler for Kaze {
    fn new_fractional_scale(&mut self, superficie: WlSurface) {
        // La escala de la pantalla donde está su ventana (o la principal)
        let mut raiz = superficie.clone();
        while let Some(padre) = get_parent(&raiz) {
            raiz = padre;
        }
        let salida = self
            .space
            .elements()
            .find(|v| crate::ventana::Ventana::es(*v, &raiz))
            .and_then(|v| self.space.outputs_for_element(v).into_iter().next())
            .or_else(|| self.space.outputs().next().cloned());
        if let Some(salida) = salida {
            let escala = salida.current_scale().fractional_scale();
            with_states(&superficie, |estados| {
                with_fractional_scale(estados, |fraccion| fraccion.set_preferred_scale(escala));
            });
        }
    }
}
