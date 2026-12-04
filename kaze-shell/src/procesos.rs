//! Qué está abierto en el equipo, contado por apps y no por procesos sueltos.
//!
//! Una app suele ser muchos procesos (un navegador, decenas). Aquí se juntan
//! todos los de cada app, con su nombre y su icono, y lo que no es de ninguna app
//! (el propio Kaze, el sonido, los servicios) va aparte como "Sistema". Así no
//! hay nombres raros que no se sabe qué son ni miedo a cerrar lo que no toca.
//!
//! - Las apps de Flatpak se reconocen porque el sistema mete todos sus procesos
//!   en un grupo con el nombre de la app.
//! - Las demás, por el árbol: todo lo que cuelga del programa que se abrió.

use std::{
    collections::{HashMap, HashSet},
    os::unix::fs::MetadataExt,
    time::Duration,
};

use gtk::glib;

use crate::{apps::App, ventanas};

/// Programas que son parte del sistema aunque cuelguen de la sesión.
const DEL_SISTEMA: [&str; 24] = [
    "Xwayland",
    "kaze-shell",
    "kaze-compositor",
    "kaze-portal",
    "systemd",
    "(sd-pam)",
    "dbus-daemon",
    "dbus-broker",
    "dbus-broker-lau",
    "xdg-dbus-proxy",
    "flatpak-spawn",
    "timeout",
    "pipewire",
    "pipewire-pulse",
    "wireplumber",
    "gnome-keyring-d",
    "xdg-desktop-por",
    "xdg-document-po",
    "xdg-permission-",
    "at-spi-bus-laun",
    "at-spi2-registr",
    "wf-recorder",
    "ssh-agent",
    "gpg-agent",
];

/// Un proceso, con lo que hace falta saber de él.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Proceso {
    pub pid: u32,
    pub padre: u32,
    /// El nombre corto que le da el sistema ("chrome", "steam")
    pub nombre: String,
    /// El programa con que se abrió, sin la ruta
    pub programa: String,
    /// Tiempo de procesador gastado desde que arrancó (en "tics")
    pub tics: u64,
    /// Memoria que es solo suya, en bytes
    pub memoria: u64,
    /// El grupo en que lo tiene el sistema
    pub cgroup: String,
}

/// De quién es un grupo de procesos.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Clave {
    /// Una app instalada (su identificador)
    App(String),
    /// Una app de Flatpak que no está en la lista de instaladas
    Flatpak(String),
    /// Un programa suelto (el proceso del que cuelga todo)
    Programa(u32),
    Sistema,
}

/// Una app (o el sistema) con todos sus procesos.
#[derive(Debug, Clone, PartialEq)]
pub struct Grupo {
    pub clave: Clave,
    pub nombre: String,
    pub icono: String,
    pub pids: Vec<u32>,
    pub tics: u64,
    pub memoria: u64,
    /// Si es de Flatpak, su identificador (para cerrarla bien)
    pub flatpak: Option<String>,
}

/// "…/app-flatpak-com.valvesoftware.Steam-12345.scope" → "com.valvesoftware.Steam"
pub fn flatpak_de(cgroup: &str) -> Option<String> {
    let unidad = cgroup.rsplit('/').find(|parte| parte.starts_with("app-flatpak-"))?;
    let resto = unidad.strip_prefix("app-flatpak-")?.strip_suffix(".scope")?;
    let (id, numero) = resto.rsplit_once('-')?;
    (!id.is_empty() && !numero.is_empty() && numero.chars().all(|c| c.is_ascii_digit()))
        .then(|| id.replace("\\x2d", "-"))
}

/// ¿Es un servicio del sistema? (su grupo acaba en un `.service` que no es una app)
fn es_servicio(cgroup: &str) -> bool {
    cgroup
        .rsplit('/')
        .find(|parte| parte.ends_with(".service") || parte.ends_with(".scope"))
        .is_some_and(|unidad| unidad.ends_with(".service") && !unidad.starts_with("app-") && !unidad.starts_with("user@"))
}

/// Lee `/proc/<pid>/stat`: (nombre, padre, tics de procesador).
pub fn analizar_stat(texto: &str) -> Option<(String, u32, u64)> {
    // El nombre va entre paréntesis y puede llevar espacios y paréntesis
    let (abre, cierra) = (texto.find('(')?, texto.rfind(')')?);
    let nombre = texto.get(abre + 1..cierra)?.to_string();
    let campos: Vec<&str> = texto.get(cierra + 1..)?.split_whitespace().collect();
    // Tras el nombre: estado, padre, …; el tiempo de usuario y de sistema son el 12.º y 13.º
    let padre = campos.get(1)?.parse().ok()?;
    let tics = campos.get(11)?.parse::<u64>().ok()? + campos.get(12)?.parse::<u64>().ok()?;
    Some((nombre, padre, tics))
}

fn leer_proceso(pid: u32) -> Option<Proceso> {
    let carpeta = format!("/proc/{pid}");
    let (nombre, padre, tics) = analizar_stat(&std::fs::read_to_string(format!("{carpeta}/stat")).ok()?)?;
    let memoria = std::fs::read_to_string(format!("{carpeta}/statm"))
        .ok()
        .and_then(|texto| {
            let mut campos = texto.split_whitespace().skip(1).filter_map(|campo| campo.parse::<u64>().ok());
            let (residente, compartida) = (campos.next()?, campos.next()?);
            Some(residente.saturating_sub(compartida) * 4096)
        })
        .unwrap_or(0);
    let cgroup = std::fs::read_to_string(format!("{carpeta}/cgroup"))
        .ok()
        .and_then(|texto| texto.lines().find_map(|linea| linea.strip_prefix("0::").map(str::to_string)))
        .unwrap_or_default();
    let programa = std::fs::read(format!("{carpeta}/cmdline"))
        .ok()
        .and_then(|bytes| {
            let primero = bytes.split(|byte| *byte == 0).next()?;
            let texto = String::from_utf8_lossy(primero);
            Some(texto.rsplit('/').next().unwrap_or(&texto).to_string())
        })
        .unwrap_or_default();
    Some(Proceso { pid, padre, nombre, programa, tics, memoria, cgroup })
}

/// Todos los procesos de tu usuario.
pub fn leer() -> Vec<Proceso> {
    let Ok(yo) = std::fs::metadata("/proc/self").map(|datos| datos.uid()) else { return Vec::new() };
    let Ok(carpeta) = std::fs::read_dir("/proc") else { return Vec::new() };
    carpeta
        .flatten()
        .filter_map(|entrada| {
            let pid: u32 = entrada.file_name().to_str()?.parse().ok()?;
            (entrada.metadata().ok()?.uid() == yo).then_some(pid)
        })
        .filter_map(leer_proceso)
        // Los hilos del propio núcleo no son programas
        .filter(|proceso| proceso.pid != 2 && proceso.padre != 2)
        .collect()
}

fn nombre_bonito(texto: &str) -> String {
    let texto = texto.trim_end_matches(".exe").trim_end_matches("-bin");
    let mut letras = texto.chars();
    match letras.next() {
        Some(primera) => primera.to_uppercase().chain(letras).collect(),
        None => "Programa".into(),
    }
}

/// Junta los procesos por apps. `shell` es el proceso de la barra de tareas (de
/// él cuelgan las apps que abres); lo que no es de ninguna app va en "Sistema",
/// que siempre sale el último.
pub fn agrupar(procesos: &[Proceso], apps: &[App], shell: u32) -> Vec<Grupo> {
    let por_pid: HashMap<u32, &Proceso> = procesos.iter().map(|proceso| (proceso.pid, proceso)).collect();
    // De la shell hacia arriba: lo que arrancó la sesión es sistema
    let mut arranque: HashSet<u32> = HashSet::new();
    let mut actual = shell;
    while let Some(proceso) = por_pid.get(&actual) {
        if !arranque.insert(actual) {
            break;
        }
        actual = proceso.padre;
    }
    let lanzador = |proceso: &Proceso| arranque.contains(&proceso.pid) || proceso.nombre == "systemd";

    let mut grupos: Vec<Grupo> = Vec::new();
    let mut anadir = |clave: Clave, nombre: String, icono: String, flatpak: Option<String>, proceso: &Proceso| {
        let indice = match grupos.iter().position(|grupo| grupo.clave == clave) {
            Some(indice) => indice,
            None => {
                grupos.push(Grupo { clave, nombre, icono, pids: Vec::new(), tics: 0, memoria: 0, flatpak });
                grupos.len() - 1
            }
        };
        let grupo = &mut grupos[indice];
        grupo.pids.push(proceso.pid);
        grupo.tics += proceso.tics;
        grupo.memoria += proceso.memoria;
    };
    let sistema = || (Clave::Sistema, "Sistema".to_string(), String::new(), None);

    for proceso in procesos {
        let (clave, nombre, icono, flatpak) = if let Some(id) = flatpak_de(&proceso.cgroup) {
            match apps.iter().find(|app| app.id == id) {
                Some(app) => (Clave::App(app.id.clone()), app.nombre.clone(), app.icono.clone(), Some(id)),
                None => {
                    let corto = id.rsplit('.').next().unwrap_or(&id).to_string();
                    (Clave::Flatpak(id.clone()), nombre_bonito(&corto), id.clone(), Some(id))
                }
            }
        } else if lanzador(proceso) || es_servicio(&proceso.cgroup) {
            sistema()
        } else {
            // Hacia arriba hasta el programa que se abrió
            let mut raiz = proceso;
            for _ in 0..64 {
                match por_pid.get(&raiz.padre) {
                    Some(padre) if !lanzador(padre) => raiz = padre,
                    _ => break,
                }
            }
            if DEL_SISTEMA.contains(&raiz.nombre.as_str()) {
                sistema()
            } else {
                let app = ventanas::app_de(&raiz.programa, apps).or_else(|| ventanas::app_de(&raiz.nombre, apps));
                match app {
                    Some(app) => (Clave::App(app.id.clone()), app.nombre.clone(), app.icono.clone(), None),
                    None => {
                        let nombre = if raiz.programa.is_empty() { &raiz.nombre } else { &raiz.programa };
                        (Clave::Programa(raiz.pid), nombre_bonito(nombre), nombre.to_lowercase(), None)
                    }
                }
            }
        };
        anadir(clave, nombre, icono, flatpak, proceso);
    }
    grupos.sort_by_key(|grupo| (grupo.clave == Clave::Sistema, grupo.nombre.to_lowercase()));
    grupos
}

fn matar(senal: &str, pids: &[u32]) {
    if pids.is_empty() {
        return;
    }
    let pids: Vec<String> = pids.iter().map(u32::to_string).collect();
    match std::process::Command::new("kill").arg(senal).args(&pids).stderr(std::process::Stdio::null()).spawn() {
        Ok(mut hijo) => {
            std::thread::spawn(move || hijo.wait());
        }
        Err(error) => eprintln!("Kaze: no se pudo cerrar el programa: {error}"),
    }
}

/// Cierra una app del todo: primero se le pide por las buenas y, si en unos
/// segundos sigue ahí, se la cierra a la fuerza. El sistema no se toca.
pub fn finalizar(grupo: &Grupo) {
    if grupo.clave == Clave::Sistema {
        return;
    }
    if let Some(id) = &grupo.flatpak
        && let Ok(mut hijo) = std::process::Command::new("flatpak").args(["kill", id]).spawn()
    {
        std::thread::spawn(move || hijo.wait());
    }
    matar("-TERM", &grupo.pids);
    // Los que sigan vivos (y sean los mismos: mismo nombre) se cierran a la fuerza
    let pendientes: Vec<(u32, Option<String>)> = grupo.pids.iter().map(|pid| (*pid, nombre_de(*pid))).collect();
    glib::timeout_add_local_once(Duration::from_secs(3), move || {
        let vivos: Vec<u32> = pendientes
            .iter()
            .filter(|(pid, nombre)| nombre.is_some() && nombre_de(*pid) == *nombre)
            .map(|(pid, _)| *pid)
            .collect();
        matar("-KILL", &vivos);
    });
}

fn nombre_de(pid: u32) -> Option<String> {
    std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()
}

/// Memoria del equipo: (usada, total), en bytes.
pub fn memoria() -> Option<(u64, u64)> {
    let texto = std::fs::read_to_string("/proc/meminfo").ok()?;
    let dato = |nombre: &str| {
        texto
            .lines()
            .find_map(|linea| linea.strip_prefix(nombre)?.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
            .map(|kb| kb * 1024)
    };
    let (total, libre) = (dato("MemTotal:")?, dato("MemAvailable:")?);
    Some((total.saturating_sub(libre), total))
}

/// Tiempo de procesador del equipo entero: (trabajando, total), en tics.
pub fn procesador() -> Option<(u64, u64)> {
    let texto = std::fs::read_to_string("/proc/stat").ok()?;
    let campos: Vec<u64> =
        texto.lines().next()?.split_whitespace().skip(1).filter_map(|campo| campo.parse().ok()).collect();
    let total: u64 = campos.iter().take(8).sum();
    // El 4.º y el 5.º son el tiempo sin hacer nada (parado o esperando al disco)
    let parado = campos.get(3)? + campos.get(4)?;
    Some((total.saturating_sub(parado), total))
}

/// "1,2 GB", "340 MB"
pub fn tamano(bytes: u64) -> String {
    let megas = bytes as f64 / (1024.0 * 1024.0);
    if megas >= 1024.0 {
        format!("{:.1} GB", megas / 1024.0).replace('.', ",")
    } else {
        format!("{:.0} MB", megas)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn proceso(pid: u32, padre: u32, nombre: &str, cgroup: &str) -> Proceso {
        Proceso { pid, padre, nombre: nombre.into(), programa: nombre.into(), tics: 10, memoria: 1024 * 1024, cgroup: cgroup.into() }
    }

    const SESION: &str = "/user.slice/user-1000.slice/session-2.scope";

    #[test]
    fn el_grupo_de_flatpak() {
        let steam = "/user.slice/user-1000.slice/user@1000.service/app.slice/app-flatpak-com.valvesoftware.Steam-4242.scope";
        assert_eq!(flatpak_de(steam).as_deref(), Some("com.valvesoftware.Steam"));
        assert_eq!(flatpak_de("/a/app-flatpak-io.github.mi\\x2dapp-7.scope").as_deref(), Some("io.github.mi-app"));
        assert_eq!(flatpak_de(SESION), None);
        assert_eq!(flatpak_de("/a/app-flatpak-sin.numero.scope"), None);
    }

    #[test]
    fn lee_stat_con_nombres_raros() {
        let texto = "4242 (Web Content (2)) S 4000 4242 4242 0 -1 4194560 100 0 0 0 30 12 0 0 20 0 5 0 1000 1 2 3";
        assert_eq!(analizar_stat(texto), Some(("Web Content (2)".into(), 4000, 42)));
        assert_eq!(analizar_stat("basura"), None);
    }

    #[test]
    fn junta_por_apps_y_aparta_el_sistema() {
        let servicio = "/user.slice/user-1000.slice/user@1000.service/session.slice/pipewire.service";
        let flatpak = "/user.slice/user-1000.slice/user@1000.service/app.slice/app-flatpak-com.spotify.Client-900.scope";
        let procesos = vec![
            proceso(1000, 1, "systemd", "/user.slice/user-1000.slice/user@1000.service/init.scope"),
            proceso(2000, 900, "kaze-sesion", SESION),
            proceso(2001, 2000, "kaze-compositor", SESION),
            proceso(2002, 2001, "kaze-shell", SESION),
            proceso(2003, 2001, "Xwayland", SESION),
            proceso(2010, 1000, "pipewire", servicio),
            // Un navegador abierto desde la barra, con sus hijos
            proceso(3000, 2002, "chrome", SESION),
            proceso(3001, 3000, "chrome", SESION),
            proceso(3002, 3001, "chrome", SESION),
            // Una terminal abierta con el atajo (cuelga del compositor)
            proceso(3100, 2001, "foot", SESION),
            proceso(3101, 3100, "bash", SESION),
            // Flatpak: da igual de quién cuelgue
            proceso(4000, 1000, "bwrap", flatpak),
            proceso(4001, 4000, "spotify", flatpak),
            // Algo que se soltó de su padre
            proceso(5000, 1000, "mi-programa", SESION),
        ];
        let mut chrome = crate::apps::de_prueba("google-chrome");
        chrome.nombre = "Google Chrome".into();
        chrome.poner_comando("/usr/bin/chrome %U");
        let mut spotify = crate::apps::de_prueba("com.spotify.Client");
        spotify.nombre = "Spotify".into();
        let grupos = agrupar(&procesos, &[chrome, spotify], 2002);

        let de = |nombre: &str| grupos.iter().find(|grupo| grupo.nombre == nombre).unwrap_or_else(|| panic!("falta {nombre}: {grupos:?}"));
        assert_eq!(de("Google Chrome").pids, vec![3000, 3001, 3002]);
        assert_eq!(de("Google Chrome").memoria, 3 * 1024 * 1024);
        assert_eq!(de("Spotify").pids, vec![4000, 4001]);
        assert_eq!(de("Spotify").flatpak.as_deref(), Some("com.spotify.Client"));
        assert_eq!(de("Foot").pids, vec![3100, 3101]);
        assert_eq!(de("Mi-programa").pids, vec![5000]);
        assert_eq!(de("Sistema").pids, vec![1000, 2000, 2001, 2002, 2003, 2010]);
        // El sistema, siempre el último
        assert_eq!(grupos.last().map(|grupo| &grupo.clave), Some(&Clave::Sistema));
        assert_eq!(grupos.len(), 5);
    }

    #[test]
    fn tamanos() {
        assert_eq!(tamano(340 * 1024 * 1024), "340 MB");
        assert_eq!(tamano(1288490189), "1,2 GB");
    }
}
