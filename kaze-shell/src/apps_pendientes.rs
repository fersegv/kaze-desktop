//! Las apps que elegiste en la Bienvenida se instalan en segundo plano (las pone
//! `kaze-bienvenida-apps`, con la prioridad más baja). Aquí solo se avisa: una
//! notificación al empezar ("puede ir algo más lento un rato") y otra al terminar.

use std::{path::PathBuf, time::Duration};

use gtk::glib;

use crate::avisos::Avisos;

const ESTADO: &str = "/run/kaze-apps/estado";

/// Lo que cuenta `kaze-bienvenida-apps` en su archivo de estado.
#[derive(Debug, PartialEq, Eq)]
pub enum Estado {
    /// Va por la app `actual` de `total`
    Instalando { actual: u32, total: u32 },
    /// Alguna ha fallado: se volverá a intentar
    Esperando,
    Hecho { total: u32 },
}

pub fn leer(texto: &str) -> Option<Estado> {
    let mut partes = texto.split_whitespace();
    match partes.next()? {
        "instalando" => {
            let actual = partes.next()?.parse().ok()?;
            let total = partes.next()?.parse().ok()?;
            Some(Estado::Instalando { actual, total })
        }
        "esperando" => Some(Estado::Esperando),
        "hecho" => Some(Estado::Hecho { total: partes.next()?.parse().ok()? }),
        _ => None,
    }
}

fn cuantas(total: u32) -> String {
    if total == 1 { "1 app".into() } else { format!("{total} apps") }
}

/// Una marca por sesión, para no repetir el aviso si la shell se reinicia.
fn primera_vez(nombre: &str) -> bool {
    let marca: PathBuf = glib::user_runtime_dir().join(format!("kaze-apps-{nombre}"));
    if marca.exists() {
        return false;
    }
    let _ = std::fs::write(marca, "");
    true
}

pub fn vigilar(avisos: Avisos) {
    glib::timeout_add_local(Duration::from_secs(5), move || {
        let Some(estado) = std::fs::read_to_string(ESTADO).ok().and_then(|texto| leer(&texto)) else {
            return glib::ControlFlow::Continue;
        };
        match estado {
            Estado::Instalando { total, .. } => {
                if primera_vez("empezando") {
                    avisos.publicar_sistema(
                        "Kaze",
                        "descargas",
                        "Instalando tus apps",
                        &format!(
                            "{} que elegiste se están instalando. El equipo puede ir algo más lento unos minutos.",
                            cuantas(total)
                        ),
                        false,
                        &[],
                        |_| {},
                    );
                }
                glib::ControlFlow::Continue
            }
            Estado::Esperando => glib::ControlFlow::Continue,
            Estado::Hecho { total } => {
                // Solo si en esta sesión se vio empezar (no al entrar al día siguiente)
                if !primera_vez("empezando") && primera_vez("hecho") {
                    avisos.publicar_sistema(
                        "Kaze",
                        "marca",
                        "Tus apps están listas",
                        &format!("Ya tienes {} en el menú inicio.", cuantas(total)),
                        false,
                        &[],
                        |_| {},
                    );
                }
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
        assert_eq!(leer("instalando 2 5 org.videolan.VLC\n"), Some(Estado::Instalando { actual: 2, total: 5 }));
        assert_eq!(leer("esperando 1 5"), Some(Estado::Esperando));
        assert_eq!(leer("hecho 5"), Some(Estado::Hecho { total: 5 }));
        assert_eq!(leer(""), None);
        assert_eq!(leer("otra cosa"), None);
        assert_eq!(cuantas(1), "1 app");
        assert_eq!(cuantas(4), "4 apps");
    }
}
