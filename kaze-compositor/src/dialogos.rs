//! Las ventanas que salen de otra: diálogos, avisos y "elige un archivo".
//!
//! Van siempre por encima de su ventana. Y si el diálogo hay que contestarlo
//! antes de seguir (elegir un archivo, "¿guardar los cambios?"), pulsar su
//! ventana no lo esconde: el diálogo se queda delante y palpita un momento
//! para recordar que está esperando, como en Windows.
//!
//! De quién es cada diálogo lo dice normalmente la propia app. Los de "abrir" y
//! "guardar" los pone el sistema en nombre de la app (así funcionan igual en
//! todas), y ahí se toma la ventana que se estaba usando cuando salieron.

use std::time::{Duration, Instant};

use smithay::{
    desktop::Window,
    utils::IsAlive,
    wayland::{
        compositor::with_states,
        shell::xdg::{XdgToplevelSurfaceData, dialog::ToplevelDialogHint},
    },
};

use crate::{Kaze, ventana::Ventana};

/// Lo que dura el latido de un diálogo al pulsar su ventana.
const LATIDO: Duration = Duration::from_millis(360);
/// Cuánto crece en cada latido (0.03 = un 3 %).
const CRECE: f64 = 0.03;
/// Los programas que ponen diálogos en nombre de otras apps.
const DEL_SISTEMA: [&str; 4] =
    ["os.kaze.Portal", "xdg-desktop-portal-gtk", "org.freedesktop.impl.portal.desktop.kde", "xdg-desktop-portal-gnome"];

#[derive(Default)]
pub struct Dialogos {
    /// Diálogos del sistema y la ventana que los pidió
    adoptados: Vec<(Window, Window)>,
    latidos: Vec<(Window, Instant)>,
    /// Las últimas ventanas que han tenido el teclado (la más reciente, al final)
    usadas: Vec<Window>,
}

/// De cuántas ventanas usadas se guarda memoria.
const USADAS: usize = 4;

/// Cuánto crece una ventana que palpita, según el tiempo que lleva: dos
/// latidos seguidos, el segundo más suave.
pub fn latido(t: f64) -> f64 {
    let total = LATIDO.as_secs_f64();
    if !(0.0..total).contains(&t) {
        return 1.0;
    }
    let fase = t / total;
    1.0 + CRECE * (fase * 2.0 * std::f64::consts::PI).sin().abs() * (1.0 - fase)
}

impl Kaze {
    /// La ventana de la que sale otra (su "madre"), si la tiene.
    pub fn madre_de(&self, ventana: &Window) -> Option<Window> {
        if let Some((_, madre)) = self.dialogos.adoptados.iter().find(|(hija, _)| hija == ventana) {
            return Some(madre.clone());
        }
        if let Some(x11) = ventana.x11_surface() {
            let de = x11.is_transient_for()?;
            return self
                .space
                .elements()
                .find(|otra| otra.x11_surface().is_some_and(|x| x.window_id() == de && !x.is_override_redirect()))
                .filter(|madre| *madre != ventana)
                .cloned();
        }
        let superficie = ventana.toplevel()?.parent()?;
        self.ventana_de_superficie(&superficie).filter(|madre| madre != ventana)
    }

    /// ¿Hay que contestarlo antes de seguir con su ventana?
    fn es_modal(&self, ventana: &Window) -> bool {
        if self.dialogos.adoptados.iter().any(|(hija, _)| hija == ventana) {
            return true;
        }
        if let Some(x11) = ventana.x11_surface() {
            return x11.is_modal();
        }
        ventana.toplevel().is_some_and(|toplevel| {
            with_states(toplevel.wl_surface(), |estados| {
                estados
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .and_then(|datos| datos.lock().ok())
                    .is_some_and(|datos| datos.dialog_hint == ToplevelDialogHint::Modal)
            })
        })
    }

    /// Las ventanas que salen de esta (y las que salen de ellas), de la de
    /// abajo a la de arriba.
    pub fn hijas_de(&self, ventana: &Window) -> Vec<Window> {
        let mut familia = vec![ventana.clone()];
        let mut hijas = Vec::new();
        // Como mucho, tantas vueltas como ventanas: nunca se queda dando vueltas
        for _ in 0..self.space.elements().count() {
            let nuevas: Vec<Window> = self
                .space
                .elements()
                .filter(|otra| !otra.es_suelta() && !familia.contains(otra))
                .filter(|otra| self.madre_de(otra).is_some_and(|madre| familia.contains(&madre)))
                .cloned()
                .collect();
            if nuevas.is_empty() {
                break;
            }
            familia.extend(nuevas.iter().cloned());
            hijas.extend(nuevas);
        }
        hijas
    }

    /// El diálogo que hay que contestar antes de usar esta ventana (el de más
    /// arriba, si hay varios).
    pub fn dialogo_de(&self, ventana: &Window) -> Option<Window> {
        self.hijas_de(ventana).into_iter().rev().find(|hija| self.es_modal(hija))
    }

    /// Una ventana nueva: si es un diálogo del sistema, es de la ventana que se
    /// estaba usando.
    pub fn adoptar(&mut self, ventana: &Window) {
        self.dialogos.adoptados.retain(|(hija, madre)| hija.alive() && madre.alive());
        self.dialogos.latidos.retain(|(v, cuando)| v.alive() && cuando.elapsed() < LATIDO);
        if ventana.x11_surface().is_some() || ventana.toplevel().is_some_and(|toplevel| toplevel.parent().is_some()) {
            return;
        }
        let (_, app) = ventana.titulo_y_app();
        if !DEL_SISTEMA.contains(&app.as_str()) {
            return;
        }
        // La que se estaba usando: la última que tuvo el teclado sin ser este
        // diálogo (muchos piden el teclado nada más nacer, antes de colocarse)
        let Some(activa) = self.dialogos.usadas.iter().rev().find(|usada| *usada != ventana && usada.alive()).cloned() else {
            return;
        };
        // Un diálogo del sistema no cuelga de otro: cuelga de la misma ventana
        let madre = self
            .dialogos
            .adoptados
            .iter()
            .find(|(hija, _)| hija == &activa)
            .map(|(_, madre)| madre.clone())
            .unwrap_or(activa);
        self.dialogos.adoptados.push((ventana.clone(), madre));
    }

    /// El teclado ha pasado a esta ventana: se apunta como la que se está usando.
    pub fn apuntar_usada(&mut self, foco: &crate::foco::Foco) {
        let Some(ventana) = self.space.elements().find(|ventana| ventana.foco().as_ref() == Some(foco)).cloned() else {
            return;
        };
        let usadas = &mut self.dialogos.usadas;
        usadas.retain(|usada| usada != &ventana && usada.alive());
        usadas.push(ventana);
        if usadas.len() > USADAS {
            usadas.remove(0);
        }
    }

    /// Hace palpitar una ventana un momento.
    pub fn palpitar(&mut self, ventana: &Window) {
        self.dialogos.latidos.retain(|(v, _)| v != ventana);
        if self.efectos.elegido.estilo == kaze_ipc::Estilo::SinEfectos {
            return;
        }
        self.dialogos.latidos.push((ventana.clone(), Instant::now()));
        self.pedir_fotograma();
    }

    /// El tamaño de una ventana en este fotograma por estar palpitando (1.0: el suyo).
    pub fn latido_de(&self, ventana: &Window) -> f64 {
        self.dialogos
            .latidos
            .iter()
            .find(|(v, _)| v == ventana)
            .map_or(1.0, |(_, cuando)| latido(cuando.elapsed().as_secs_f64()))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_latido_empieza_y_acaba_en_su_tamano() {
        assert_eq!(latido(0.0), 1.0);
        assert_eq!(latido(LATIDO.as_secs_f64()), 1.0);
        assert_eq!(latido(5.0), 1.0);
        assert_eq!(latido(-1.0), 1.0);
    }

    #[test]
    fn late_dos_veces_y_la_segunda_menos() {
        let total = LATIDO.as_secs_f64();
        let primero = latido(total * 0.25);
        let medio = latido(total * 0.5);
        let segundo = latido(total * 0.75);
        assert!(primero > 1.015 && primero <= 1.0 + CRECE);
        assert!((medio - 1.0).abs() < 0.001);
        assert!(segundo > 1.0 && segundo < primero);
    }
}
