//! Precalentado: al poco de entrar, y sin estorbar, se dejan leídas del disco las
//! apps que casi seguro vas a abrir (las fijadas a la barra y las que más usas).
//! Así se abren rápido desde el primer clic, y no solo a partir del segundo.
//!
//! Solo lee archivos (el sistema los guarda en la memoria que sobra y los suelta
//! si hace falta). Con poca memoria o con batería no se hace.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use gtk::glib;

use crate::apps::App;

/// Cuántas apps, además de las fijadas a la barra.
const MAS_USADAS: usize = 4;
/// Con menos memoria que esta, mejor no llenar nada de antemano.
const MEMORIA_MINIMA: u64 = 6 * 1024 * 1024 * 1024;
const TOPE: u64 = 3 * 1024 * 1024 * 1024;
const ARCHIVO_MAXIMO: u64 = 400 * 1024 * 1024;
/// Lo que no se lee al abrir una app
const SOBRAN: [&str; 6] = ["/share/locale/", "/share/doc/", "/share/man/", "/share/help/", "/include/", "/debug/"];

fn archivo_usos() -> PathBuf {
    kaze_ui::sistema::carpeta_config().join("usos.json")
}

fn leer_usos() -> HashMap<String, u64> {
    std::fs::read_to_string(archivo_usos())
        .ok()
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default()
}

/// Una app que se acaba de abrir: cuenta para saber cuáles usas más.
pub fn apuntar_uso(id: &str) {
    ULTIMA_APERTURA.store(reloj(), std::sync::atomic::Ordering::Relaxed);
    let mut usos = leer_usos();
    *usos.entry(id.to_string()).or_insert(0) += 1;
    let ruta = archivo_usos();
    if let Some(carpeta) = ruta.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    if let Ok(texto) = serde_json::to_string(&usos) {
        let _ = std::fs::write(ruta, texto);
    }
}

/// Las apps a precalentar: las fijadas (en su orden) y luego las más usadas.
pub fn elegir(fijadas: &[String], usos: &HashMap<String, u64>, mas_usadas: usize) -> Vec<String> {
    let mut elegidas: Vec<String> = fijadas.to_vec();
    let mut resto: Vec<(&String, &u64)> = usos.iter().filter(|(id, _)| !fijadas.contains(id)).collect();
    resto.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    elegidas.extend(resto.into_iter().take(mas_usadas).map(|(id, _)| id.clone()));
    elegidas
}

/// Lo que se puede dejar leído: una parte de la memoria libre, y nada en equipos justos.
pub fn presupuesto(meminfo: &str) -> u64 {
    let dato = |nombre: &str| {
        meminfo
            .lines()
            .find_map(|linea| linea.strip_prefix(nombre))
            .and_then(|resto| resto.split_whitespace().next()?.parse::<u64>().ok())
            .map(|kb| kb * 1024)
            .unwrap_or(0)
    };
    if dato("MemTotal:") < MEMORIA_MINIMA {
        return 0;
    }
    (dato("MemAvailable:") / 4).min(TOPE)
}

fn con_bateria() -> bool {
    let Ok(fuentes) = std::fs::read_dir("/sys/class/power_supply") else { return false };
    let mut hay_bateria = false;
    let mut enchufado = false;
    for fuente in fuentes.flatten() {
        let ruta = fuente.path();
        match std::fs::read_to_string(ruta.join("type")).unwrap_or_default().trim() {
            "Battery" => hay_bateria = true,
            "Mains" | "USB" => enchufado |= std::fs::read_to_string(ruta.join("online")).is_ok_and(|t| t.trim() == "1"),
            _ => {}
        }
    }
    hay_bateria && !enchufado
}

/// La plataforma que usa una app de Flatpak, tal como la dice su ficha
/// (`runtime=org.freedesktop.Platform/x86_64/24.08`).
pub fn plataforma(metadata: &str) -> Option<String> {
    metadata.lines().find_map(|linea| linea.trim().strip_prefix("runtime=")).map(|t| t.trim().to_string())
}

fn instalaciones_flatpak() -> Vec<PathBuf> {
    let mut carpetas = vec![PathBuf::from("/var/lib/flatpak")];
    if let Some(casa) = std::env::var_os("HOME") {
        carpetas.push(PathBuf::from(casa).join(".local/share/flatpak"));
    }
    carpetas
}

/// Dónde están en el disco los archivos de una app (primero lo suyo, luego lo
/// que comparte con otras).
fn carpetas_de(app: &App) -> Vec<PathBuf> {
    let programa = app.programa();
    let mut carpetas = Vec::new();
    for base in instalaciones_flatpak() {
        let activa = base.join("app").join(&programa).join("current/active");
        if !activa.is_dir() {
            continue;
        }
        carpetas.push(activa.join("files"));
        if let Some(plataforma) = std::fs::read_to_string(activa.join("metadata")).ok().as_deref().and_then(plataforma) {
            for otra in instalaciones_flatpak() {
                carpetas.push(otra.join("runtime").join(&plataforma).join("active/files/lib"));
            }
        }
    }
    if carpetas.is_empty()
        && let Some(binario) = std::env::var_os("PATH")
            .into_iter()
            .flat_map(|rutas| std::env::split_paths(&rutas).collect::<Vec<_>>())
            .map(|carpeta| carpeta.join(&programa))
            .find(|ruta| ruta.is_file())
    {
        carpetas.push(binario);
    }
    carpetas
}

fn recoger(ruta: &Path, queda: &mut u64, archivos: &mut Vec<PathBuf>) {
    if *queda == 0 {
        return;
    }
    let Ok(datos) = std::fs::symlink_metadata(ruta) else { return };
    if datos.is_file() {
        let texto = ruta.to_string_lossy();
        if datos.len() <= ARCHIVO_MAXIMO && !SOBRAN.iter().any(|sobra| texto.contains(sobra)) {
            *queda = queda.saturating_sub(datos.len());
            archivos.push(ruta.to_path_buf());
        }
    } else if datos.is_dir()
        && let Ok(dentro) = std::fs::read_dir(ruta)
    {
        for entrada in dentro.flatten() {
            recoger(&entrada.path(), queda, archivos);
        }
    }
}

fn leer(apps: Vec<App>) {
    let mut queda = presupuesto(&std::fs::read_to_string("/proc/meminfo").unwrap_or_default());
    if queda == 0 || con_bateria() {
        return;
    }
    let mut archivos = Vec::new();
    for app in &apps {
        for carpeta in carpetas_de(app) {
            recoger(&carpeta, &mut queda, &mut archivos);
        }
    }
    if archivos.is_empty() {
        return;
    }
    // De pocos en pocos y con la prioridad más baja de disco y de procesador. Si
    // se abre una app, se para: lo que has pedido tú va antes que lo que quizá pidas
    for tanda in archivos.chunks(TANDA) {
        while recien_abierta() {
            std::thread::sleep(Duration::from_secs(1));
        }
        let leido = Command::new("ionice")
            .args(["-c", "3", "nice", "-n", "19", "cat", "--"])
            .args(tanda)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if leido.is_err() {
            return;
        }
    }
}

/// Cuántos archivos se leen de una vez.
const TANDA: usize = 24;
/// Tras abrir una app, el disco es suyo durante este rato.
const RESPIRO: Duration = Duration::from_secs(12);

/// Cuándo se abrió la última app (en milisegundos desde que arrancó la barra).
static ULTIMA_APERTURA: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);

fn reloj() -> u64 {
    static INICIO: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    INICIO.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// Si hay que esperar: se abrió una app en `ultima` y aún no ha pasado el respiro.
pub fn toca_esperar(ultima: u64, ahora: u64) -> bool {
    ultima != u64::MAX && ahora.saturating_sub(ultima) < RESPIRO.as_millis() as u64
}

fn recien_abierta() -> bool {
    toca_esperar(ULTIMA_APERTURA.load(std::sync::atomic::Ordering::Relaxed), reloj())
}

/// Una vez por sesión, un rato después de entrar.
pub fn arrancar(fijadas: Vec<String>) {
    let marca = glib::user_runtime_dir().join("kaze-precalentado");
    if marca.exists() {
        return;
    }
    glib::timeout_add_local_once(Duration::from_secs(8), move || {
        let elegidas = elegir(&fijadas, &leer_usos(), MAS_USADAS);
        let instaladas = crate::ventanas::instaladas();
        let apps: Vec<App> =
            elegidas.iter().filter_map(|id| instaladas.iter().find(|app| &app.id == id).cloned()).collect();
        std::thread::spawn(move || {
            leer(apps);
            // Hecho: si la barra se reinicia, no se repite
            let _ = std::fs::write(marca, "");
        });
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn primero_las_fijadas_y_luego_las_mas_usadas() {
        let fijadas = vec!["kaze:archivos".to_string(), "com.google.Chrome".to_string()];
        let usos: HashMap<String, u64> = [
            ("com.google.Chrome", 50),
            ("com.discordapp.Discord", 20),
            ("com.spotify.Client", 30),
            ("org.kde.konsole", 5),
        ]
        .into_iter()
        .map(|(id, n)| (id.to_string(), n))
        .collect();
        assert_eq!(
            elegir(&fijadas, &usos, 2),
            ["kaze:archivos", "com.google.Chrome", "com.spotify.Client", "com.discordapp.Discord"]
        );
        assert_eq!(elegir(&[], &HashMap::new(), 4), Vec::<String>::new());
    }

    #[test]
    fn al_abrir_una_app_se_le_deja_el_disco() {
        assert!(!toca_esperar(u64::MAX, 5_000));
        assert!(toca_esperar(4_000, 5_000));
        assert!(toca_esperar(4_000, 15_999));
        assert!(!toca_esperar(4_000, 16_000));
    }

    #[test]
    fn con_poca_memoria_no_se_precalienta() {
        assert_eq!(presupuesto("MemTotal:  4000000 kB\nMemAvailable:  3000000 kB\n"), 0);
        let libre = presupuesto("MemTotal:  24000000 kB\nMemFree: 1 kB\nMemAvailable:  20000000 kB\n");
        assert_eq!(libre, TOPE);
        assert_eq!(presupuesto("MemTotal:  8000000 kB\nMemAvailable:  4000000 kB\n"), 1000000 * 1024);
        assert_eq!(presupuesto(""), 0);
    }

    #[test]
    fn la_plataforma_de_una_app_de_flatpak() {
        let ficha = "[Application]\nname=com.google.Chrome\nruntime=org.freedesktop.Platform/x86_64/24.08\nsdk=x\n";
        assert_eq!(plataforma(ficha).as_deref(), Some("org.freedesktop.Platform/x86_64/24.08"));
        assert_eq!(plataforma("[Application]\nname=x\n"), None);
    }
}
