//! Los drivers de la tarjeta gráfica.
//!
//! Con una gráfica NVIDIA, Kaze OS se cambia solo a su versión con los drivers de
//! NVIDIA (lo hace `kaze-grafica`, en segundo plano, la primera vez que hay
//! Internet). Aquí solo se avisa de cómo va: cuando están descargados y falta
//! reiniciar, o si hace falta algo por tu parte.

use std::{path::PathBuf, time::Duration};

use gtk::glib;

use crate::avisos::Avisos;

const ESTADO: &str = "/run/kaze-grafica/estado";

/// Lo que cuenta `kaze-grafica` en su archivo de estado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    /// Se están descargando los drivers
    Descargando,
    /// Descargados: se activan al reiniciar
    Listo,
    /// El equipo tiene el arranque seguro y hay que aceptar la llave de los
    /// drivers en el próximo arranque
    Llave,
    /// Los drivers no han cargado: se usa el driver básico
    SinDriver,
}

pub fn leer(texto: &str) -> Option<Estado> {
    match texto.split_whitespace().next()? {
        "descargando" => Some(Estado::Descargando),
        "listo" => Some(Estado::Listo),
        "llave" => Some(Estado::Llave),
        "sin-driver" => Some(Estado::SinDriver),
        _ => None,
    }
}

/// Una marca por sesión, para no repetir el aviso si la shell se reinicia.
fn primera_vez(estado: Estado) -> bool {
    let marca: PathBuf = glib::user_runtime_dir().join(format!("kaze-grafica-{estado:?}"));
    if marca.exists() {
        return false;
    }
    let _ = std::fs::write(marca, "");
    true
}

fn reiniciar(accion: &str) {
    if accion == "reiniciar" {
        let _ = std::process::Command::new("systemctl").arg("reboot").spawn();
    }
}

pub fn vigilar(avisos: Avisos) {
    glib::timeout_add_local(Duration::from_secs(8), move || {
        let Some(estado) = std::fs::read_to_string(ESTADO).ok().and_then(|texto| leer(&texto)) else {
            return glib::ControlFlow::Continue;
        };
        if !primera_vez(estado) {
            // "Descargando" pasa a "listo" al cabo de un rato: hay que seguir mirando
            return if estado == Estado::Descargando { glib::ControlFlow::Continue } else { glib::ControlFlow::Break };
        }
        match estado {
            Estado::Descargando => {
                avisos.publicar_sistema(
                    "Kaze",
                    "chip",
                    "Preparando tu gráfica NVIDIA",
                    "Se están descargando sus drivers. Puedes seguir usando el equipo; te aviso cuando estén.",
                    false,
                    &[],
                    |_| {},
                );
                glib::ControlFlow::Continue
            }
            Estado::Listo => {
                avisos.publicar_sistema(
                    "Kaze",
                    "chip",
                    "Drivers de NVIDIA listos",
                    "Se activan al reiniciar: todo irá mucho más fluido.",
                    true,
                    &[("reiniciar", "Reiniciar ahora")],
                    reiniciar,
                );
                glib::ControlFlow::Break
            }
            Estado::Llave => {
                avisos.publicar_sistema(
                    "Kaze",
                    "escudo",
                    "Un paso más para tu gráfica NVIDIA",
                    "Tu equipo tiene el arranque seguro. Al reiniciar saldrá una pantalla azul: elige \
                     «Enroll MOK», «Continue», «Yes», escribe la contraseña kazeos y «Reboot». Solo hay que hacerlo una vez.",
                    true,
                    &[("reiniciar", "Reiniciar ahora")],
                    reiniciar,
                );
                glib::ControlFlow::Break
            }
            Estado::SinDriver => {
                avisos.publicar_sistema(
                    "Kaze",
                    "chip",
                    "Los drivers de NVIDIA no han cargado",
                    "Kaze está usando el driver básico, así que puede ir menos fluido. Suele arreglarse al actualizar.",
                    false,
                    &[],
                    |_| {},
                );
                glib::ControlFlow::Break
            }
        }
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn estados() {
        assert_eq!(leer("descargando\n"), Some(Estado::Descargando));
        assert_eq!(leer("listo ghcr.io/fersegv/kaze-os-nvidia:latest"), Some(Estado::Listo));
        assert_eq!(leer("llave"), Some(Estado::Llave));
        assert_eq!(leer("sin-driver arranque-seguro"), Some(Estado::SinDriver));
        assert_eq!(leer(""), None);
        assert_eq!(leer("otra cosa"), None);
    }
}
