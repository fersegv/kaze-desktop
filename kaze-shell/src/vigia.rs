//! Apunta en el registro de la sesión cuándo la barra se queda parada (sin
//! atender al compositor) y en qué estaba esperando. Si se queda parada mucho
//! rato, el compositor deja de esperarla y la barra desaparece un momento.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use gtk::glib;

/// A partir de aquí, se apunta.
const PARADA: Duration = Duration::from_millis(700);

pub fn vigilar() {
    let inicio = Instant::now();
    let latido = Arc::new(AtomicU64::new(0));
    let para_latir = latido.clone();
    glib::timeout_add_local(Duration::from_millis(50), move || {
        para_latir.store(inicio.elapsed().as_millis() as u64, Ordering::Relaxed);
        glib::ControlFlow::Continue
    });
    let principal = std::process::id();
    std::thread::spawn(move || {
        let mut avisada: Option<u64> = None;
        loop {
            std::thread::sleep(Duration::from_millis(200));
            let ahora = inicio.elapsed().as_millis() as u64;
            let ultimo = latido.load(Ordering::Relaxed);
            let parada = ahora.saturating_sub(ultimo);
            match avisada {
                None if parada >= PARADA.as_millis() as u64 => {
                    let espera = std::fs::read_to_string(format!("/proc/self/task/{principal}/wchan")).unwrap_or_default();
                    eprintln!(
                        "Kaze Shell: parada a los {:.1} s de arrancar (esperando en «{}»)",
                        ultimo as f64 / 1000.0,
                        espera.trim()
                    );
                    avisada = Some(ultimo);
                }
                Some(desde) if ultimo > desde => {
                    eprintln!("Kaze Shell: vuelve a responder tras {} ms parada", ultimo - desde);
                    avisada = None;
                }
                _ => {}
            }
        }
    });
}
