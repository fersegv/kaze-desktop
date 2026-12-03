//! Apunta en el registro de la sesión qué pasa en el servidor X alrededor de los
//! menús de las apps X11 (Steam, juegos, Wine…): cuándo sale cada uno, quién
//! tiene el teclado y cuándo se va. Esos menús son ventanas sueltas que la app
//! coloca y enfoca por su cuenta; cuando uno se cierra solo o no deja pulsar,
//! aquí queda escrito qué ha visto la app justo antes.
//!
//! Solo se escribe durante unos segundos después de que salga un menú.

use std::{
    collections::HashMap,
    sync::atomic::{AtomicU32, AtomicU64, Ordering},
    time::{Duration, Instant},
};

use smithay::reexports::x11rb::{
    self,
    connection::Connection,
    protocol::{
        Event,
        xproto::{
            AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask, NotifyDetail, NotifyMode, Window,
        },
    },
    rust_connection::RustConnection,
};

/// Cuánto se sigue apuntando después de que salga un menú.
const RATO: Duration = Duration::from_secs(3);

static INICIO: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
static HASTA: AtomicU64 = AtomicU64::new(0);
/// La ventana suelta (un menú) que tiene ahora el teclado en el servidor X, o 0.
/// Las apps se lo dan a sus menús sin pasar por Kaze, y solo así se sabe.
static CON_TECLADO: AtomicU32 = AtomicU32::new(0);

/// ¿Tiene el teclado un menú suelto de alguna app X11?
pub fn menu_con_teclado() -> bool {
    CON_TECLADO.load(Ordering::Relaxed) != 0
}

fn sin_teclado(ventana: Window) {
    let _ = CON_TECLADO.compare_exchange(ventana, 0, Ordering::Relaxed, Ordering::Relaxed);
}

fn ahora() -> u64 {
    INICIO.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Acaba de salir un menú: se apunta lo que pase durante un rato.
pub fn interesa() {
    HASTA.store(ahora() + RATO.as_millis() as u64, Ordering::Relaxed);
}

/// Deja una línea en el registro si hay un menú reciente.
pub fn nota(texto: std::fmt::Arguments<'_>) {
    let ahora = ahora();
    if ahora < HASTA.load(Ordering::Relaxed) {
        println!("Kaze X11 {ahora}: {texto}");
    }
}

/// Empieza a mirar el servidor X de Kaze (en `:0`, `:1`…).
pub fn vigilar(pantalla: String) {
    std::thread::spawn(move || {
        if let Err(error) = mirar(&pantalla) {
            eprintln!("Kaze: el registro de X11 se ha parado: {error}");
        }
    });
}

fn seguir(conn: &RustConnection, ventana: Window) {
    let mascara = EventMask::FOCUS_CHANGE | EventMask::STRUCTURE_NOTIFY;
    let _ = conn.change_window_attributes(ventana, &ChangeWindowAttributesAux::new().event_mask(mascara));
}

fn clase(conn: &RustConnection, ventana: Window) -> String {
    conn.get_property(false, ventana, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 64)
        .ok()
        .and_then(|respuesta| respuesta.reply().ok())
        .map(|propiedad| {
            String::from_utf8_lossy(&propiedad.value).split('\0').rfind(|parte| !parte.is_empty()).unwrap_or("").to_string()
        })
        .unwrap_or_default()
}

fn mirar(pantalla: &str) -> Result<(), Box<dyn std::error::Error>> {
    let (conn, numero) = x11rb::connect(Some(pantalla))?;
    let raiz = conn.setup().roots[numero].root;
    conn.change_window_attributes(raiz, &ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY))?;
    for hija in conn.query_tree(raiz)?.reply()?.children {
        seguir(&conn, hija);
    }
    conn.flush()?;

    let mut sueltas: HashMap<Window, u64> = HashMap::new();
    let mut clases: HashMap<Window, String> = HashMap::new();
    loop {
        let evento = conn.wait_for_event()?;
        let mut nombre = |ventana: Window| -> String {
            let clase = clases.entry(ventana).or_insert_with(|| clase(&conn, ventana));
            format!("{ventana:#x} «{clase}»")
        };
        match evento {
            Event::CreateNotify(creada) if creada.parent == raiz => {
                seguir(&conn, creada.window);
                conn.flush()?;
            }
            Event::MapNotify(mapa) if mapa.event == raiz && mapa.override_redirect => {
                interesa();
                sueltas.insert(mapa.window, ahora());
                let zona = conn.get_geometry(mapa.window)?.reply().ok();
                let zona = zona.map(|z| format!("{}x{}+{}+{}", z.width, z.height, z.x, z.y)).unwrap_or_default();
                nota(format_args!("sale la suelta {} {zona}", nombre(mapa.window)));
            }
            Event::UnmapNotify(fuera) if fuera.event == raiz => {
                sin_teclado(fuera.window);
                if let Some(desde) = sueltas.remove(&fuera.window) {
                    nota(format_args!("se va la suelta {} a los {} ms", nombre(fuera.window), ahora().saturating_sub(desde)));
                }
            }
            Event::ConfigureNotify(cambio) if cambio.event == cambio.window => {
                nota(format_args!(
                    "{} queda en {}x{}+{}+{}{}",
                    nombre(cambio.window),
                    cambio.width,
                    cambio.height,
                    cambio.x,
                    cambio.y,
                    if cambio.response_type & 0x80 != 0 { " (aviso del gestor)" } else { "" }
                ));
            }
            Event::FocusIn(foco) => {
                if sueltas.contains_key(&foco.event) && !matches!(foco.detail, NotifyDetail::POINTER) {
                    CON_TECLADO.store(foco.event, Ordering::Relaxed);
                }
                nota(format_args!("el teclado entra en {} ({:?}, {:?})", nombre(foco.event), foco.mode, foco.detail));
            }
            Event::FocusOut(foco) => {
                if !matches!(foco.mode, NotifyMode::GRAB | NotifyMode::WHILE_GRABBED) {
                    sin_teclado(foco.event);
                }
                nota(format_args!("el teclado sale de {} ({:?}, {:?})", nombre(foco.event), foco.mode, foco.detail));
            }
            Event::DestroyNotify(destruida) => {
                sin_teclado(destruida.window);
                sueltas.remove(&destruida.window);
                clases.remove(&destruida.window);
            }
            _ => {}
        }
    }
}
