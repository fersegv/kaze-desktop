//! Kaze UI: las piezas que comparten todas las partes de Kaze (la shell, Archivos y
//! las apps que vengan). Así todo se ve y se comporta igual, y lo que se mejora aquí
//! se mejora en todas partes.
//!
//! - `tema`: modo claro y oscuro (y los estilos comunes)
//! - `iconos`: nuestros iconos, dibujados por nosotros
//! - `menu_contextual`: el menú de click derecho
//! - `dialogo`: ventanitas de "cambiar nombre", "¿seguro?"…
//! - `ventana`: nuestra barra de título con minimizar, maximizar y cerrar
//! - `archivos`, `portapapeles`, `miniaturas`, `formato`, `sistema`: trabajo con archivos

pub mod archivos;
pub mod dialogo;
pub mod formato;
pub mod iconos;
pub mod menu_contextual;
pub mod miniaturas;
pub mod portapapeles;
pub mod sistema;
pub mod tema;
pub mod ventana;
