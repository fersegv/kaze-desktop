//! La pantalla: qué resoluciones se pueden elegir, cambiarla y pantalla completa.
//!
//! En modo desarrollo, la "pantalla" de Kaze es su ventana: cambiar la resolución
//! cambia el tamaño de esa ventana. En la sesión real (más adelante) será la pantalla
//! de verdad, pero la shell no notará la diferencia: habla con las mismas órdenes.

use kaze_ipc::{InfoPantalla, Modo};
use smithay::{
    output::{Mode, Scale},
    reexports::winit::{dpi::PhysicalSize, monitor::Fullscreen},
    utils::{Physical, Size},
};

use crate::Kaze;

/// Resoluciones habituales, de mayor a menor.
const HABITUALES: &[(i32, i32)] = &[
    (3840, 2160),
    (2560, 1600),
    (2560, 1440),
    (1920, 1200),
    (1920, 1080),
    (1680, 1050),
    (1600, 900),
    (1440, 900),
    (1366, 768),
    (1280, 800),
    (1280, 720),
    (1024, 768),
];

#[derive(Default)]
pub struct Pantalla {
    /// Resoluciones que se pueden elegir
    pub modos: Vec<Modo>,
    /// La ventana de desarrollo está a pantalla completa
    pub completa: bool,
}

impl Kaze {
    /// Recalcula las resoluciones posibles: las habituales que caben en el monitor.
    pub fn actualizar_modos(&mut self) {
        // En la sesión real, las del monitor de verdad
        if let Some(modos) = crate::sesion::modos(self) {
            self.pantalla.modos = modos;
            return;
        }
        let Some(backend) = self.backend.as_ref() else { return };
        let monitor = backend
            .window()
            .current_monitor()
            .and_then(|monitor| monitor.current_video_mode())
            .map(|modo| modo.size());
        let mut modos: Vec<Modo> = HABITUALES
            .iter()
            .filter(|(ancho, alto)| {
                monitor
                    .map(|m| *ancho <= m.width as i32 && *alto <= m.height as i32)
                    .unwrap_or(*ancho <= 1920 && *alto <= 1200)
            })
            .map(|&(ancho, alto)| Modo { ancho, alto })
            .collect();
        // El tamaño del monitor y el actual también se pueden elegir
        let actual = self.modo_actual();
        for extra in monitor.map(|m| Modo { ancho: m.width as i32, alto: m.height as i32 }).into_iter().chain(actual) {
            if !modos.contains(&extra) {
                modos.push(extra);
            }
        }
        modos.sort_by_key(|m| std::cmp::Reverse((m.ancho, m.alto)));
        self.pantalla.modos = modos;
    }

    fn modo_actual(&self) -> Option<Modo> {
        let salida = self.space.outputs().next()?;
        let tamano = salida.current_mode()?.size;
        Some(Modo {
            ancho: tamano.w,
            alto: tamano.h,
        })
    }

    /// Lo que la shell necesita saber de la pantalla y el fondo.
    pub fn info_pantalla(&self) -> InfoPantalla {
        let escala = self
            .space
            .outputs()
            .next()
            .map(|s| s.current_scale().fractional_scale())
            .unwrap_or(1.0);
        InfoPantalla {
            escala,
            actual: self.modo_actual().unwrap_or(Modo { ancho: 0, alto: 0 }),
            modos: self.pantalla.modos.clone(),
            fondo: self.fondos.eleccion.clone(),
            en_ventana: self.modo_ventana,
            pantalla_completa: self.pantalla.completa,
        }
    }

    /// La pantalla tiene otro tamaño: se ajusta todo (barras, iconos, ventanas…).
    pub fn pantalla_cambia(&mut self, tamano: Size<i32, Physical>) {
        self.pedir_fotograma();
        let Some(salida) = self.space.outputs().next().cloned() else { return };
        if tamano.w <= 0 || tamano.h <= 0 {
            return;
        }
        salida.change_current_state(
            Some(Mode {
                size: tamano,
                refresh: 60_000,
            }),
            None,
            None,
            None,
        );
        // Con otro tamaño de pantalla, las barras y el escritorio se recolocan
        smithay::desktop::layer_map_for_output(&salida).arrange();
        // Puede que la ventana esté ahora en otro monitor
        self.actualizar_modos();
        // Si la pantalla se ha hecho más pequeña, las ventanas vuelven a caber dentro
        self.meter_ventanas_en_pantalla();
    }

    pub fn cambiar_resolucion(&mut self, modo: Modo) {
        if modo.ancho < 640 || modo.alto < 480 {
            return;
        }
        // En la sesión real se cambia el modo de la pantalla de verdad
        if self.sesion.is_some() {
            crate::sesion::cambiar_modo(self, modo);
            return;
        }
        if self.pantalla.completa {
            self.poner_pantalla_completa(false);
        }
        let aplicado = self.backend.as_ref().and_then(|backend| {
            backend
                .window()
                .request_surface_size(PhysicalSize::new(modo.ancho as u32, modo.alto as u32).into())
        });
        // En Wayland el tamaño se aplica al momento y no llega aviso: lo aplicamos nosotros
        if let Some(tamano) = aplicado {
            self.pantalla_cambia((tamano.width as i32, tamano.height as i32).into());
        }
    }

    /// Recoloca las ventanas que se han quedado (parcial o totalmente) fuera de su pantalla.
    pub fn meter_ventanas_en_pantalla(&mut self) {
        let ventanas: Vec<_> = self.space.elements().cloned().collect();
        for ventana in ventanas {
            let Some(posicion) = self.space.element_location(&ventana) else { continue };
            let tamano = ventana.geometry().size;
            // La pantalla donde está su centro (o la principal, si se ha quedado fuera de todas)
            let centro = (posicion + smithay::utils::Point::from((tamano.w / 2, tamano.h / 2))).to_f64();
            let Some(pantalla) = self.salida_en(centro).and_then(|s| self.space.output_geometry(&s)) else {
                continue;
            };
            let x = posicion.x.min(pantalla.loc.x + pantalla.size.w - tamano.w).max(pantalla.loc.x);
            let y = posicion.y.min(pantalla.loc.y + pantalla.size.h - tamano.h).max(pantalla.loc.y);
            if (x, y) != (posicion.x, posicion.y) {
                self.space.map_element(ventana, (x, y), false);
            }
        }
    }

    /// Cambia la escala de todas las pantallas (100 %, 125 %…) y la guarda.
    pub fn cambiar_escala(&mut self, escala: f64) {
        let escala = limpiar_escala(escala);
        let salidas: Vec<_> = self.space.outputs().cloned().collect();
        for salida in &salidas {
            salida.change_current_state(None, None, Some(Scale::Fractional(escala)), None);
        }
        // Con la escala cambia el tamaño "lógico" de cada pantalla: se recolocan una al lado de otra
        crate::sesion::colocar_salidas(self);
        for salida in &salidas {
            smithay::desktop::layer_map_for_output(salida).arrange();
        }
        self.meter_ventanas_en_pantalla();
        self.actualizar_escalas();
        guardar_escala(escala);
        self.pedir_fotograma();
    }

    pub fn poner_pantalla_completa(&mut self, activar: bool) {
        if let Some(backend) = self.backend.as_ref() {
            backend
                .window()
                .set_fullscreen(activar.then_some(Fullscreen::Borderless(None)));
            self.pantalla.completa = activar;
        }
    }
}

/// La escala en un valor razonable (entre 50 % y 300 %, en pasos de 5 %).
fn limpiar_escala(escala: f64) -> f64 {
    if !escala.is_finite() {
        return 1.0;
    }
    ((escala.clamp(0.5, 3.0) * 20.0).round()) / 20.0
}

#[derive(serde::Serialize, serde::Deserialize)]
struct AjustesPantalla {
    escala: f64,
}

/// La escala guardada (en `~/.config/kaze/pantalla.json`); 100 % si no hay.
pub fn escala_guardada() -> f64 {
    crate::fondo::carpeta_config()
        .and_then(|c| std::fs::read_to_string(c.join("pantalla.json")).ok())
        .and_then(|texto| serde_json::from_str::<AjustesPantalla>(&texto).ok())
        .map(|a| limpiar_escala(a.escala))
        .unwrap_or(1.0)
}

fn guardar_escala(escala: f64) {
    let Some(carpeta) = crate::fondo::carpeta_config() else { return };
    let _ = std::fs::create_dir_all(&carpeta);
    if let Ok(texto) = serde_json::to_string_pretty(&AjustesPantalla { escala }) {
        let _ = std::fs::write(carpeta.join("pantalla.json"), texto);
    }
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn escalas_razonables() {
        assert_eq!(super::limpiar_escala(1.25), 1.25);
        assert_eq!(super::limpiar_escala(1.26), 1.25);
        assert_eq!(super::limpiar_escala(9.0), 3.0);
        assert_eq!(super::limpiar_escala(f64::NAN), 1.0);
    }
}
