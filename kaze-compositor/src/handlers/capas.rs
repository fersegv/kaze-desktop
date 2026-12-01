//! Capas (protocolo "layer-shell"): barras, menús y fondos que no son ventanas normales.
//! Es lo que usa kaze-shell para pegar la barra de tareas abajo y reservarle su sitio.

use crate::ventana::Ventana;
use smithay::{
    desktop::{LayerSurface, WindowSurfaceType, layer_map_for_output},
    output::Output,
    reexports::wayland_server::protocol::{wl_output::WlOutput, wl_surface::WlSurface},
    wayland::{
        compositor::with_states,
        shell::wlr_layer::{
            KeyboardInteractivity, Layer, LayerSurface as SuperficieCapa, LayerSurfaceData, WlrLayerShellHandler,
            WlrLayerShellState,
        },
    },
};

use crate::Kaze;

/// La capa donde se elige el trozo de una captura de pantalla.
const CAPA_RECORTE: &str = "kaze-recorte";

impl WlrLayerShellHandler for Kaze {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.capas_state
    }

    fn new_layer_surface(&mut self, superficie: SuperficieCapa, salida: Option<WlOutput>, _capa: Layer, nombre: String) {
        // Sin pedir pantalla: a la principal (la barra, el menú, el escritorio…). El
        // recorte de capturas sale en la pantalla que se acaba de fotografiar.
        let pedida = salida.as_ref().and_then(Output::from_resource);
        let elegida = match &pedida {
            Some(pedida) => Some(pedida.clone()),
            None if nombre == CAPA_RECORTE => self.captura_en.clone().filter(|s| self.space.outputs().any(|o| o == s)),
            None => None,
        };
        let Some(salida) = elegida.or_else(|| self.principal()) else { return };
        if pedida.is_none() && nombre != CAPA_RECORTE {
            self.capas_libres.push(superficie.wl_surface().clone());
        }
        let mut mapa = layer_map_for_output(&salida);
        if let Err(error) = mapa.map_layer(&LayerSurface::new(superficie, nombre)) {
            eprintln!("Kaze: no se pudo colocar la capa: {error:?}");
        }
    }

    /// Un globo (el texto de ayuda al pasar el ratón, un desplegable…) de una capa,
    /// por ejemplo de la barra de tareas: que no se salga de la pantalla (si no
    /// cabe debajo de la barra, sale encima).
    fn new_popup(&mut self, _padre: SuperficieCapa, popup: smithay::wayland::shell::xdg::PopupSurface) {
        // Ya tiene padre: ahora sí se puede colocar dentro de la pantalla
        self.unconstrain_popup(&popup);
    }

    fn layer_destroyed(&mut self, superficie: SuperficieCapa) {
        self.pedir_fotograma();
        // Si el menú tenía el teclado, vuelve a la ventana de arriba
        self.devolver_teclado_si_lo_tiene(superficie.wl_surface());
        self.capas_libres.retain(|s| s != superficie.wl_surface());

        for salida in self.space.outputs() {
            let mut mapa = layer_map_for_output(salida);
            let capa = mapa.layers().find(|c| c.layer_surface() == &superficie).cloned();
            if let Some(capa) = capa {
                mapa.unmap_layer(&capa);
            }
        }
    }
}

/// Si a esta capa le hemos dado el teclado (para no dárselo dos veces, y para
/// devolverlo a las ventanas cuando se esconda).
struct TecladoDado(std::cell::Cell<bool>);

impl Kaze {
    /// Cuando una capa cambia: recolocamos todo y, la primera vez, le decimos su tamaño.
    /// Si es un menú que pide el teclado (como el menú inicio), se lo damos al aparecer.
    pub fn commit_capa(&mut self, superficie: &WlSurface) {
        let Some(salida) = self
            .space
            .outputs()
            .find(|salida| {
                layer_map_for_output(salida)
                    .layer_for_surface(superficie, WindowSurfaceType::TOPLEVEL)
                    .is_some()
            })
            .cloned()
        else {
            return;
        };
        let configurada = with_states(superficie, |estados| {
            estados
                .data_map
                .get::<LayerSurfaceData>()
                .map(|datos| datos.lock().unwrap().initial_configure_sent)
                .unwrap_or(true)
        });
        let quiere_teclado = {
            let mut mapa = layer_map_for_output(&salida);
            mapa.arrange();
            let capa = mapa.layer_for_surface(superficie, WindowSurfaceType::TOPLEVEL).cloned();
            if !configurada && let Some(capa) = &capa {
                capa.layer_surface().send_configure();
            }
            capa.map(|capa| {
                let estado = capa.cached_state();
                matches!(estado.layer, Layer::Top | Layer::Overlay)
                    && estado.keyboard_interactivity == KeyboardInteractivity::Exclusive
            })
            .unwrap_or(false)
        };

        let tiene_imagen = smithay::backend::renderer::utils::with_renderer_surface_state(superficie, |estado| {
            estado.buffer().is_some()
        })
        .unwrap_or(false);
        let dado = with_states(superficie, |estados| {
            estados.data_map.insert_if_missing(|| TecladoDado(std::cell::Cell::new(false)));
            estados.data_map.get::<TecladoDado>().map(|d| d.0.get()).unwrap_or(false)
        });
        // Con la pantalla bloqueada, solo la pantalla de bloqueo recibe el teclado
        if self.bloqueo.activo {
            if self.es_capa_bloqueo(superficie) && tiene_imagen {
                self.dar_teclado_al_bloqueo();
            }
            return;
        }
        if quiere_teclado && tiene_imagen && !dado {
            with_states(superficie, |estados| {
                if let Some(d) = estados.data_map.get::<TecladoDado>() {
                    d.0.set(true);
                }
            });
            if let Some(teclado) = self.seat.get_keyboard() {
                // Apuntamos quién lo tenía, para devolvérselo cuando el menú se cierre
                let anterior = teclado.current_focus().filter(|foco| !foco.es(superficie));
                if anterior.is_some() {
                    self.foco_previo = anterior;
                }
                teclado.set_focus(self, Some(superficie.clone().into()), smithay::utils::SERIAL_COUNTER.next_serial());
            }
        } else if !tiene_imagen && dado {
            // El menú se ha escondido: el teclado vuelve a las ventanas
            with_states(superficie, |estados| {
                if let Some(d) = estados.data_map.get::<TecladoDado>() {
                    d.0.set(false);
                }
            });
            self.devolver_teclado_si_lo_tiene(superficie);
        }
    }
}

impl Kaze {
    /// La barra de tareas, el menú, el escritorio… van en la pantalla principal:
    /// si esta cambia (se elige otra, se apaga, se desenchufa), se mudan a la nueva.
    pub fn recolocar_capas(&mut self) {
        let Some(principal) = self.principal() else { return };
        self.capas_libres.retain(smithay::utils::IsAlive::alive);
        let otras: Vec<Output> = self.space.outputs().filter(|s| **s != principal).cloned().collect();
        let mut mudadas = Vec::new();
        for salida in &otras {
            let mut mapa = layer_map_for_output(salida);
            let suyas: Vec<LayerSurface> =
                mapa.layers().filter(|c| self.capas_libres.contains(c.wl_surface())).cloned().collect();
            for capa in suyas {
                mapa.unmap_layer(&capa);
                mudadas.push(capa);
            }
        }
        if mudadas.is_empty() {
            return;
        }
        let mut mapa = layer_map_for_output(&principal);
        for capa in mudadas {
            if let Err(error) = mapa.map_layer(&capa) {
                eprintln!("Kaze: no se pudo mudar una capa de pantalla: {error:?}");
            }
        }
        mapa.arrange();
        drop(mapa);
        self.pedir_fotograma();
    }

    /// Si `superficie` tiene el teclado, se lo devolvemos a quien lo tenía antes
    /// (la ventana o el escritorio) o, si ya no existe, a la ventana de arriba.
    fn devolver_teclado_si_lo_tiene(&mut self, superficie: &WlSurface) {
        if self.bloqueo.activo {
            self.dar_teclado_al_bloqueo();
            return;
        }
        let previo = self.foco_previo.take();
        let Some(teclado) = self.seat.get_keyboard() else { return };
        if !teclado.current_focus().is_some_and(|f| f.es(superficie)) {
            return;
        }
        if let Some(previo) = previo.filter(|p| !p.es(superficie) && smithay::utils::IsAlive::alive(p)) {
            let ventana = self.space.elements().find(|v| v.foco().as_ref() == Some(&previo)).cloned();
            if let Some(ventana) = ventana {
                self.enfocar(&ventana);
                return;
            }
            let es_capa_visible = previo.superficie().is_some_and(|previa| {
                self.space.outputs().any(|salida| {
                    layer_map_for_output(salida)
                        .layer_for_surface(&previa, WindowSurfaceType::TOPLEVEL)
                        .is_some()
                })
            });
            if es_capa_visible {
                teclado.set_focus(self, Some(previo), smithay::utils::SERIAL_COUNTER.next_serial());
                return;
            }
        }
        let arriba = self.space.elements().rev().find(|v| !v.es_suelta()).cloned();
        match arriba {
            Some(ventana) => self.enfocar(&ventana),
            None => teclado.set_focus(self, None, smithay::utils::SERIAL_COUNTER.next_serial()),
        }
    }
}
