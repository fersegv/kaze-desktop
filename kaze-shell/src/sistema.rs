//! Cosas del sistema que usan varias partes de la shell: carpetas del usuario,
//! abrir archivos con su app y lanzar programas.
//!
//! Mientras desarrollamos, la shell corre dentro de la "caja" (toolbox). Las apps de
//! verdad (Dolphin, KWrite, Chrome…) están fuera, en Kaze OS, así que las abrimos
//! desde allí con `flatpak-spawn --host`. En la sesión real esto ya no hará falta.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

/// Tu carpeta personal.
pub fn casa() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// Carpeta de configuración de Kaze (`~/.config/kaze`).
pub fn carpeta_config() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| casa().join(".config"))
        .join("kaze")
}

/// Una carpeta especial del usuario según `~/.config/user-dirs.dirs`
/// (`"DESKTOP"`, `"PICTURES"`, `"DOWNLOAD"`…). En español suelen ser Escritorio, Imágenes, Descargas.
pub fn carpeta_usuario(tipo: &str) -> Option<PathBuf> {
    let texto = std::fs::read_to_string(casa().join(".config/user-dirs.dirs")).ok()?;
    let clave = format!("XDG_{tipo}_DIR=");
    let valor = texto.lines().find_map(|linea| linea.trim().strip_prefix(&clave))?;
    let valor = valor.trim_matches('"').replace("$HOME", &casa().to_string_lossy());
    let ruta = PathBuf::from(valor);
    // Si apunta a la propia carpeta personal, es que no está configurada
    (ruta != casa()).then_some(ruta)
}

/// La carpeta del escritorio. Si no existe, se crea.
pub fn carpeta_escritorio() -> PathBuf {
    let carpeta = carpeta_usuario("DESKTOP")
        .or_else(|| [casa().join("Escritorio"), casa().join("Desktop")].into_iter().find(|c| c.is_dir()))
        .unwrap_or_else(|| casa().join("Escritorio"));
    let _ = std::fs::create_dir_all(&carpeta);
    carpeta
}

/// ¿Estamos dentro de la caja de desarrollo (toolbox)?
pub fn en_caja() -> bool {
    Path::new("/run/.toolboxenv").exists() || Path::new("/run/.containerenv").exists()
}

/// Lanza un programa sin esperar a que termine. Si estamos en la caja y
/// `del_sistema` es true, se lanza fuera, en Kaze OS.
pub fn lanzar(comando: &[&str], del_sistema: bool) -> bool {
    let Some((programa, argumentos)) = comando.split_first() else { return false };
    let resultado = if del_sistema && en_caja() {
        let wayland = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
        Command::new("flatpak-spawn")
            .arg("--host")
            .arg(format!("--env=WAYLAND_DISPLAY={wayland}"))
            .args(comando)
            .spawn()
    } else {
        Command::new(programa).args(argumentos).spawn()
    };
    match resultado {
        Ok(mut proceso) => {
            // Esperamos al proceso en otro hilo para que no quede "zombi"
            std::thread::spawn(move || proceso.wait());
            true
        }
        Err(_) => false,
    }
}

/// Abre un archivo o carpeta con su app de siempre (como el doble clic de Windows).
pub fn abrir(ruta: &Path) {
    let texto = ruta.to_string_lossy();
    if !lanzar(&["xdg-open", &texto], true) {
        eprintln!("Kaze Shell: no se pudo abrir {texto}");
    }
}

/// Abre una terminal en esa carpeta.
pub fn terminal_en(carpeta: &Path) {
    let carpeta = carpeta.to_string_lossy();
    let directorio = format!("--working-directory={carpeta}");
    if !lanzar(&["foot", &directorio], false) && !lanzar(&["konsole", "--workdir", &carpeta], true) {
        eprintln!("Kaze Shell: no hay ninguna terminal instalada");
    }
}
