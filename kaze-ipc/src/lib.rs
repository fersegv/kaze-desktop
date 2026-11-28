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
}
