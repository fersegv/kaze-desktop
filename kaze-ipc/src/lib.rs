//! El idioma en que se hablan Kaze Compositor y Kaze Shell.
//!
//! Van por un socket de Unix, un mensaje JSON por línea. El compositor le cuenta
//! cosas a la shell (`Evento`) y la shell le pide cosas al compositor (`Orden`).
//! La ruta del socket está en la variable de entorno `KAZE_IPC`.

use serde::{Deserialize, Serialize};

/// Variable de entorno con la ruta del socket.
pub const VARIABLE_SOCKET: &str = "KAZE_IPC";

/// Una ventana abierta, tal como la ve la barra de tareas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InfoVentana {
    /// Número único de la ventana mientras esté abierta
    pub id: u64,
    /// Título (lo que sale en la barra de título de la app)
    pub titulo: String,
    /// Identificador de la app (ej. "org.kde.dolphin", "foot"); sirve para buscar su icono
    pub app_id: String,
    /// ¿Tiene el teclado ahora mismo?
    pub activa: bool,
    /// ¿Está minimizada?
    pub minimizada: bool,
}

/// Qué hay de fondo de pantalla.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Fondo {
    /// El fondo de Kaze que viene de serie
    #[default]
    Kaze,
    /// Una imagen (PNG, JPG o WebP)
    Imagen { ruta: String },
    /// Un color liso
    Color { rojo: u8, verde: u8, azul: u8 },
}

/// Modo de color del sistema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Tema {
    #[default]
    Oscuro,
    Claro,
}

/// Lo que se guarda en `~/.config/kaze/apariencia.json` (lo leen todas las partes de Kaze).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Apariencia {
    pub tema: Tema,
}

/// Una resolución de pantalla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modo {
    pub ancho: i32,
    pub alto: i32,
}

/// Cómo está la pantalla ahora mismo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InfoPantalla {
    /// Resolución actual
    pub actual: Modo,
    /// Resoluciones que se pueden elegir
    pub modos: Vec<Modo>,
    /// El fondo de pantalla puesto
    pub fondo: Fondo,
    /// Kaze corre dentro de una ventana (modo desarrollo)
    pub en_ventana: bool,
    /// La ventana de desarrollo ocupa toda la pantalla
    pub pantalla_completa: bool,
    /// Escala de la pantalla: 1.0 = 100 %, 1.25 = 125 %…
    #[serde(default = "escala_normal")]
    pub escala: f64,
}

fn escala_normal() -> f64 {
    1.0
}

/// Escalas que se pueden elegir (como en Windows).
pub const ESCALAS: [f64; 7] = [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5];

/// Ajustes del ratón y el touchpad (se guardan en ~/.config/kaze/entrada.json).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entrada {
    /// Velocidad del puntero con ratón: de -1.0 (lento) a 1.0 (rápido)
    pub velocidad_raton: f64,
    /// Aceleración del ratón ("mejorar precisión del puntero" en Windows)
    pub aceleracion_raton: bool,
    /// La rueda del ratón al revés (como en un móvil)
    pub natural_raton: bool,
    /// Velocidad del puntero con touchpad: de -1.0 a 1.0
    pub velocidad_touchpad: f64,
    /// Tocar el touchpad para hacer clic
    pub toque_para_clic: bool,
    /// Desplazamiento natural en el touchpad (como en un móvil)
    pub natural_touchpad: bool,
    /// Desactivar el touchpad mientras escribes
    pub ignorar_al_escribir: bool,
    /// Botones del ratón intercambiados (para zurdos)
    pub zurdo: bool,
}

impl Default for Entrada {
    fn default() -> Self {
        Entrada {
            velocidad_raton: 0.0,
            aceleracion_raton: true,
            natural_raton: false,
            velocidad_touchpad: 0.0,
            toque_para_clic: true,
            natural_touchpad: true,
            ignorar_al_escribir: true,
            zurdo: false,
        }
    }
}

/// Lo que el compositor le cuenta a la shell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "evento", rename_all = "snake_case")]
pub enum Evento {
    /// La lista completa de ventanas abiertas (se manda cada vez que algo cambia)
    Ventanas { lista: Vec<InfoVentana> },
    /// Se ha pulsado la tecla Windows: abrir o cerrar el menú inicio
    AlternarMenu,
    /// Se ha hecho clic fuera del menú: cerrarlo
    CerrarMenu,
    /// Windows+A: abrir o cerrar el centro de control
    AlternarCentro,
    /// La pantalla o el fondo han cambiado (se manda al conectar y con cada cambio)
    Pantalla { info: InfoPantalla },
}

/// Lo que la shell le pide al compositor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "orden", rename_all = "snake_case")]
pub enum Orden {
    /// Clic en una app de la barra: si no está activa, traerla al frente;
    /// si ya lo está, minimizarla (como en Windows)
    PulsarVentana { id: u64 },
    /// Cerrar una ventana
    CerrarVentana { id: u64 },
    /// Cerrar la sesión de Kaze (botón de apagar del menú inicio)
    CerrarSesion,
    /// Poner otro fondo de pantalla (se guarda para la próxima vez)
    CambiarFondo { fondo: Fondo },
    /// Cambiar la resolución de la pantalla
    CambiarResolucion { modo: Modo },
    /// Modo desarrollo: que la ventana de Kaze ocupe (o no) toda la pantalla
    PantallaCompleta { activar: bool },
    /// Se ha cambiado entre modo claro y oscuro
    CambiarTema { tema: Tema },
    /// Cambiar la escala de la pantalla (1.0, 1.25, 1.5…)
    CambiarEscala { escala: f64 },
    /// Se han cambiado los ajustes del ratón y el touchpad (están en entrada.json)
    CambiarEntrada { entrada: Entrada },
}

/// Convierte un mensaje en una línea de texto lista para enviar.
pub fn a_linea<T: Serialize>(mensaje: &T) -> String {
    let mut linea = serde_json::to_string(mensaje).unwrap_or_default();
    linea.push('\n');
    linea
}

/// Lee un mensaje de una línea de texto.
pub fn de_linea<'a, T: Deserialize<'a>>(linea: &'a str) -> Option<T> {
    serde_json::from_str(linea.trim()).ok()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        let orden = Orden::PulsarVentana { id: 7 };
        let linea = a_linea(&orden);
        assert_eq!(linea, "{\"orden\":\"pulsar_ventana\",\"id\":7}\n");
        assert_eq!(de_linea::<Orden>(&linea), Some(orden));
    }

    #[test]
    fn fondos() {
        let orden = Orden::CambiarFondo { fondo: Fondo::Color { rojo: 1, verde: 2, azul: 3 } };
        let linea = a_linea(&orden);
        assert_eq!(
            linea,
            "{\"orden\":\"cambiar_fondo\",\"fondo\":{\"tipo\":\"color\",\"rojo\":1,\"verde\":2,\"azul\":3}}\n"
        );
        assert_eq!(de_linea::<Orden>(&linea), Some(orden));
        assert_eq!(de_linea::<Fondo>("{\"tipo\":\"kaze\"}"), Some(Fondo::Kaze));
    }
}
