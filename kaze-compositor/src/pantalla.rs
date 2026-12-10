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
    /// La pantalla principal (su nombre de conexión): la de la barra de tareas
    pub principal: Option<String>,
    /// El juego a pantalla completa va directo al monitor
    pub directo: bool,
    /// Con un juego a pantalla completa, el monitor va a su ritmo
    pub variable: bool,
}

impl Pantalla {
    /// Con lo elegido en Configuración → Juegos.
    pub fn guardada() -> Self {
        let ajustes = guardados();
        Pantalla { directo: ajustes.directo, variable: ajustes.variable, ..Default::default() }
    }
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

    /// La pantalla principal: la de la barra de tareas, el menú y las ventanas nuevas.
    pub fn principal(&self) -> Option<smithay::output::Output> {
        self.pantalla
            .principal
            .as_ref()
            .and_then(|nombre| self.space.outputs().find(|s| &s.name() == nombre))
            .or_else(|| self.space.outputs().next())
            .cloned()
    }

    fn modo_actual(&self) -> Option<Modo> {
        let salida = self.principal()?;
        let tamano = salida.current_mode()?.size;
        Some(Modo {
            ancho: tamano.w,
            alto: tamano.h,
        })
    }

    /// Lo que la shell necesita saber de la pantalla y el fondo.
    pub fn info_pantalla(&self) -> InfoPantalla {
        let escala = self.principal().map(|s| s.current_scale().fractional_scale()).unwrap_or(1.0);
        let (frecuencia, frecuencias) = crate::sesion::frecuencias(self);
        let (monitores, modo_pantallas) = crate::sesion::monitores(self);
        InfoPantalla {
            escala,
            frecuencia,
            frecuencias,
            monitores,
            modo_pantallas,
            actual: self.modo_actual().unwrap_or(Modo { ancho: 0, alto: 0 }),
            modos: self.pantalla.modos.clone(),
            fondo: self.fondos.eleccion.clone(),
            directo: self.pantalla.directo,
            variable: self.pantalla.variable,
            efectos: self.info_efectos(),
            grafica: self.info_grafica(),
            en_ventana: self.modo_ventana,
            pantalla_completa: self.pantalla.completa,
        }
    }

    /// La pantalla tiene otro tamaño: se ajusta todo (barras, iconos, ventanas…).
    pub fn pantalla_cambia(&mut self, tamano: Size<i32, Physical>) {
        self.pedir_fotograma();
        let Some(salida) = self.principal() else { return };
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

    pub fn cambiar_resolucion(&mut self, modo: Modo, pantalla: Option<String>) {
        if modo.ancho < 640 || modo.alto < 480 {
            return;
        }
        // En la sesión real se cambia el modo de la pantalla de verdad
        if self.sesion.is_some() {
            crate::sesion::cambiar_modo(self, pantalla.as_deref(), modo, None);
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

    /// Recoloca las ventanas que se han quedado (parcial o totalmente) fuera de su
    /// pantalla, por ejemplo al bajar la resolución o desenchufar un monitor.
    pub fn meter_ventanas_en_pantalla(&mut self) {
        let ventanas: Vec<_> = self.space.elements().cloned().collect();
        for ventana in ventanas {
            self.meter_en_pantalla(&ventana);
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
        guardar(AjustesPantalla { escala, ..guardados() });
        self.pedir_fotograma();
    }

    /// Cambia la frecuencia de un monitor (sin nombre, el principal) y la recuerda.
    pub fn cambiar_frecuencia(&mut self, hz: i32, pantalla: Option<String>) {
        if !(1..=1000).contains(&hz) {
            return;
        }
        let (monitores, _) = crate::sesion::monitores(self);
        let actual = monitores
            .iter()
            .find(|m| match &pantalla {
                Some(nombre) => &m.nombre == nombre,
                None => m.principal,
            })
            .map(|m| m.actual);
        if let Some(modo) = actual {
            crate::sesion::cambiar_modo(self, pantalla.as_deref(), modo, Some(hz));
        }
    }

    /// Que el juego a pantalla completa vaya (o no) directo al monitor.
    pub fn cambiar_directo(&mut self, activar: bool) {
        self.pantalla.directo = activar;
        guardar(AjustesPantalla { directo: activar, ..guardados() });
        println!("Kaze: pintado directo de los juegos {}", if activar { "encendido" } else { "apagado" });
        self.pedir_fotograma();
    }

    /// Que el monitor vaya (o no) al ritmo del juego a pantalla completa.
    pub fn cambiar_variable(&mut self, activar: bool) {
        self.pantalla.variable = activar;
        guardar(AjustesPantalla { variable: activar, ..guardados() });
        println!("Kaze: frecuencia variable en los juegos {}", if activar { "encendida" } else { "apagada" });
        crate::sesion::reintentar_variable(self);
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
    /// La frecuencia elegida, en Hz (0: la más alta que admita el monitor)
    #[serde(default)]
    hz: i32,
    /// El juego a pantalla completa va directo al monitor
    #[serde(default = "encendido")]
    directo: bool,
    /// Con un juego a pantalla completa, el monitor va a su ritmo
    #[serde(default = "encendido")]
    variable: bool,
}

fn encendido() -> bool {
    true
}

/// Lo guardado en `~/.config/kaze/pantalla.json` (100 % y la frecuencia más alta, si no hay).
fn guardados() -> AjustesPantalla {
    crate::fondo::carpeta_config()
        .and_then(|c| std::fs::read_to_string(c.join("pantalla.json")).ok())
        .and_then(|texto| serde_json::from_str::<AjustesPantalla>(&texto).ok())
        .map(|a| AjustesPantalla { escala: limpiar_escala(a.escala), hz: a.hz.clamp(0, 1000), ..a })
        .unwrap_or(AjustesPantalla { escala: 1.0, hz: 0, directo: true, variable: true })
}

pub fn escala_guardada() -> f64 {
    guardados().escala
}

pub fn frecuencia_guardada() -> i32 {
    guardados().hz
}

fn guardar(ajustes: AjustesPantalla) {
    let Some(carpeta) = crate::fondo::carpeta_config() else { return };
    let _ = std::fs::create_dir_all(&carpeta);
    if let Ok(texto) = serde_json::to_string_pretty(&ajustes) {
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
