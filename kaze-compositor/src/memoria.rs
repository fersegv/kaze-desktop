//! Dónde dejaste cada ventana.
//!
//! Como en Windows: cada app se vuelve a abrir donde y como la dejaste (posición,
//! tamaño y si estaba maximizada). Se guarda en `~/.local/state/kaze/ventanas.json`,
//! una entrada por app. Las apps que aún no se han abierto nunca salen centradas.
//!
//! Aquí también está la regla de que ninguna ventana se quede fuera de la pantalla
//! ni por detrás de la barra de tareas.

use std::{collections::BTreeMap, path::PathBuf};

use serde::{Deserialize, Serialize};
use smithay::{
    desktop::Window,
    utils::{Logical, Point, Rectangle, Size},
};

use crate::{Kaze, ventana::Ventana};

/// Lo mínimo que se le pide a una ventana recordada (por si el archivo trae basura).
const MINIMO: i32 = 120;
/// Cuánto se desplaza una ventana nueva si cae justo encima de otra.
pub const CASCADA: i32 = 32;

/// Cómo se quedó una app la última vez.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Recuerdo {
    pub x: i32,
    pub y: i32,
    pub ancho: i32,
    pub alto: i32,
    #[serde(default)]
    pub maximizada: bool,
}

impl Recuerdo {
    pub fn zona(&self) -> Rectangle<i32, Logical> {
        Rectangle::new(Point::from((self.x, self.y)), Size::from((self.ancho, self.alto)))
    }
}

#[derive(Default)]
pub struct Memoria {
    apps: BTreeMap<String, Recuerdo>,
    cargada: bool,
}

fn ruta() -> PathBuf {
    let estado = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".local/state")
    });
    estado.join("kaze/ventanas.json")
}

impl Memoria {
    fn cargar(&mut self) {
        if std::mem::replace(&mut self.cargada, true) {
            return;
        }
        self.apps = std::fs::read_to_string(ruta())
            .ok()
            .and_then(|texto| serde_json::from_str(&texto).ok())
            .unwrap_or_default();
    }

    pub fn de(&mut self, clave: &str) -> Option<Recuerdo> {
        self.cargar();
        self.apps
            .get(clave)
            .copied()
            .filter(|r| r.ancho >= MINIMO && r.alto >= MINIMO)
    }

    fn guardar(&mut self, clave: String, recuerdo: Recuerdo) {
        self.cargar();
        if self.apps.get(&clave) == Some(&recuerdo) {
            return;
        }
        self.apps.insert(clave, recuerdo);
        let ruta = ruta();
        if let Some(carpeta) = ruta.parent() {
            let _ = std::fs::create_dir_all(carpeta);
        }
        if let Ok(texto) = serde_json::to_string_pretty(&self.apps) {
            let _ = std::fs::write(ruta, texto);
        }
    }
}

/// Con qué nombre se recuerda una ventana. `None`: no se recuerda (no dice de qué
/// app es, o es un diálogo de otra ventana).
pub fn clave_de(ventana: &Window) -> Option<String> {
    if ventana.es_suelta() || !ventana.en_barra() || ventana.de_tamano_fijo() {
        return None;
    }
    if ventana.toplevel().is_some_and(|t| t.parent().is_some()) {
        return None;
    }
    let (titulo, app) = ventana.titulo_y_app();
    if app.is_empty() {
        return None;
    }
    // Las ventanas de la propia Kaze Shell (Configuración, la Bienvenida de prueba…)
    // comparten nombre de app: cada una se recuerda por su título
    if app == "os.kaze.Shell" || app == "kaze-shell" {
        return Some(format!("{app}/{titulo}"));
    }
    Some(app)
}

/// Mete una zona (la ventana entera, con su barra de título) dentro de `libre`:
/// si es más grande, la encoge; si se sale, la arrima al borde.
pub fn meter_en(libre: Rectangle<i32, Logical>, zona: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
    let ancho = zona.size.w.min(libre.size.w).max(1);
    let alto = zona.size.h.min(libre.size.h).max(1);
    let x = zona.loc.x.min(libre.loc.x + libre.size.w - ancho).max(libre.loc.x);
    let y = zona.loc.y.min(libre.loc.y + libre.size.h - alto).max(libre.loc.y);
    Rectangle::new(Point::from((x, y)), Size::from((ancho, alto)))
}

/// Si en `donde` ya hay una ventana, la nueva se abre un poco más abajo y a la
/// derecha (y así hasta encontrar hueco), sin salirse de `libre`.
pub fn en_cascada(
    libre: Rectangle<i32, Logical>,
    mut zona: Rectangle<i32, Logical>,
    ocupadas: &[Point<i32, Logical>],
) -> Rectangle<i32, Logical> {
    for _ in 0..12 {
        if !ocupadas.iter().any(|o| (o.x - zona.loc.x).abs() < 8 && (o.y - zona.loc.y).abs() < 8) {
            break;
        }
        let siguiente = meter_en(libre, Rectangle::new(zona.loc + Point::from((CASCADA, CASCADA)), zona.size));
        if siguiente.loc == zona.loc {
            // No cabe más abajo: vuelve a empezar arriba a la izquierda
            zona.loc = libre.loc + Point::from((CASCADA, CASCADA));
            break;
        }
        zona = siguiente;
    }
    zona
}

impl Kaze {
    /// La zona libre (sin la barra de tareas) de la pantalla donde está un punto.
    pub fn zona_libre_en(&self, punto: Point<f64, Logical>) -> Option<Rectangle<i32, Logical>> {
        let salida = self.salida_en(punto)?;
        let pantalla = self.space.output_geometry(&salida)?;
        let mut libre = smithay::desktop::layer_map_for_output(&salida).non_exclusive_zone();
        libre.loc += pantalla.loc;
        Some(libre)
    }

    /// La ventana entera (con la barra de título que le ponga Kaze), donde está ahora.
    pub fn zona_entera(&self, ventana: &Window) -> Option<Rectangle<i32, Logical>> {
        let donde = self.space.element_location(ventana)?;
        let alto_barra = self.alto_barra(ventana);
        Some(Rectangle::new(
            donde - Point::from((0, alto_barra)),
            ventana.geometry().size + Size::from((0, alto_barra)),
        ))
    }

    /// Si una ventana se ha quedado fuera de la pantalla o por detrás de la barra de
    /// tareas, la devuelve dentro (encogiéndola si no cabe). Las maximizadas, las
    /// encajadas y las de pantalla completa ya están en su sitio.
    pub fn meter_en_pantalla(&mut self, ventana: &Window) {
        if ventana.a_pantalla_completa()
            || self.atajos.antes.iter().any(|(v, _)| v == ventana)
            || self.antes_completa.iter().any(|(v, _)| v == ventana)
        {
            return;
        }
        let Some(donde) = self.space.element_location(ventana) else { return };
        self.llevar_dentro(ventana, Rectangle::new(donde, ventana.geometry().size));
    }

    /// Lo mismo, sabiendo dónde está (o va a estar) su contenido.
    pub fn llevar_dentro(&mut self, ventana: &Window, contenido: Rectangle<i32, Logical>) {
        if ventana.es_suelta() || contenido.size.is_empty() {
            return;
        }
        let dentro = self.zona_dentro(ventana, contenido);
        if dentro == contenido {
            return;
        }
        if dentro.size != contenido.size {
            ventana.pedir_zona(dentro, false);
        }
        // Sin subirla: quedaría encima de la que se está usando
        self.space.relocate_element(ventana, dentro.loc);
        self.pedir_fotograma();
    }

    /// Apunta cómo queda una ventana en cuanto la app haya aplicado el último
    /// cambio (al soltarla, al acabar de cambiarle el tamaño).
    pub fn recordar_luego(&mut self, ventana: &Window) {
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        let ventana = ventana.clone();
        let _ = self.handle.insert_source(
            Timer::from_duration(std::time::Duration::from_millis(350)),
            move |_, _, kaze| {
                if smithay::utils::IsAlive::alive(&ventana) {
                    kaze.recordar_ventana(&ventana);
                }
                TimeoutAction::Drop
            },
        );
    }

    /// Dónde quedaría el contenido de una ventana si lo pusiéramos en `contenido`,
    /// sin salirse de la pantalla (contando su barra de título).
    pub fn zona_dentro(&self, ventana: &Window, contenido: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
        let alto_barra = self.alto_barra(ventana);
        let entera = Rectangle::new(
            contenido.loc - Point::from((0, alto_barra)),
            contenido.size + Size::from((0, alto_barra)),
        );
        let centro = (entera.loc + Point::from((entera.size.w / 2, entera.size.h / 2))).to_f64();
        match self.zona_libre_en(centro) {
            Some(libre) => self.zona_contenido(ventana, meter_en(libre, entera)),
            None => contenido,
        }
    }

    /// Apunta cómo está una ventana ahora (se llama al soltarla, al cambiarle el
    /// tamaño, al maximizarla…).
    pub fn recordar_ventana(&mut self, ventana: &Window) {
        // Maximizada o encajada: lo que se recuerda es cómo estaba antes
        let antes = self.atajos.antes.iter().find(|(v, _)| v == ventana).map(|(_, zona)| *zona);
        let maximizada = antes.is_some() && self.es_maximizada(ventana);
        let zona = match antes {
            Some(zona) => zona,
            None => {
                let Some(donde) = self.space.element_location(ventana) else { return };
                Rectangle::new(donde, ventana.geometry().size)
            }
        };
        self.recordar_zona(ventana, zona, maximizada);
    }

    /// Apunta que el contenido de una ventana está (o estaba, si ahora está
    /// maximizada) en `zona`.
    pub fn recordar_zona(&mut self, ventana: &Window, zona: Rectangle<i32, Logical>, maximizada: bool) {
        let Some(clave) = clave_de(ventana) else { return };
        if ventana.a_pantalla_completa() || self.antes_completa.iter().any(|(v, _)| v == ventana) {
            return;
        }
        if zona.size.w < MINIMO || zona.size.h < MINIMO {
            return;
        }
        self.memoria.guardar(
            clave,
            Recuerdo { x: zona.loc.x, y: zona.loc.y, ancho: zona.size.w, alto: zona.size.h, maximizada },
        );
    }

    /// ¿Está maximizada? (y no solo pegada a media pantalla)
    pub fn es_maximizada(&self, ventana: &Window) -> bool {
        if let Some(x11) = ventana.x11_surface() {
            return x11.is_maximized();
        }
        ventana.toplevel().is_some_and(|t| {
            t.with_pending_state(|estado| {
                estado
                    .states
                    .contains(smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State::Maximized)
            })
        })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn zona(x: i32, y: i32, ancho: i32, alto: i32) -> Rectangle<i32, Logical> {
        Rectangle::new(Point::from((x, y)), Size::from((ancho, alto)))
    }

    #[test]
    fn una_ventana_que_cabe_no_se_toca() {
        let libre = zona(0, 0, 1920, 1032);
        assert_eq!(meter_en(libre, zona(100, 80, 800, 600)), zona(100, 80, 800, 600));
    }

    #[test]
    fn la_que_se_sale_vuelve_dentro() {
        let libre = zona(0, 0, 1920, 1032);
        // Por la derecha (como el Chrome de la captura) y por debajo de la barra
        assert_eq!(meter_en(libre, zona(1194, 294, 1100, 700)), zona(820, 294, 1100, 700));
        assert_eq!(meter_en(libre, zona(300, 700, 800, 600)), zona(300, 432, 800, 600));
        // Por arriba y por la izquierda
        assert_eq!(meter_en(libre, zona(-50, -30, 800, 600)), zona(0, 0, 800, 600));
    }

    #[test]
    fn la_que_no_cabe_se_encoge() {
        let libre = zona(0, 0, 1920, 1032);
        assert_eq!(meter_en(libre, zona(0, 0, 1920, 1080)), zona(0, 0, 1920, 1032));
        assert_eq!(meter_en(libre, zona(500, 500, 3000, 2000)), zona(0, 0, 1920, 1032));
    }

    #[test]
    fn en_otra_pantalla_tambien() {
        let libre = zona(1920, 0, 1280, 976);
        assert_eq!(meter_en(libre, zona(3000, 800, 600, 400)), zona(2600, 576, 600, 400));
    }

    #[test]
    fn las_nuevas_no_se_apilan_justo_encima() {
        let libre = zona(0, 0, 1920, 1032);
        let primera = zona(400, 200, 800, 600);
        assert_eq!(en_cascada(libre, primera, &[]), primera);
        assert_eq!(en_cascada(libre, primera, &[Point::from((400, 200))]), zona(432, 232, 800, 600));
        assert_eq!(
            en_cascada(libre, primera, &[Point::from((400, 200)), Point::from((432, 232))]),
            zona(464, 264, 800, 600)
        );
    }

    #[test]
    fn recuerdos_antiguos_se_leen() {
        let r: Recuerdo = serde_json::from_str("{\"x\":1,\"y\":2,\"ancho\":300,\"alto\":200}").unwrap();
        assert!(!r.maximizada);
        assert_eq!(r.zona(), zona(1, 2, 300, 200));
    }
}
