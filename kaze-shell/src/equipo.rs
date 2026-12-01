//! Lo que Kaze ha tenido que ajustar en este equipo (`/usr/libexec/kaze-equipo`):
//! avisar si hay que reiniciar para que la suspensión funcione, o si se ha
//! quitado porque el equipo no despertaba.

use std::{path::PathBuf, time::Duration};

use gtk::glib;

use crate::avisos::Avisos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aviso {
    /// El modelo necesita un ajuste que se activa al reiniciar
    Reiniciar,
    /// No despertó de la suspensión: se ha puesto el arreglo general
    Arreglo,
    /// Sigue sin despertar: ya no se suspende
    Desactivada,
}

fn raiz() -> PathBuf {
    std::env::var_os("KAZE_EQUIPO_PRUEBA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

pub fn leer_aviso(texto: &str) -> Option<Aviso> {
    match texto.trim() {
        "reiniciar" => Some(Aviso::Reiniciar),
        "arreglo" => Some(Aviso::Arreglo),
        "desactivada" => Some(Aviso::Desactivada),
        _ => None,
    }
}

/// Kaze ha dejado de suspender este equipo porque no despertaba.
pub fn suspension_quitada() -> bool {
    raiz().join("etc/systemd/sleep.conf.d/50-kaze-equipo.conf").exists()
}

/// Vuelve a permitir la suspensión (si falla otra vez, se quitará de nuevo).
pub fn volver_a_probar() {
    let _ = std::process::Command::new("systemctl")
        .args(["start", "--no-block", "kaze-suspension-probar.service"])
        .spawn();
}

fn primera_vez(aviso: Aviso) -> bool {
    let marca = glib::user_runtime_dir().join(format!("kaze-equipo-{aviso:?}"));
    if marca.exists() {
        return false;
    }
    let _ = std::fs::write(marca, "");
    true
}

/// `abrir` enseña Configuración → Energía.
pub fn vigilar(avisos: Avisos, abrir: impl Fn() + 'static) {
    glib::timeout_add_local_once(Duration::from_secs(15), move || {
        let Some(aviso) =
            std::fs::read_to_string(raiz().join("run/kaze-equipo/aviso")).ok().as_deref().and_then(leer_aviso)
        else {
            return;
        };
        if !primera_vez(aviso) {
            return;
        }
        let al_pulsar = move |accion: &str| match accion {
            "reiniciar" => {
                let _ = std::process::Command::new("systemctl").arg("reboot").spawn();
            }
            _ => abrir(),
        };
        match aviso {
            Aviso::Reiniciar => avisos.publicar_sistema(
                "Kaze",
                "luna",
                "Kaze se ha adaptado a tu equipo",
                "Este modelo necesita un ajuste para despertar bien de la suspensión. Ya está puesto: \
                 se activa al reiniciar, y hasta entonces el equipo no se suspende.",
                false,
                &[("reiniciar", "Reiniciar ahora")],
                al_pulsar,
            ),
            Aviso::Arreglo => avisos.publicar_sistema(
                "Kaze",
                "luna",
                "El equipo no despertó de la suspensión",
                "Kaze ha puesto un ajuste que suele arreglarlo. Se activa al reiniciar, y hasta \
                 entonces el equipo no se suspende.",
                true,
                &[("reiniciar", "Reiniciar ahora")],
                al_pulsar,
            ),
            Aviso::Desactivada => avisos.publicar_sistema(
                "Kaze",
                "luna",
                "Suspensión desactivada",
                "Este equipo sigue sin despertar de la suspensión, así que Kaze ha dejado de \
                 suspenderlo para que no pierdas tu trabajo. Puedes volver a probar en Energía.",
                true,
                &[("ver", "Abrir Energía")],
                al_pulsar,
            ),
        };
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avisos_del_equipo() {
        assert_eq!(leer_aviso("reiniciar\n"), Some(Aviso::Reiniciar));
        assert_eq!(leer_aviso(" arreglo "), Some(Aviso::Arreglo));
        assert_eq!(leer_aviso("desactivada"), Some(Aviso::Desactivada));
        assert_eq!(leer_aviso(""), None);
        assert_eq!(leer_aviso("otra cosa"), None);
    }
}
