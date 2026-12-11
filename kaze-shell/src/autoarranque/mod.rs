//! Apps al iniciar sesión (como "Aplicaciones de inicio" en Windows).
//!
//! Se usa el sistema de siempre de Linux: un archivo `.desktop` en
//! `~/.config/autostart` (tuyas: Discord, Steam o Spotify lo ponen ahí cuando marcas
//! "abrir al iniciar") o en `/etc/xdg/autostart` (del sistema). Desde Configuración
//! se puede activar, desactivar, añadir y quitar.
//!
//! Se arrancan una vez por sesión (si la barra se reinicia, no se vuelven a abrir).
//! Las que son solo de otro escritorio (KDE, GNOME…) no se arrancan en Kaze.

pub mod pagina;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

use gtk::glib;

/// El nombre de nuestro escritorio en los `.desktop` (OnlyShowIn=Kaze;).
const ESCRITORIO: &str = "Kaze";

/// Programas que Kaze ya hace por su cuenta: no hace falta arrancar los de otros.
const YA_LO_HACE_KAZE: &[&str] = &[
    "polkit-kde-authentication-agent-1",
    "polkit-gnome-authentication-agent-1",
    "polkit-mate-authentication-agent-1",
    "lxpolkit",
    "xfce-polkit",
    "gnome-keyring-daemon",
    "plasmashell",
    "xembedsniproxy",
    "gmenudbusmenuproxy",
    "kded6",
    "kded5",
];

/// Programas que en Kaze no hacen nada: el llavero de KDE (Kaze usa otro) y el
/// panel de NVIDIA, que al iniciar sesión solo sabe ajustar el escritorio antiguo (X11).
const NO_HACEN_NADA: &[&str] = &["pam_kwallet_init", "nvidia-settings"];

/// Ayudantes de máquinas virtuales (portapapeles y pantalla compartidos con el
/// equipo anfitrión): solo tienen sentido dentro de una.
const DE_MAQUINA_VIRTUAL: &[&str] = &["spice-vdagent", "vboxclient", "vmware-user"];

/// ¿Sobra este programa al iniciar sesión en este equipo?
pub fn sobra(programa: &str, en_maquina_virtual: bool) -> bool {
    let programa = programa.to_lowercase();
    NO_HACEN_NADA.contains(&programa.as_str())
        || (!en_maquina_virtual && DE_MAQUINA_VIRTUAL.iter().any(|ayudante| programa.starts_with(ayudante)))
}

/// Lo mismo, cuando el programa va dentro de otra orden
/// (`sh -c "nvidia-settings --load-config-only"`).
pub fn sobra_la_orden(orden: &str) -> bool {
    let orden = orden.to_lowercase();
    orden.split(|letra: char| !(letra.is_alphanumeric() || letra == '-' || letra == '_')).any(|palabra| NO_HACEN_NADA.contains(&palabra))
}

/// Dentro de una máquina virtual el procesador lo dice (la marca "hypervisor").
pub fn es_maquina_virtual(procesador: &str) -> bool {
    procesador
        .lines()
        .filter(|linea| linea.starts_with("flags"))
        .any(|linea| linea.split_whitespace().any(|marca| marca == "hypervisor"))
}

fn en_maquina_virtual() -> bool {
    static VIRTUAL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VIRTUAL.get_or_init(|| std::fs::read_to_string("/proc/cpuinfo").is_ok_and(|texto| es_maquina_virtual(&texto)))
}

/// Una app de inicio.
#[derive(Clone, Debug, PartialEq)]
pub struct Entrada {
    /// El nombre del archivo (ej. "com.discordapp.Discord.desktop")
    pub archivo: String,
    pub nombre: String,
    pub descripcion: String,
    pub icono: String,
    pub comando: String,
    /// Carpeta de trabajo (Path=)
    pub carpeta: Option<String>,
    pub terminal: bool,
    pub activa: bool,
    /// Sale en Configuración (las de sistema "invisibles" se arrancan, pero no se enseñan)
    pub visible: bool,
    /// Hay una versión del sistema (en /etc/xdg/autostart)
    pub del_sistema: bool,
    /// Hay una versión tuya (en ~/.config/autostart)
    pub tuya: bool,
}

/// Tu carpeta de autoarranque.
pub fn carpeta_usuario() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| kaze_ui::sistema::casa().join(".config"))
        .join("autostart")
}

fn carpetas_sistema() -> Vec<PathBuf> {
    std::env::var("XDG_CONFIG_DIRS")
        .ok()
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "/etc/xdg".into())
        .split(':')
        .filter(|c| !c.is_empty())
        .map(|c| Path::new(c).join("autostart"))
        .collect()
}

/// Lee la sección principal de un `.desktop`.
fn campos(texto: &str) -> HashMap<String, String> {
    let mut en_seccion = false;
    let mut campos = HashMap::new();
    for linea in texto.lines() {
        let linea = linea.trim();
        if linea.starts_with('[') {
            en_seccion = linea == "[Desktop Entry]";
            continue;
        }
        if !en_seccion || linea.starts_with('#') {
            continue;
        }
        if let Some((clave, valor)) = linea.split_once('=') {
            campos.insert(clave.trim().to_string(), valor.trim().to_string());
        }
    }
    campos
}

/// ¿Es para Kaze? (OnlyShowIn / NotShowIn)
fn es_para_kaze(campos: &HashMap<String, String>) -> bool {
    let lista = |clave: &str| campos.get(clave).map(|v| v.split(';').any(|d| d.eq_ignore_ascii_case(ESCRITORIO)));
    if let Some(solo) = campos.get("OnlyShowIn")
        && !solo.trim().is_empty()
        && lista("OnlyShowIn") != Some(true)
    {
        return false;
    }
    lista("NotShowIn") != Some(true)
}

/// ¿Existe el programa de TryExec (si lo pide)?
fn existe_programa(programa: &str) -> bool {
    if programa.contains('/') {
        return Path::new(programa).exists();
    }
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|c| c.join(programa).is_file()))
        .unwrap_or(false)
}

fn entrada_de(archivo: &str, campos: &HashMap<String, String>, del_sistema: bool, tuya: bool) -> Option<Entrada> {
    if campos.get("Type").map(String::as_str).unwrap_or("Application") != "Application" {
        return None;
    }
    let comando = campos.get("Exec")?.clone();
    let es_si = |clave: &str| campos.get(clave).is_some_and(|v| v.eq_ignore_ascii_case("true"));
    let es_no = |clave: &str| campos.get(clave).is_some_and(|v| v.eq_ignore_ascii_case("false"));
    let traducido = |clave: &str| {
        ["es_ES", "es"]
            .iter()
            .find_map(|idioma| campos.get(&format!("{clave}[{idioma}]")))
            .or_else(|| campos.get(clave))
            .cloned()
            .unwrap_or_default()
    };
    let programa = crate::apps::separar_comando(&comando).into_iter().next().unwrap_or_default();
    let nombre_programa = Path::new(&programa).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if YA_LO_HACE_KAZE.contains(&nombre_programa.as_str())
        || sobra(&nombre_programa, en_maquina_virtual())
        || sobra_la_orden(&comando)
    {
        return None;
    }
    let mut nombre = traducido("Name");
    if nombre.is_empty() {
        nombre = archivo.trim_end_matches(".desktop").to_string();
    }
    let mut descripcion = traducido("Comment");
    if descripcion.is_empty() {
        descripcion = traducido("GenericName");
    }
    Some(Entrada {
        archivo: archivo.to_string(),
        nombre,
        descripcion,
        icono: campos.get("Icon").cloned().unwrap_or_default(),
        comando,
        carpeta: campos.get("Path").cloned().filter(|p| !p.is_empty()),
        terminal: es_si("Terminal"),
        activa: !es_si("Hidden") && !es_no("X-GNOME-Autostart-enabled"),
        visible: !es_si("NoDisplay") || tuya,
        del_sistema,
        tuya,
    })
}

/// Todas las apps de inicio que tocan a Kaze: las tuyas mandan sobre las del sistema
/// con el mismo nombre de archivo.
pub fn todas() -> Vec<Entrada> {
    let mut sistema: HashMap<String, HashMap<String, String>> = HashMap::new();
    for carpeta in carpetas_sistema().into_iter().rev() {
        let Ok(archivos) = std::fs::read_dir(&carpeta) else { continue };
        for archivo in archivos.flatten() {
            let nombre = archivo.file_name().to_string_lossy().to_string();
            if nombre.ends_with(".desktop")
                && let Ok(texto) = std::fs::read_to_string(archivo.path())
            {
                sistema.insert(nombre, campos(&texto));
            }
        }
    }
    let mut tuyas: HashMap<String, HashMap<String, String>> = HashMap::new();
    if let Ok(archivos) = std::fs::read_dir(carpeta_usuario()) {
        for archivo in archivos.flatten() {
            let nombre = archivo.file_name().to_string_lossy().to_string();
            if nombre.ends_with(".desktop")
                && let Ok(texto) = std::fs::read_to_string(archivo.path())
            {
                tuyas.insert(nombre, campos(&texto));
            }
        }
    }

    let mut nombres: Vec<&String> = sistema.keys().chain(tuyas.keys()).collect();
    nombres.sort();
    nombres.dedup();
    let mut lista = Vec::new();
    for archivo in nombres {
        let del_sistema = sistema.get(archivo);
        let tuya = tuyas.get(archivo);
        // Tu copia manda; si es solo "Hidden=true" (desactivar una del sistema), se
        // completan los datos con la del sistema
        let mut juntos = del_sistema.cloned().unwrap_or_default();
        if let Some(tuya) = tuya {
            juntos.extend(tuya.clone());
        }
        if !es_para_kaze(&juntos) {
            continue;
        }
        if let Some(programa) = juntos.get("TryExec").filter(|p| !p.is_empty())
            && !existe_programa(programa)
        {
            continue;
        }
        if let Some(entrada) = entrada_de(archivo, &juntos, del_sistema.is_some(), tuya.is_some()) {
            lista.push(entrada);
        }
    }
    lista.sort_by_key(|e| crate::apps::normalizar(&e.nombre));
    lista
}

/// Activa o desactiva una app de inicio (en tu carpeta, sin tocar las del sistema).
pub fn activar(entrada: &Entrada, activa: bool) -> std::io::Result<()> {
    let carpeta = carpeta_usuario();
    std::fs::create_dir_all(&carpeta)?;
    let ruta = carpeta.join(&entrada.archivo);
    if entrada.tuya {
        let texto = std::fs::read_to_string(&ruta)?;
        // Si solo era nuestra marca para desactivar una del sistema, se borra
        if activa && entrada.del_sistema && es_marca(&texto) {
            return std::fs::remove_file(&ruta);
        }
        let mut texto = poner_campo(&texto, "Hidden", if activa { "false" } else { "true" });
        if activa {
            texto = quitar_campo(&texto, "X-GNOME-Autostart-enabled");
        }
        std::fs::write(&ruta, texto)
    } else if !activa {
        // Una del sistema: se desactiva con una copia tuya que dice "oculta"
        std::fs::write(
            &ruta,
            format!(
                "[Desktop Entry]\nType=Application\nName={}\nExec={}\nHidden=true\nX-Kaze-Desactivada=true\n",
                entrada.nombre, entrada.comando
            ),
        )
    } else {
        Ok(())
    }
}

/// ¿Es solo la copia que pone Kaze para desactivar una del sistema?
fn es_marca(texto: &str) -> bool {
    texto.lines().any(|l| l.trim() == "X-Kaze-Desactivada=true")
}

/// Añade una app instalada (su `.desktop`) a las de inicio.
pub fn anadir(archivo_desktop: &Path) -> std::io::Result<()> {
    let carpeta = carpeta_usuario();
    std::fs::create_dir_all(&carpeta)?;
    let nombre = archivo_desktop.file_name().ok_or(std::io::ErrorKind::InvalidInput)?;
    let texto = std::fs::read_to_string(archivo_desktop)?;
    // Solo la sección principal (las "acciones" extra no hacen falta) y activa
    let mut solo_principal = String::new();
    let mut en_seccion = false;
    for linea in texto.lines() {
        if linea.trim().starts_with('[') {
            en_seccion = linea.trim() == "[Desktop Entry]";
        }
        if en_seccion {
            solo_principal.push_str(linea);
            solo_principal.push('\n');
        }
    }
    let texto = quitar_campo(&poner_campo(&solo_principal, "Hidden", "false"), "NoDisplay");
    std::fs::write(carpeta.join(nombre), texto)
}

/// Quita una app que añadiste tú (las del sistema solo se desactivan).
pub fn quitar(entrada: &Entrada) -> std::io::Result<()> {
    if entrada.del_sistema {
        return activar(entrada, false);
    }
    std::fs::remove_file(carpeta_usuario().join(&entrada.archivo))
}

/// Cambia (o añade) una clave de la sección principal.
fn poner_campo(texto: &str, clave: &str, valor: &str) -> String {
    let mut salida = Vec::new();
    let mut en_seccion = false;
    let mut puesto = false;
    for linea in texto.lines() {
        let limpia = linea.trim();
        if limpia.starts_with('[') {
            if en_seccion && !puesto {
                salida.push(format!("{clave}={valor}"));
                puesto = true;
            }
            en_seccion = limpia == "[Desktop Entry]";
        } else if en_seccion && limpia.split_once('=').is_some_and(|(c, _)| c.trim() == clave) {
            if !puesto {
                salida.push(format!("{clave}={valor}"));
                puesto = true;
            }
            continue;
        }
        salida.push(linea.to_string());
    }
    if !puesto {
        salida.push(format!("{clave}={valor}"));
    }
    let mut texto = salida.join("\n");
    texto.push('\n');
    texto
}

fn quitar_campo(texto: &str, clave: &str) -> String {
    let mut texto: String = texto
        .lines()
        .filter(|l| !l.trim().split_once('=').is_some_and(|(c, _)| c.trim() == clave))
        .collect::<Vec<_>>()
        .join("\n");
    texto.push('\n');
    texto
}

/// Arranca las apps de inicio, una vez por sesión de Kaze.
pub fn arrancar_si_toca() {
    // Solo en la sesión de verdad (en desarrollo no queremos que se abran tus apps),
    // salvo que se pida para probar
    let en_sesion = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').next() == Some(ESCRITORIO));
    if !en_sesion && std::env::var_os("KAZE_AUTOARRANQUE").is_none() {
        return;
    }
    // La marca: esta sesión (el compositor que nos ha arrancado) ya las abrió
    let sesion = format!(
        "{}-{}",
        std::os::unix::process::parent_id(),
        std::env::var("WAYLAND_DISPLAY").unwrap_or_default()
    );
    let marca = glib::user_runtime_dir().join("kaze-autoarranque");
    if std::fs::read_to_string(&marca).is_ok_and(|t| t.trim() == sesion) {
        return;
    }
    let _ = std::fs::write(&marca, &sesion);

    let entradas: Vec<Entrada> = todas().into_iter().filter(|e| e.activa).collect();
    // Un momento después de arrancar (que primero salga la barra), y de una en una
    for (n, entrada) in entradas.into_iter().enumerate() {
        glib::timeout_add_local_once(Duration::from_millis(1500 + 250 * n as u64), move || lanzar(&entrada));
    }
}

fn lanzar(entrada: &Entrada) {
    let mut partes = crate::apps::separar_comando(&entrada.comando);
    if partes.is_empty() {
        return;
    }
    if entrada.terminal {
        partes.splice(0..0, ["foot".to_string(), "-e".to_string()]);
    }
    let mut comando = std::process::Command::new(&partes[0]);
    comando.args(&partes[1..]);
    if let Some(carpeta) = &entrada.carpeta {
        comando.current_dir(carpeta);
    }
    match comando.spawn() {
        Ok(mut hijo) => {
            println!("Kaze Shell: al iniciar sesión, {}", entrada.nombre);
            std::thread::spawn(move || hijo.wait());
        }
        Err(error) => eprintln!("Kaze Shell: no se pudo arrancar {}: {error}", entrada.nombre),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lo_que_sobra_en_cada_equipo() {
        // En un equipo de verdad, fuera los ayudantes de máquinas virtuales
        for programa in ["spice-vdagent", "VBoxClient-all", "vmware-user-suid-wrapper"] {
            assert!(sobra(programa, false), "{programa}");
            assert!(!sobra(programa, true), "{programa}");
        }
        // Nunca hacen nada en Kaze
        assert!(sobra("pam_kwallet_init", true));
        assert!(sobra("nvidia-settings", false));
        // Lo demás se queda
        assert!(!sobra("xdg-user-dirs-update", false));
        assert!(!sobra("discord", false));
        // También envuelto en otra orden, pero no por parecerse
        assert!(sobra_la_orden("/usr/bin/sh -c \"/usr/bin/nvidia-settings --load-config-only\""));
        assert!(sobra_la_orden("nvidia-settings --load-config-only"));
        assert!(!sobra_la_orden("/usr/bin/mi-nvidia-settings-nuevo"));
        assert!(!sobra_la_orden("discord --start-minimized"));
        assert!(es_maquina_virtual("processor\t: 0\nflags\t\t: fpu vme hypervisor lahf_lm\n"));
        assert!(!es_maquina_virtual("processor\t: 0\nflags\t\t: fpu vme lahf_lm\nmodel name\t: hypervisor\n"));
    }

    #[test]
    fn solo_las_de_kaze() {
        let mut c = HashMap::new();
        assert!(es_para_kaze(&c));
        c.insert("OnlyShowIn".into(), "KDE;".into());
        assert!(!es_para_kaze(&c));
        c.insert("OnlyShowIn".into(), "GNOME;Kaze;".into());
        assert!(es_para_kaze(&c));
        c.remove("OnlyShowIn");
        c.insert("NotShowIn".into(), "Kaze;".into());
        assert!(!es_para_kaze(&c));
    }

    #[test]
    fn cambiar_claves() {
        let texto = "[Desktop Entry]\nName=Discord\nHidden=true\nExec=discord\n\n[Desktop Action x]\nName=X\n";
        let nuevo = poner_campo(texto, "Hidden", "false");
        assert!(nuevo.contains("Hidden=false"));
        assert!(!nuevo.contains("Hidden=true"));
        assert!(nuevo.contains("[Desktop Action x]"));
        let nuevo = poner_campo("[Desktop Entry]\nName=A\n[Desktop Action b]\nName=B\n", "Hidden", "true");
        let principal = nuevo.split("[Desktop Action b]").next().unwrap();
        assert!(principal.contains("Hidden=true"));
        assert!(!quitar_campo("[Desktop Entry]\nNoDisplay=true\nName=A\n", "NoDisplay").contains("NoDisplay"));
    }

    #[test]
    fn lee_entradas() {
        let c = campos("[Desktop Entry]\nType=Application\nName=Steam\nName[es]=Steam (es)\nExec=steam -silent %U\nX-GNOME-Autostart-enabled=false\n");
        let e = entrada_de("steam.desktop", &c, false, true).unwrap();
        assert_eq!(e.nombre, "Steam (es)");
        assert!(!e.activa);
        let c = campos("[Desktop Entry]\nType=Application\nName=Agente\nExec=/usr/libexec/kf6/polkit-kde-authentication-agent-1\n");
        assert!(entrada_de("polkit.desktop", &c, true, false).is_none());
    }
}
