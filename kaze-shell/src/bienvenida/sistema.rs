//! Lo que la Bienvenida cambia en el sistema, por D-Bus (como hace GNOME):
//!
//! - Tu cuenta: AccountsService (`org.freedesktop.Accounts`)
//! - Idioma y teclado: systemd-localed (`org.freedesktop.locale1`)
//! - Zona horaria y hora automática: systemd-timedated (`org.freedesktop.timedate1`)
//! - Nombre del equipo: systemd-hostnamed (`org.freedesktop.hostname1`)
//! - Terminar: arrancar `kaze-bienvenida-fin.service`, que pasa tus ajustes a tu
//!   cuenta, instala las apps elegidas y vuelve a la pantalla de inicio de sesión.
//!
//! En el primer arranque, una regla de polkit de Kaze OS deja hacer todo esto a la
//! cuenta temporal de la Bienvenida sin pedir contraseña (y solo hasta que termina).

use gtk::{gio, glib, prelude::*};

use super::textos::{T, t};
use serde::{Deserialize, Serialize};

/// Lo que tarda como mucho cada llamada (crear la cuenta puede tardar un poco).
const TIEMPO: i32 = 60_000;

async fn llamar(
    destino: &str,
    ruta: &str,
    interfaz: &str,
    metodo: &str,
    argumentos: glib::Variant,
    respuesta: Option<&str>,
) -> Result<glib::Variant, String> {
    let bus = gio::bus_get_future(gio::BusType::System).await.map_err(|e| e.to_string())?;
    bus.call_future(
        Some(destino),
        ruta,
        interfaz,
        metodo,
        Some(&argumentos),
        respuesta.map(|r| glib::VariantTy::new(r).unwrap()),
        gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION,
        TIEMPO,
    )
    .await
    .map_err(|e| explicar(&e))
}

/// Un error de D-Bus en cristiano.
fn explicar(error: &glib::Error) -> String {
    let texto = error.message().to_string();
    if texto.contains("NotAuthorized") || texto.contains("not authorized") || texto.contains("AccessDenied") {
        t(T::ErrPermiso).into()
    } else if texto.contains("ServiceUnknown") || texto.contains("not provided by any") {
        t(T::ErrServicio).into()
    } else {
        let mut limpio = error.clone();
        gio::DBusError::strip_remote_error(&mut limpio);
        limpio.message().to_string()
    }
}

// ───────────── Cuenta ─────────────

/// Crea tu cuenta (de administrador) con su contraseña y su idioma.
pub async fn crear_cuenta(usuario: &str, nombre: &str, clave: &str, idioma: &str) -> Result<(), String> {
    const CUENTAS: &str = "org.freedesktop.Accounts";
    const USUARIO: &str = "org.freedesktop.Accounts.User";
    let cifrada = cifrar(clave).ok_or(t(T::ErrCifrar))?;
    // 1 = administrador (entra en el grupo wheel: puede instalar y cambiar ajustes)
    let ruta = match llamar(CUENTAS, "/org/freedesktop/Accounts", CUENTAS, "CreateUser", (usuario, nombre, 1i32).to_variant(), Some("(o)")).await {
        Ok(respuesta) => respuesta,
        // Si ya existe (por un intento anterior que se quedó a medias), la usamos
        Err(error) if error.to_lowercase().contains("exists") => {
            llamar(CUENTAS, "/org/freedesktop/Accounts", CUENTAS, "FindUserByName", (usuario,).to_variant(), Some("(o)")).await?
        }
        Err(error) => return Err(error),
    };
    let ruta: glib::variant::ObjectPath = ruta.child_value(0).get().ok_or("Respuesta rara de AccountsService")?;
    let ruta = ruta.as_str().to_string();
    llamar(CUENTAS, &ruta, USUARIO, "SetPassword", (cifrada.as_str(), "").to_variant(), None).await?;
    let idioma = format!("{idioma}.UTF-8");
    // El idioma de la cuenta es un extra: si falla, la cuenta sigue valiendo
    if let Err(error) = llamar(CUENTAS, &ruta, USUARIO, "SetLanguage", (idioma.as_str(),).to_variant(), None).await {
        eprintln!("Bienvenida: no se ha podido poner el idioma de la cuenta: {error}");
    }
    Ok(())
}

/// Cifra la contraseña como la guarda Linux (yescrypt, o SHA-512 si no hay), con libcrypt.
pub fn cifrar(clave: &str) -> Option<String> {
    use std::ffi::{CStr, CString, c_char, c_int, c_ulong, c_void};
    unsafe extern "C" {
        fn dlopen(nombre: *const c_char, modo: c_int) -> *mut c_void;
        fn dlsym(libreria: *mut c_void, simbolo: *const c_char) -> *mut c_void;
    }
    type Crypt = unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_char;
    type GenSalt = unsafe extern "C" fn(*const c_char, c_ulong, *const c_char, c_int) -> *mut c_char;
    const RTLD_NOW: c_int = 2;
    // SAFETY: cargamos libcrypt (libxcrypt) y llamamos a sus funciones con textos
    // terminados en cero; lo que devuelven se copia antes de la siguiente llamada.
    unsafe {
        let libreria = [c"libcrypt.so.2", c"libcrypt.so.1"]
            .iter()
            .map(|nombre| dlopen(nombre.as_ptr(), RTLD_NOW))
            .find(|l| !l.is_null())?;
        let crypt = dlsym(libreria, c"crypt".as_ptr());
        let gensalt = dlsym(libreria, c"crypt_gensalt".as_ptr());
        if crypt.is_null() || gensalt.is_null() {
            return None;
        }
        let crypt: Crypt = std::mem::transmute(crypt);
        let gensalt: GenSalt = std::mem::transmute(gensalt);
        let frase = CString::new(clave).ok()?;
        for prefijo in [c"$y$", c"$6$"] {
            // Sin bytes aleatorios propios: libxcrypt los saca del sistema
            let sal = gensalt(prefijo.as_ptr(), 0, std::ptr::null(), 0);
            if sal.is_null() {
                continue;
            }
            let sal = CStr::from_ptr(sal).to_owned();
            let resultado = crypt(frase.as_ptr(), sal.as_ptr());
            if resultado.is_null() {
                continue;
            }
            let texto = CStr::from_ptr(resultado).to_string_lossy().to_string();
            // Si falla, libxcrypt devuelve "*0" o "*1"
            if texto.starts_with('$') {
                return Some(texto);
            }
        }
        None
    }
}

// ───────────── Idioma, teclado, hora y nombre ─────────────

const LOCALE: &str = "org.freedesktop.locale1";

/// El idioma del sistema, y los formatos (fecha, números, moneda) de tu país si
/// son distintos (ej. español de España con formatos de México).
pub async fn poner_idioma(idioma: &str, formatos: Option<&str>) -> Result<(), String> {
    let mut valores = vec![format!("LANG={idioma}.UTF-8")];
    if let Some(formatos) = formatos.filter(|f| *f != idioma) {
        for categoria in ["LC_NUMERIC", "LC_TIME", "LC_MONETARY", "LC_PAPER", "LC_MEASUREMENT"] {
            valores.push(format!("{categoria}={formatos}.UTF-8"));
        }
    }
    llamar(LOCALE, "/org/freedesktop/locale1", LOCALE, "SetLocale", (valores, false).to_variant(), None).await?;
    Ok(())
}

/// El teclado del sistema: el de la pantalla de inicio de sesión, las consolas y Kaze.
pub async fn poner_teclado(distribucion: &str, variante: &str) -> Result<(), String> {
    // convert = true: que también lo use la consola de texto
    let argumentos = (distribucion, "", variante, "", true, false).to_variant();
    llamar(LOCALE, "/org/freedesktop/locale1", LOCALE, "SetX11Keyboard", argumentos, None).await?;
    Ok(())
}

pub async fn poner_hora(zona: &str, automatica: bool) -> Result<(), String> {
    const HORA: &str = "org.freedesktop.timedate1";
    llamar(HORA, "/org/freedesktop/timedate1", HORA, "SetTimezone", (zona, false).to_variant(), None).await?;
    // La hora automática necesita un servicio de hora (chrony); si no está, no pasa nada
    if let Err(error) = llamar(HORA, "/org/freedesktop/timedate1", HORA, "SetNTP", (automatica, false).to_variant(), None).await {
        eprintln!("Bienvenida: hora automática: {error}");
    }
    Ok(())
}

/// El nombre del equipo: el bonito ("PC de Fer") y el de la red ("pc-de-fer").
pub async fn poner_equipo(bonito: &str, red: &str) -> Result<(), String> {
    const NOMBRE: &str = "org.freedesktop.hostname1";
    llamar(NOMBRE, "/org/freedesktop/hostname1", NOMBRE, "SetStaticHostname", (red, false).to_variant(), None).await?;
    if let Err(error) = llamar(NOMBRE, "/org/freedesktop/hostname1", NOMBRE, "SetPrettyHostname", (bonito, false).to_variant(), None).await {
        eprintln!("Bienvenida: nombre bonito del equipo: {error}");
    }
    Ok(())
}

// ───────────── Terminar ─────────────

/// Lo que necesita `kaze-bienvenida-fin` (se lee como texto, línea a línea).
pub fn guardar_fin(usuario: &str, apps: &[&str]) -> std::io::Result<()> {
    let carpeta = kaze_ui::sistema::carpeta_config();
    std::fs::create_dir_all(&carpeta)?;
    let mut texto = format!("usuario={usuario}\n");
    for app in apps {
        texto.push_str(&format!("app={app}\n"));
    }
    std::fs::write(carpeta.join("bienvenida-fin"), texto)
}

/// Al terminar entras directamente en tu cuenta, sin escribir la contraseña; para
/// que tu llavero de contraseñas se abra igual, `kaze-bienvenida-fin` se la pasa a
/// tu primera sesión. Solo vive en la memoria (la carpeta de la sesión, que
/// desaparece al cerrarla), nunca en el disco.
pub fn guardar_llave(clave: &str) {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let ruta = gtk::glib::user_runtime_dir().join("kaze-bienvenida-llave");
    let _ = std::fs::remove_file(&ruta);
    if let Ok(mut archivo) = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&ruta) {
        let _ = archivo.write_all(clave.as_bytes());
    }
}

/// Termina la Bienvenida: el sistema se lleva tus ajustes a tu cuenta y vuelve a
/// la pantalla de inicio de sesión (esta sesión se cierra).
pub async fn terminar() -> Result<(), String> {
    const SYSTEMD: &str = "org.freedesktop.systemd1";
    let argumentos = ("kaze-bienvenida-fin.service", "replace").to_variant();
    llamar(SYSTEMD, "/org/freedesktop/systemd1", "org.freedesktop.systemd1.Manager", "StartUnit", argumentos, Some("(o)")).await?;
    Ok(())
}

/// Instala apps de Flathub solo para ti (en el modo prueba). Devuelve las que han fallado.
pub async fn instalar_apps_tuyas(apps: Vec<String>) -> Vec<String> {
    use crate::centro::servicios::ejecutar_con_tiempo;
    let _ = ejecutar_con_tiempo(
        &["flatpak", "remote-add", "--user", "--if-not-exists", "flathub", "https://dl.flathub.org/repo/flathub.flatpakrepo"],
        60,
    )
    .await;
    let mut fallidas = Vec::new();
    for app in apps {
        // Hasta media hora por app (algunas traen mucho detrás)
        if ejecutar_con_tiempo(&["flatpak", "install", "--user", "-y", "--noninteractive", "flathub", &app], 1800)
            .await
            .is_err()
        {
            fallidas.push(app);
        }
    }
    fallidas
}

// ───────────── Privacidad ─────────────

/// Lo de la página de privacidad que no tiene otro sitio (`privacidad.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Privacidad {
    /// Las apps pueden saber dónde estás
    pub ubicacion: bool,
}

impl Default for Privacidad {
    fn default() -> Self {
        Privacidad { ubicacion: true }
    }
}

fn archivo_privacidad() -> std::path::PathBuf {
    kaze_ui::sistema::carpeta_config().join("privacidad.json")
}

pub fn leer_privacidad() -> Privacidad {
    std::fs::read_to_string(archivo_privacidad())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn guardar_privacidad(privacidad: &Privacidad) {
    let _ = std::fs::create_dir_all(kaze_ui::sistema::carpeta_config());
    if let Ok(texto) = serde_json::to_string_pretty(privacidad) {
        let _ = std::fs::write(archivo_privacidad(), texto);
    }
    aplicar_privacidad();
}

/// La ubicación se pasa a donde la miran los portales (`org.gnome.system.location`).
/// Solo en la sesión de Kaze: en desarrollo no tocamos tu escritorio.
pub fn aplicar_privacidad() {
    let en_kaze = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').next() == Some("Kaze"));
    if !en_kaze {
        return;
    }
    let Some(fuente) = gio::SettingsSchemaSource::default() else { return };
    if fuente.lookup("org.gnome.system.location", true).is_none() {
        return;
    }
    let ajustes = gio::Settings::new("org.gnome.system.location");
    let _ = ajustes.set_boolean("enabled", leer_privacidad().ubicacion);
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn cifra_contrasenas() {
        // Si el sistema no tiene libcrypt, no hay nada que probar
        let Some(cifrada) = super::cifrar("Kaze 風 2026") else { return };
        assert!(cifrada.starts_with("$y$") || cifrada.starts_with("$6$"), "{cifrada}");
        assert_ne!(super::cifrar("Kaze 風 2026"), Some(cifrada), "cada vez con otra sal");
    }
}
