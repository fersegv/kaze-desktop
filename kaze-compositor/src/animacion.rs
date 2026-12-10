//! Animaciones de Kaze.
//!
//! Todo lo que se mueve en Kaze usa física de muelle: en vez de ir de A a B en
//! línea recta, las cosas "llegan" con inercia y un rebote mínimo. Es lo que
//! hace que un sistema se sienta vivo y fluido (iOS y macOS hacen lo mismo).

use std::{
    f64::consts::PI,
    time::{Duration, Instant},
};

use smithay::desktop::{Space, Window};

use crate::{efectos::Animacion, ventana::Ventana};

/// Cuánto dura como mucho la animación de abrir una ventana.
const DURACION_APERTURA: Duration = Duration::from_millis(700);
/// Tamaño con el que aparece una ventana nueva (0.9 = al 90%) antes de crecer.
const ESCALA_INICIAL: f64 = 0.90;
/// Lo que tarda una ventana nueva en volverse opaca, en segundos.
const TIEMPO_FUNDIDO: f64 = 0.16;
/// Muelle de apertura: frecuencia (más alto = más rápido) y amortiguación
/// (1.0 = sin rebote, valores menores = más rebote).
const MUELLE_FRECUENCIA_HZ: f64 = 2.4;
const MUELLE_AMORTIGUACION: f64 = 0.62;
/// La apertura corta (estilo sencillo, modo ligero, con batería o jugando).
const APERTURA_CORTA: Duration = Duration::from_millis(140);
const ESCALA_CORTA: f64 = 0.97;

/// Posición de un muelle amortiguado que sale de 0 y se asienta en 1.
/// `t` es el tiempo en segundos desde que empezó el movimiento.
pub fn muelle(t: f64, frecuencia_hz: f64, amortiguacion: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    let w0 = 2.0 * PI * frecuencia_hz;
    let z = amortiguacion.clamp(0.01, 0.999);
    let raiz = (1.0 - z * z).sqrt();
    let wd = w0 * raiz;
    let envolvente = (-z * w0 * t).exp();
    1.0 - envolvente * ((wd * t).cos() + (z / raiz) * (wd * t).sin())
}

/// Curva suave de 0 a 1 (empieza y acaba despacio).
fn suave(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Cómo hay que pintar una ventana en este fotograma.
pub struct Estado {
    /// 0.0 = invisible, 1.0 = opaca
    pub opacidad: f32,
    /// 1.0 = tamaño real
    pub escala: f64,
    /// true solo en el primer fotograma en que la ventana tiene contenido
    pub recien_abierta: bool,
}

/// Recuerda cuándo apareció cada ventana para animar su entrada.
#[derive(Default)]
pub struct Aperturas {
    ventanas: Vec<(Window, Instant)>,
}

impl Aperturas {
    /// Devuelve el estado de una ventana en este fotograma.
    /// La primera vez que vemos una ventana con contenido, empieza su animación.
    pub fn progreso(&mut self, ventana: &Window, animacion: Animacion) -> Estado {
        // Los menús sueltos de X11 salen tal cual, sin animación
        if ventana.es_suelta() {
            return Estado { opacidad: 1.0, escala: 1.0, recien_abierta: false };
        }
        let inicio = match self.ventanas.iter().find(|(v, _)| v == ventana) {
            Some((_, inicio)) => *inicio,
            None => {
                // Aún no ha pintado nada: no la mostramos todavía (en X11, la ventana
                // existe antes de tener su superficie Wayland)
                let sin_imagen = ventana.geometry().size.is_empty()
                    || (ventana.es_x11() && ventana.superficie().is_none());
                if sin_imagen {
                    return Estado { opacidad: 0.0, escala: ESCALA_INICIAL, recien_abierta: false };
                }
                let ahora = Instant::now();
                self.ventanas.push((ventana.clone(), ahora));
                return Estado { opacidad: 0.0, escala: ESCALA_INICIAL, recien_abierta: true };
            }
        };

        let t = inicio.elapsed();
        let dura = match animacion {
            Animacion::Completa => DURACION_APERTURA,
            Animacion::Corta => APERTURA_CORTA,
            Animacion::Ninguna => Duration::ZERO,
        };
        if t >= dura {
            return Estado { opacidad: 1.0, escala: 1.0, recien_abierta: false };
        }
        let t = t.as_secs_f64();
        if animacion == Animacion::Corta {
            // Sin rebote: aparece y se asienta a la vez
            let avance = suave(t / APERTURA_CORTA.as_secs_f64());
            return Estado {
                opacidad: avance as f32,
                escala: ESCALA_CORTA + (1.0 - ESCALA_CORTA) * avance,
                recien_abierta: false,
            };
        }
        let opacidad = suave(t / TIEMPO_FUNDIDO) as f32;
        let escala = ESCALA_INICIAL
            + (1.0 - ESCALA_INICIAL) * muelle(t, MUELLE_FRECUENCIA_HZ, MUELLE_AMORTIGUACION);
        Estado { opacidad, escala, recien_abierta: false }
    }

    /// Una ventana que vuelve a la pantalla (estaba minimizada): se anima al
    /// aparecer, pero no es nueva (no hay que colocarla).
    pub fn reaparece(&mut self, ventana: &Window) {
        self.ventanas.retain(|(v, _)| v != ventana);
        self.ventanas.push((ventana.clone(), Instant::now()));
    }

    /// Olvida las ventanas que ya se han cerrado.
    pub fn limpiar(&mut self, space: &Space<Window>) {
        self.ventanas
            .retain(|(v, _)| space.elements().any(|e| e == v));
    }
}

#[cfg(test)]
mod pruebas {
    use super::{muelle, suave};

    #[test]
    fn la_apertura_corta_no_se_pasa() {
        let maximo = (0..=100).map(|paso| suave(paso as f64 / 100.0)).fold(0.0, f64::max);
        assert!(maximo <= 1.0);
        assert_eq!(suave(1.0), 1.0);
    }

    #[test]
    fn el_muelle_empieza_en_cero_y_acaba_en_uno() {
        assert_eq!(muelle(0.0, 2.4, 0.62), 0.0);
        assert!((muelle(3.0, 2.4, 0.62) - 1.0).abs() < 0.001);
    }

    #[test]
    fn el_muelle_rebota_un_poco() {
        let maximo = (0..700)
            .map(|ms| muelle(ms as f64 / 1000.0, 2.4, 0.62))
            .fold(0.0, f64::max);
        assert!(maximo > 1.0 && maximo < 1.1, "rebote: {maximo}");
    }
}
