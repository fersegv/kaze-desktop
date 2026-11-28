//! Capas (protocolo "layer-shell"): barras, menús y fondos que no son ventanas normales.
//! Es lo que usa kaze-shell para pegar la barra de tareas abajo y reservarle su sitio.

use smithay::{
    desktop::{LayerSurface, Space, Window, WindowSurfaceType, layer_map_for_output},
    output::Output,
    reexports::wayland_server::protocol::{wl_output::WlOutput, wl_surface::WlSurface},
    wayland::{
        compositor::with_states,
        shell::wlr_layer::{Layer, LayerSurface as SuperficieCapa, LayerSurfaceData, WlrLayerShellHandler, WlrLayerShellState},
    },
};

use crate::Kaze;

impl WlrLayerShellHandler for Kaze {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.capas_state
    }

    fn new_layer_surface(&mut self, superficie: SuperficieCapa, salida: Option<WlOutput>, _capa: Layer, nombre: String) {
        let Some(salida) = salida
            .as_ref()
            .and_then(Output::from_resource)
            .or_else(|| self.space.outputs().next().cloned())
        else {
            return;
        };
        let mut mapa = layer_map_for_output(&salida);
        if let Err(error) = mapa.map_layer(&LayerSurface::new(superficie, nombre)) {
            eprintln!("Kaze: no se pudo colocar la capa: {error:?}");
        }
    }

    fn layer_destroyed(&mut self, superficie: SuperficieCapa) {
        for salida in self.space.outputs() {
            let mut mapa = layer_map_for_output(salida);
            let capa = mapa.layers().find(|c| c.layer_surface() == &superficie).cloned();
            if let Some(capa) = capa {
                mapa.unmap_layer(&capa);
            }
        }
    }
}

/// Cuando una capa cambia: recolocamos todo y, la primera vez, le decimos su tamaño.
pub fn handle_commit(space: &Space<Window>, superficie: &WlSurface) {
    let Some(salida) = space.outputs().find(|salida| {
        layer_map_for_output(salida)
            .layer_for_surface(superficie, WindowSurfaceType::TOPLEVEL)
            .is_some()
    }) else {
        return;
    };
    let configurada = with_states(superficie, |estados| {
        estados
            .data_map
            .get::<LayerSurfaceData>()
            .map(|datos| datos.lock().unwrap().initial_configure_sent)
            .unwrap_or(true)
    });
    let mut mapa = layer_map_for_output(salida);
    mapa.arrange();
    if !configurada && let Some(capa) = mapa.layer_for_surface(superficie, WindowSurfaceType::TOPLEVEL) {
        capa.layer_surface().send_configure();
    }
}
