//! Ahorro de energía: bloquear, apagar la pantalla y suspender tras un rato sin usar
//! el equipo (los minutos se eligen en Configuración → Energía y Pantalla de bloqueo).
//!
//! No cuenta como "sin usar" si una app pide que no (un vídeo, una llamada: por Wayland
//! o, en las apps de navegador, por D-Bus a través de la shell) o si hay algo a
//! pantalla completa (un juego con mando no toca ni el teclado ni el ratón).
//! Con la pantalla bloqueada, la pantalla se apaga al minuto, como en Windows.
//! Cualquier tecla o movimiento del ratón la vuelve a encender.

use std::time::{Duration, Instant};

use crate::{Kaze, ventana::Ventana};

/// Cada cuánto se mira si toca bloquear, apagar o suspender.
pub const REVISION: Duration = Duration::from_secs(5);

/// Con la pantalla bloqueada (y nadie tocando nada), se apaga tras este rato.
const PANTALLA_BLOQUEADA: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Energia {
    /// Apagar la pantalla tras estos minutos (None: nunca)
    pub pantalla: Option<u32>,
    /// Suspender tras estos minutos (None: nunca)
    pub suspender: Option<u32>,
    /// La shell dice que hay apps que piden que no (por D-Bus)
    pub inhibida: bool,
    /// Las pantallas están apagadas
    pub apagada: bool,
    /// Ya hemos pedido suspender en este rato sin actividad (no se repite hasta que vuelvas)
    suspendido: bool,
    /// Cuándo se bloqueó (el minuto de la pantalla bloqueada cuenta desde ahí)
    pub bloqueado_en: Option<Instant>,
    /// La hora en la última revisión, por los dos relojes: el del sistema sigue
    /// corriendo mientras el equipo duerme y el otro no, así se nota que ha despertado
    relojes: Option<(Instant, std::time::SystemTime)>,
}

/// ¿Ha estado el equipo suspendido entre dos revisiones? (el reloj del sistema ha
/// avanzado bastante más que el tiempo que hemos estado despiertos)
pub fn ha_dormido(despierto: Duration, pasado: Duration) -> bool {
    pasado > despierto + Duration::from_secs(4)
}

fn minutos(m: u32) -> Duration {
    Duration::from_secs(m as u64 * 60)
}

impl Kaze {
    /// ¿Alguna app pide que no se apague ni se bloquee?
    fn inactividad_inhibida(&mut self) -> bool {
        self.bloqueo.limpiar_inhibidores();
        self.bloqueo.hay_inhibidores()
            || self.energia.inhibida
            || self.space.elements().any(|v| v.a_pantalla_completa())
    }

    /// Mira cuánto llevas sin tocar nada y bloquea, apaga o suspende si toca.
    pub fn revisar_inactividad(&mut self) {
        let ahora = (Instant::now(), std::time::SystemTime::now());
        if let Some((antes, hora)) = self.energia.relojes.replace(ahora)
            && let Ok(pasado) = ahora.1.duration_since(hora)
            && ha_dormido(ahora.0.duration_since(antes), pasado)
        {
            // El equipo acaba de despertar: cuenta como actividad y se repinta todo
            self.energia.suspendido = false;
            crate::sesion::recuperar(self, "el equipo ha despertado");
            return;
        }
        let bloqueada = self.bloqueo.activo;
        if self.inactividad_inhibida() && !bloqueada {
            // Mientras dure (el vídeo, el juego…), es como si estuvieras usándolo
            self.bloqueo.ultima_actividad = Instant::now();
            return;
        }
        let quieto = self.bloqueo.ultima_actividad.elapsed();

        // 1. Bloquear
        if !bloqueada && let Some(m) = self.bloqueo.minutos && quieto >= minutos(m) {
            self.bloquear();
            return;
        }

        // 2. Apagar la pantalla. Bloqueada: al minuto de bloquear (o de la última tecla)
        if !self.energia.apagada {
            let apagar = match (bloqueada, self.energia.pantalla) {
                (_, None) => false,
                (true, Some(m)) => {
                    let desde = self.energia.bloqueado_en.map_or(quieto, |b| b.elapsed().min(quieto));
                    desde >= minutos(m).min(PANTALLA_BLOQUEADA)
                }
                (false, Some(m)) => quieto >= minutos(m),
            };
            if apagar {
                self.apagar_pantallas();
            }
        }

        // 3. Suspender (nunca si una app lo pide, aunque esté bloqueada)
        if let Some(m) = self.energia.suspender
            && !self.energia.suspendido
            && quieto >= minutos(m)
            && !self.inactividad_inhibida()
        {
            self.energia.suspendido = true;
            println!("Kaze: {m} min sin usar el equipo: suspendo");
            // logind decide si se puede (y avisa a la shell, que bloquea antes)
            if let Ok(mut hijo) = std::process::Command::new("systemctl").arg("suspend").spawn() {
                std::thread::spawn(move || hijo.wait());
            }
        }
    }

    /// Se ha usado el teclado o el ratón: la pantalla se enciende si estaba apagada.
    pub fn hay_actividad(&mut self) {
        self.bloqueo.ultima_actividad = Instant::now();
        self.energia.suspendido = false;
        if self.energia.apagada {
            self.encender_pantallas();
        }
    }

    pub fn apagar_pantallas(&mut self) {
        if self.energia.apagada {
            return;
        }
        self.energia.apagada = true;
        if self.sesion.is_some() {
            crate::sesion::apagar_pantallas(self);
        } else {
            // Dentro de una ventana no hay pantalla que apagar
            println!("Kaze: (en ventana) aquí se apagaría la pantalla");
        }
    }

    pub fn encender_pantallas(&mut self) {
        if !self.energia.apagada {
            return;
        }
        self.energia.apagada = false;
        if self.sesion.is_some() {
            crate::sesion::encender_pantallas(self);
        } else {
            println!("Kaze: (en ventana) aquí se encendería la pantalla");
        }
        self.pedir_fotograma();
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_nota_que_el_equipo_ha_dormido() {
        let s = Duration::from_secs;
        assert!(!ha_dormido(s(5), s(5)));
        assert!(!ha_dormido(s(5), s(7)));
        assert!(ha_dormido(s(5), s(60)));
        assert!(ha_dormido(Duration::from_millis(200), s(3600)));
        // Un cambio de hora hacia atrás no cuenta
        assert!(!ha_dormido(s(5), s(0)));
    }
}
