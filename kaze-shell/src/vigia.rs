//! Apunta en el registro de la sesión cuándo la barra se queda parada (sin
//! atender al compositor) y qué estaba haciendo. Si se queda parada mucho
//! rato, el compositor deja de esperarla y la barra desaparece un momento.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use gtk::glib;

/// A partir de aquí, se apunta.
const PARADA: Duration = Duration::from_millis(300);

/// Un paso que tarda más que esto también se apunta, aunque no llegue a parada.
const LENTO: Duration = Duration::from_millis(150);
const SIN_APUNTAR: &str = "algo sin apuntar";

/// Lo último que se ha puesto a hacer la shell, y desde cuándo.
static PASO: Mutex<(&'static str, Option<Instant>)> = Mutex::new(("arrancar", None));

/// Deja dicho qué se va a hacer ahora, por si se queda parada en ello.
pub fn paso(nombre: &'static str) {
    let Ok(mut paso) = PASO.lock() else { return };
    let (anterior, desde) = *paso;
    if anterior != SIN_APUNTAR
        && let Some(tardado) = desde.map(|desde| desde.elapsed())
        && tardado >= LENTO
    {
        eprintln!("Kaze Shell: {anterior} ha llevado {} ms", tardado.as_millis());
    }
    *paso = (nombre, Some(Instant::now()));
}

pub fn vigilar() {
    let inicio = Instant::now();
    let latido = Arc::new(AtomicU64::new(0));
    let para_latir = latido.clone();
    glib::timeout_add_local(Duration::from_millis(50), move || {
        para_latir.store(inicio.elapsed().as_millis() as u64, Ordering::Relaxed);
        paso(SIN_APUNTAR);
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
                    let haciendo = PASO.lock().map(|paso| paso.0).unwrap_or_default();
                    eprintln!(
                        "Kaze Shell: parada a los {:.1} s de arrancar ({haciendo}, {})",
                        ultimo as f64 / 1000.0,
                        estado(principal)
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

/// Si el hilo de la shell está calculando o esperando al disco o a otro programa.
fn estado(hilo: u32) -> &'static str {
    let ficha = std::fs::read_to_string(format!("/proc/self/task/{hilo}/stat")).unwrap_or_default();
    match ficha.rsplit(')').next().and_then(|resto| resto.split_whitespace().next()) {
        Some("R") => "calculando",
        Some("D") => "esperando al disco",
        Some("S") => "esperando",
        _ => "sin saber en qué",
    }
}
