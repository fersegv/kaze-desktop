//! Pantalla de bloqueo: el compositor es quien de verdad bloquea.
//!
//! Mientras está bloqueado, Kaze solo pinta el fondo y la capa de bloqueo de la
//! shell (la del reloj y la contraseña, `kaze-bloqueo`), y el teclado y el ratón solo
//! le llegan a ella: las ventanas no se ven ni reciben nada, y los atajos no
//! funcionan (salvo cambiar de terminal y Ctrl+Alt+Retroceso, que cierra la sesión).
//! Solo la shell lo quita, cuando la contraseña es correcta (`Orden::Desbloquear`).
//! Si la shell se cayera, la pantalla sigue bloqueada (solo se ve el fondo) y al
//! volver a arrancar se le pide otra vez que enseñe el bloqueo.
//!
//! También bloquea solo tras un rato sin tocar nada (si se elige en Configuración):
//! eso, con apagar la pantalla y suspender, está en `energia.rs`.

use std::time::Instant;

use smithay::{
    backend::renderer::{element::surface::WaylandSurfaceRenderElement, gles::GlesRenderer},
    desktop::{LayerSurface, layer_map_for_output},
    output::Output,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, SERIAL_COUNTER},
    wayland::idle_inhibit::IdleInhibitHandler,
};

use crate::{Kaze, render::KazeElemento, ventana::Ventana};

/// El nombre de la capa de la pantalla de bloqueo (lo pone kaze-shell).
pub const CAPA_BLOQUEO: &str = "kaze-bloqueo";

pub struct Bloqueo {
    pub activo: bool,
    /// Bloquear tras estos minutos sin usar el equipo (None: nunca)
    pub minutos: Option<u32>,
    pub ultima_actividad: Instant,
    /// Apps que han pedido que no se bloquee (vídeos, llamadas…)
    inhibidores: Vec<WlSurface>,
}

impl Default for Bloqueo {
    fn default() -> Self {
        Bloqueo {
            activo: false,
            minutos: None,
            ultima_actividad: Instant::now(),
            inhibidores: Vec::new(),
        }
    }
}

impl Kaze {
    /// Bloquea la pantalla (si no lo estaba) y avisa a la shell para que enseñe el bloqueo.
    pub fn bloquear(&mut self) {
        // En la Bienvenida (el primer arranque) y en la ISO en vivo no hay cuenta con
        // contraseña: no se bloquea (no habría forma de volver)
        if std::env::var_os("KAZE_BIENVENIDA").is_some() || std::env::var_os("KAZE_VIVO").is_some() {
            return;
        }
        if !self.bloqueo.activo {
            self.bloqueo.activo = true;
            // Nada a medias: ni el selector de Alt+Tab, ni ventanas cogidas con el ratón
            self.atajos.selector = None;
            if let Some(puntero) = self.seat.get_pointer() {
                let ahora = self.start_time.elapsed().as_millis() as u32;
                puntero.unset_grab(self, SERIAL_COUNTER.next_serial(), smithay::backend::input::InputTime::from_millis(ahora));
            }
            self.arrastre = None;
            self.dar_teclado_al_bloqueo();
            self.energia.bloqueado_en = Some(Instant::now());
        }
        self.enviar_evento(&kaze_ipc::Evento::Bloquear);
        self.pedir_fotograma();
    }

    /// Quita el bloqueo (solo lo pide la shell con la contraseña correcta).
    pub fn desbloquear(&mut self) {
        if !self.bloqueo.activo {
            return;
        }
        self.bloqueo.activo = false;
        self.bloqueo.ultima_actividad = Instant::now();
        self.energia.bloqueado_en = None;
        // El teclado vuelve a la ventana de arriba
        let arriba = self.space.elements().rev().find(|v| !v.es_suelta()).cloned();
        match arriba {
            Some(ventana) => self.enfocar(&ventana),
            None => {
                if let Some(teclado) = self.seat.get_keyboard() {
                    teclado.set_focus(self, None, SERIAL_COUNTER.next_serial());
                }
            }
        }
        self.pedir_fotograma();
    }

    /// La capa de la pantalla de bloqueo, si la shell ya la ha puesto.
    pub fn capa_bloqueo(&self) -> Option<LayerSurface> {
        self.space.outputs().find_map(|salida| {
            layer_map_for_output(salida)
                .layers()
                .find(|capa| capa.namespace() == CAPA_BLOQUEO)
                .cloned()
        })
    }

    pub fn es_capa_bloqueo(&self, superficie: &WlSurface) -> bool {
        self.capa_bloqueo().is_some_and(|capa| capa.wl_surface() == superficie)
    }

    /// Con la pantalla bloqueada, el teclado solo puede tenerlo la capa de bloqueo.
    pub fn dar_teclado_al_bloqueo(&mut self) {
        let Some(teclado) = self.seat.get_keyboard() else { return };
        let capa = self.capa_bloqueo().map(|c| c.wl_surface().clone());
        let ya_lo_tiene = match (&capa, teclado.current_focus()) {
            (Some(capa), Some(foco)) => foco.es(capa),
            (None, None) => true,
            _ => false,
        };
        if !ya_lo_tiene {
            teclado.set_focus(self, capa.map(Into::into), SERIAL_COUNTER.next_serial());
        }
    }

    /// Lo que se pinta con la pantalla bloqueada: la capa de bloqueo (y el fondo, que
    /// se añade después).
    pub fn elementos_bloqueo(&self, renderer: &mut GlesRenderer, salida: &Output, escala: f64) -> Vec<KazeElemento> {
        let mapa = layer_map_for_output(salida);
        let mut elementos = Vec::new();
        for capa in mapa.layers().filter(|c| c.namespace() == CAPA_BLOQUEO) {
            let Some(geometria) = mapa.layer_geometry(capa) else { continue };
            let donde = geometria.loc.to_physical_precise_round(escala);
            let partes: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                smithay::backend::renderer::element::AsRenderElements::render_elements(
                    capa,
                    renderer,
                    donde,
                    escala.into(),
                    1.0,
                );
            elementos.extend(partes.into_iter().map(KazeElemento::Capa));
        }
        elementos
    }

    /// Con la pantalla bloqueada, lo único que hay debajo del ratón es la capa de bloqueo.
    pub fn superficie_bloqueo_en(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        let salida = self.space.outputs().next()?;
        let pantalla = self.space.output_geometry(salida)?;
        let mapa = layer_map_for_output(salida);
        let local = pos - pantalla.loc.to_f64();
        let capa = mapa.layers().find(|c| c.namespace() == CAPA_BLOQUEO)?;
        let geometria = mapa.layer_geometry(capa)?;
        if !geometria.to_f64().contains(local) {
            return None;
        }
        capa.surface_under(local - geometria.loc.to_f64(), smithay::desktop::WindowSurfaceType::ALL)
            .map(|(s, p)| (s, (p + geometria.loc + pantalla.loc).to_f64()))
    }
}

impl Bloqueo {
    /// Quita los inhibidores de apps que ya se han cerrado.
    pub fn limpiar_inhibidores(&mut self) {
        self.inhibidores.retain(smithay::utils::IsAlive::alive);
    }

    pub fn hay_inhibidores(&self) -> bool {
        !self.inhibidores.is_empty()
    }
}

impl IdleInhibitHandler for Kaze {
    fn inhibit(&mut self, superficie: WlSurface) {
        if !self.bloqueo.inhibidores.contains(&superficie) {
            self.bloqueo.inhibidores.push(superficie);
        }
    }

    fn uninhibit(&mut self, superficie: WlSurface) {
        self.bloqueo.inhibidores.retain(|s| s != &superficie);
    }
}
