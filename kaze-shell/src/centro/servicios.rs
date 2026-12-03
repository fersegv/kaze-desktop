//! Lo que hay detrás del centro de control: wifi, bluetooth, sonido, brillo, batería…
//!
//! Hablamos con los mismos programas que usarías tú desde la terminal:
//! - Red: `nmcli` (NetworkManager)
//! - Bluetooth: `bluetoothctl` (BlueZ)
//! - Sonido: `wpctl` (PipeWire / WirePlumber)
//! - Modo avión: `rfkill`
//! - Brillo y ahorro de energía: `busctl` (logind y power-profiles)
//! - Apagar, reiniciar, suspender: `systemctl`
//! - Batería y brillo actual: se leen directamente de /sys
//!
//! Todo se ejecuta sin bloquear la interfaz. Si estamos en la caja de desarrollo
//! (toolbox), los programas se ejecutan fuera, en Kaze OS, que es quien tiene el
//! wifi, el bluetooth y el sonido de verdad.

use std::{ffi::OsStr, path::PathBuf};

use gtk::gio;

/// Ejecuta un programa y devuelve lo que ha escrito (o el error). Máximo 8 segundos.
pub async fn ejecutar(args: &[&str]) -> Result<String, String> {
    ejecutar_con_tiempo(args, 8).await
}

/// Igual, con un tiempo máximo a elección (algunos programas pueden quedarse esperando).
pub async fn ejecutar_con_tiempo(args: &[&str], segundos: u32) -> Result<String, String> {
    let tiempo = segundos.to_string();
    let mut argv: Vec<&str> = Vec::new();
    if kaze_ui::sistema::en_caja() {
        argv.extend(["flatpak-spawn", "--host", "--env=LC_ALL=C"]);
    }
    argv.extend(["timeout", tiempo.as_str()]);
    argv.extend(args);

    let lanzador = gio::SubprocessLauncher::new(
        gio::SubprocessFlags::STDIN_PIPE | gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_PIPE,
    );
    // Siempre en inglés: así entendemos lo que contestan
    lanzador.setenv("LC_ALL", "C", true);
    let argv_os: Vec<&OsStr> = argv.iter().map(OsStr::new).collect();
    let proceso = lanzador.spawn(&argv_os).map_err(|e| e.to_string())?;
    let (salida, error) = proceso.communicate_utf8_future(None).await.map_err(|e| e.to_string())?;
    let salida = salida.map(|s| s.to_string()).unwrap_or_default();
    if proceso.is_successful() {
        Ok(salida)
    } else {
        let error = error.map(|e| e.to_string()).unwrap_or_default();
        let texto = if error.trim().is_empty() { salida } else { error };
        Err(texto.trim().to_string())
    }
}

// ───────────────────────────── Red ─────────────────────────────

/// Cómo está la red ahora mismo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Red {
    /// NetworkManager contesta (si no, no podemos hacer nada con la red)
    pub disponible: bool,
    /// La tarjeta wifi (ej. "wlp2s0"), si hay
    pub dispositivo_wifi: Option<String>,
    pub wifi_encendido: bool,
    /// Nombre de la red wifi conectada
    pub wifi: Option<String>,
    /// Señal de la red conectada (0–100)
    pub senal: u8,
    /// Red a la que se está conectando ahora mismo
    pub conectando: Option<String>,
    /// Hay un cable de red conectado
    pub cable: bool,
}

impl Red {
    pub fn hay_wifi(&self) -> bool {
        self.dispositivo_wifi.is_some()
    }

    /// Nombre del icono de la barra: wifi con su señal, cable o sin red.
    pub fn icono(&self) -> String {
        if self.wifi.is_some() {
            format!("wifi_{}", nivel_senal(self.senal))
        } else if self.cable {
            "ethernet".into()
        } else if self.hay_wifi() && !self.wifi_encendido {
            "wifi_no".into()
        } else if self.hay_wifi() {
            "wifi_0".into()
        } else {
            "red_no".into()
        }
    }

    /// Texto corto para la ayuda de la barra.
    pub fn descripcion(&self) -> String {
        match (&self.wifi, self.cable) {
            (Some(nombre), _) => format!("{nombre}\nConectado a Internet"),
            (None, true) => "Ethernet\nConectado a Internet".into(),
            _ if !self.disponible => "Red no disponible".into(),
            _ if self.hay_wifi() && !self.wifi_encendido => "Wi-Fi desactivado".into(),
            _ => "Sin conexión".into(),
        }
    }
}

/// Una red wifi de la lista.
#[derive(Clone, Debug, PartialEq)]
pub struct RedWifi {
    pub nombre: String,
    pub senal: u8,
    pub segura: bool,
    pub conectada: bool,
    /// Ya nos hemos conectado antes (tiene la contraseña guardada)
    pub conocida: bool,
}

/// De 0 a 4 rayitas, como en Windows.
pub fn nivel_senal(senal: u8) -> u8 {
    match senal {
        0..=19 => 1,
        20..=44 => 2,
        45..=69 => 3,
        _ => 4,
    }
}

/// Separa una línea de `nmcli -t` en campos (los ":" de dentro van escapados como "\:").
pub fn campos_nmcli(linea: &str) -> Vec<String> {
    let mut campos = vec![String::new()];
    let mut escapado = false;
    for letra in linea.chars() {
        if escapado {
            campos.last_mut().unwrap().push(letra);
            escapado = false;
        } else if letra == '\\' {
            escapado = true;
        } else if letra == ':' {
            campos.push(String::new());
        } else {
            campos.last_mut().unwrap().push(letra);
        }
    }
    campos
}

/// Lee `nmcli -t -f DEVICE,TYPE,STATE,CONNECTION device`.
pub fn analizar_dispositivos(texto: &str) -> Red {
    let mut red = Red {
        disponible: true,
        ..Default::default()
    };
    for linea in texto.lines() {
        let campos = campos_nmcli(linea);
        let [dispositivo, tipo, estado, conexion, ..] = campos.as_slice() else { continue };
        match tipo.as_str() {
            "wifi" => {
                // Si hay varias tarjetas, nos quedamos con la que esté conectada
                if red.dispositivo_wifi.is_none() || estado == "connected" {
                    red.dispositivo_wifi = Some(dispositivo.clone());
                }
                if estado == "connected" {
                    red.wifi = Some(conexion.clone());
                } else if estado.starts_with("connecting") && !conexion.is_empty() && conexion != "--" {
                    red.conectando = Some(conexion.clone());
                }
            }
            "ethernet" if estado == "connected" => red.cable = true,
            _ => {}
        }
    }
    red
}

/// Lee `nmcli -t -f IN-USE,SIGNAL,SECURITY,SSID device wifi list`. Las redes repetidas
/// (varias antenas con el mismo nombre) se juntan; las ocultas (sin nombre) no salen.
pub fn analizar_redes(texto: &str, conocidas: &[String]) -> Vec<RedWifi> {
    let mut redes: Vec<RedWifi> = Vec::new();
    for linea in texto.lines() {
        let campos = campos_nmcli(linea);
        let [en_uso, senal, seguridad, nombre, ..] = campos.as_slice() else { continue };
        if nombre.trim().is_empty() {
            continue;
        }
        let red = RedWifi {
            nombre: nombre.clone(),
            senal: senal.trim().parse().unwrap_or(0),
            segura: !seguridad.trim().is_empty() && seguridad.trim() != "--",
            conectada: en_uso.trim() == "*",
            conocida: conocidas.iter().any(|c| c == nombre),
        };
        match redes.iter_mut().find(|r| r.nombre == red.nombre) {
            Some(existente) => {
                existente.senal = existente.senal.max(red.senal);
                existente.conectada |= red.conectada;
            }
            None => redes.push(red),
        }
    }
    // Primero la conectada, luego las conocidas y después por señal
    redes.sort_by(|a, b| {
        b.conectada
            .cmp(&a.conectada)
            .then(b.conocida.cmp(&a.conocida))
            .then(b.senal.cmp(&a.senal))
    });
    redes
}

pub async fn leer_red() -> Red {
    let Ok(dispositivos) = ejecutar(&["nmcli", "-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device"]).await else {
        return Red::default();
    };
    let mut red = analizar_dispositivos(&dispositivos);
    if red.hay_wifi() {
        red.wifi_encendido = ejecutar(&["nmcli", "-t", "radio", "wifi"])
            .await
            .map(|s| s.trim() == "enabled")
            .unwrap_or(false);
    }
    if red.wifi.is_some()
        && let Ok(lista) = ejecutar(&["nmcli", "-t", "-f", "IN-USE,SIGNAL,SECURITY,SSID", "device", "wifi", "list", "--rescan", "no"]).await
        && let Some(actual) = analizar_redes(&lista, &[]).into_iter().find(|r| r.conectada)
    {
        // El nombre de verdad de la red (la conexión guardada puede llamarse distinto)
        red.senal = actual.senal;
        red.wifi = Some(actual.nombre);
    }
    red
}

/// Las redes wifi que se ven. Con `buscar`, la tarjeta vuelve a mirar (tarda unos segundos).
pub async fn redes_wifi(buscar: bool) -> Vec<RedWifi> {
    let conocidas: Vec<String> = ejecutar(&["nmcli", "-t", "-f", "NAME,TYPE", "connection", "show"])
        .await
        .unwrap_or_default()
        .lines()
        .map(campos_nmcli)
        .filter(|c| c.get(1).map(|t| t == "802-11-wireless").unwrap_or(false))
        .map(|mut c| c.swap_remove(0))
        .collect();
    let volver_a_mirar = if buscar { "yes" } else { "auto" };
    let lista = ejecutar_con_tiempo(
        &["nmcli", "-t", "-f", "IN-USE,SIGNAL,SECURITY,SSID", "device", "wifi", "list", "--rescan", volver_a_mirar],
        20,
    )
    .await
    .unwrap_or_default();
    analizar_redes(&lista, &conocidas)
}

pub async fn encender_wifi(encender: bool) -> Result<String, String> {
    ejecutar(&["nmcli", "radio", "wifi", if encender { "on" } else { "off" }]).await
}

/// ¿El error de conexión es porque falta (o está mal) la contraseña?
pub fn falta_contrasena(error: &str) -> bool {
    let error = error.to_lowercase();
    ["secrets were required", "no secrets", "psk", "password", "key-mgmt"]
        .iter()
        .any(|pista| error.contains(pista))
}

/// Conecta a una red. Sin contraseña: abierta o ya conocida.
pub async fn conectar_wifi(nombre: &str, contrasena: Option<&str>, era_conocida: bool) -> Result<String, String> {
    let resultado = match contrasena {
        Some(clave) => ejecutar_con_tiempo(&["nmcli", "device", "wifi", "connect", nombre, "password", clave], 45).await,
        None => ejecutar_con_tiempo(&["nmcli", "device", "wifi", "connect", nombre], 45).await,
    };
    // Si no ha funcionado, no dejamos guardada una conexión a medias (con la contraseña mal)
    if resultado.is_err() && !era_conocida {
        let _ = ejecutar(&["nmcli", "connection", "delete", "id", nombre]).await;
    }
    resultado
}

pub async fn desconectar_wifi(dispositivo: &str) -> Result<String, String> {
    ejecutar(&["nmcli", "device", "disconnect", dispositivo]).await
}

pub async fn olvidar_wifi(nombre: &str) -> Result<String, String> {
    ejecutar(&["nmcli", "connection", "delete", "id", nombre]).await
}

// ───────────────────────────── Modo avión ─────────────────────────────

/// (hay antenas que apagar, están todas apagadas)
pub async fn leer_avion() -> (bool, bool) {
    let Ok(salida) = ejecutar(&["rfkill", "-n", "-o", "SOFT"]).await else { return (false, false) };
    let estados: Vec<&str> = salida.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    (!estados.is_empty(), !estados.is_empty() && estados.iter().all(|e| *e == "blocked"))
}

pub async fn poner_avion(activar: bool) -> Result<String, String> {
    ejecutar(&["rfkill", if activar { "block" } else { "unblock" }, "all"]).await
}

// ───────────────────────────── Bluetooth ─────────────────────────────

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bluetooth {
    /// Hay un adaptador bluetooth
    pub disponible: bool,
    pub encendido: bool,
    /// Nombres de los dispositivos conectados
    pub conectados: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DispositivoBt {
    pub direccion: String,
    pub nombre: String,
    pub conectado: bool,
    pub emparejado: bool,
    /// Tipo según BlueZ (ej. "audio-headset", "input-mouse")
    pub tipo: String,
    pub bateria: Option<u8>,
}

impl DispositivoBt {
    pub fn icono(&self) -> &'static str {
        let tipo = self.tipo.as_str();
        if tipo.contains("audio") || tipo.contains("headset") || tipo.contains("headphone") {
            "auriculares"
        } else if tipo.contains("mouse") {
            "raton"
        } else if tipo.contains("keyboard") {
            "teclado"
        } else if tipo.contains("phone") {
            "movil"
        } else {
            "bluetooth"
        }
    }
}

/// Lee `bluetoothctl show`: (hay adaptador, encendido).
pub fn analizar_adaptador(texto: &str) -> (bool, bool) {
    let hay = texto.contains("Controller ") && !texto.contains("No default controller");
    let encendido = texto.lines().any(|l| l.trim() == "Powered: yes");
    (hay, hay && encendido)
}

/// Lee `bluetoothctl devices`: (dirección, nombre). Los que no tienen nombre de verdad
/// (solo su dirección) no salen, como en Windows.
pub fn analizar_lista_bt(texto: &str) -> Vec<(String, String)> {
    texto
        .lines()
        .filter_map(|linea| {
            let resto = linea.trim().strip_prefix("Device ")?;
            let (direccion, nombre) = resto.split_once(' ')?;
            let sin_nombre = nombre.replace('-', ":").eq_ignore_ascii_case(direccion);
            (!sin_nombre && !nombre.trim().is_empty()).then(|| (direccion.to_string(), nombre.trim().to_string()))
        })
        .collect()
}

/// Lee `bluetoothctl info <dirección>`: (tipo, batería).
pub fn analizar_info_bt(texto: &str) -> (String, Option<u8>) {
    let mut tipo = String::new();
    let mut bateria = None;
    for linea in texto.lines().map(str::trim) {
        if let Some(icono) = linea.strip_prefix("Icon: ") {
            tipo = icono.trim().to_string();
        } else if let Some(valor) = linea.strip_prefix("Battery Percentage: ") {
            // "0x50 (80)"
            bateria = valor
                .split_once('(')
                .and_then(|(_, n)| n.trim_end_matches(')').parse().ok());
        }
    }
    (tipo, bateria)
}

pub async fn leer_bluetooth() -> Bluetooth {
    let Ok(adaptador) = ejecutar_con_tiempo(&["bluetoothctl", "show"], 4).await else {
        return Bluetooth::default();
    };
    let (disponible, encendido) = analizar_adaptador(&adaptador);
    let conectados = if encendido {
        let lista = ejecutar_con_tiempo(&["bluetoothctl", "devices", "Connected"], 4).await.unwrap_or_default();
        analizar_lista_bt(&lista).into_iter().map(|(_, nombre)| nombre).collect()
    } else {
        Vec::new()
    };
    Bluetooth {
        disponible,
        encendido,
        conectados,
    }
}

/// Todos los dispositivos que conoce o ve el bluetooth: conectados, emparejados y nuevos.
pub async fn dispositivos_bt() -> Vec<DispositivoBt> {
    let todos = analizar_lista_bt(&ejecutar_con_tiempo(&["bluetoothctl", "devices"], 4).await.unwrap_or_default());
    let emparejados =
        analizar_lista_bt(&ejecutar_con_tiempo(&["bluetoothctl", "devices", "Paired"], 4).await.unwrap_or_default());
    let conectados =
        analizar_lista_bt(&ejecutar_con_tiempo(&["bluetoothctl", "devices", "Connected"], 4).await.unwrap_or_default());

    let mut lista = Vec::new();
    for (direccion, nombre) in todos.into_iter().take(30) {
        let emparejado = emparejados.iter().any(|(d, _)| *d == direccion);
        let conectado = conectados.iter().any(|(d, _)| *d == direccion);
        // El tipo y la batería solo los pedimos de los nuestros (los nuevos pueden ser muchos)
        let (tipo, bateria) = if emparejado || conectado {
            analizar_info_bt(&ejecutar_con_tiempo(&["bluetoothctl", "info", &direccion], 4).await.unwrap_or_default())
        } else {
            (String::new(), None)
        };
        lista.push(DispositivoBt {
            direccion,
            nombre,
            conectado,
            emparejado,
            tipo,
            bateria,
        });
    }
    lista.sort_by(|a, b| {
        b.conectado
            .cmp(&a.conectado)
            .then(b.emparejado.cmp(&a.emparejado))
            .then(a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase()))
    });
    lista
}

pub async fn encender_bluetooth(encender: bool) -> Result<String, String> {
    if encender {
        // Si estaba bloqueado (modo avión), primero lo desbloqueamos
        let _ = ejecutar(&["rfkill", "unblock", "bluetooth"]).await;
    }
    ejecutar_con_tiempo(&["bluetoothctl", "power", if encender { "on" } else { "off" }], 6).await
}

/// Busca dispositivos nuevos durante unos segundos.
pub async fn buscar_bt(segundos: u32) {
    let tiempo = segundos.to_string();
    let _ = ejecutar_con_tiempo(&["bluetoothctl", "--timeout", &tiempo, "scan", "on"], segundos + 4).await;
}

/// Conecta un dispositivo. Si es nuevo, primero se empareja y se marca como de confianza.
pub async fn conectar_bt(dispositivo: &DispositivoBt) -> Result<String, String> {
    let direccion = dispositivo.direccion.as_str();
    if !dispositivo.emparejado {
        ejecutar_con_tiempo(&["bluetoothctl", "pair", direccion], 30).await?;
        let _ = ejecutar(&["bluetoothctl", "trust", direccion]).await;
    }
    ejecutar_con_tiempo(&["bluetoothctl", "connect", direccion], 20).await
}

pub async fn desconectar_bt(direccion: &str) -> Result<String, String> {
    ejecutar_con_tiempo(&["bluetoothctl", "disconnect", direccion], 10).await
}

pub async fn olvidar_bt(direccion: &str) -> Result<String, String> {
    ejecutar(&["bluetoothctl", "remove", direccion]).await
}

// ───────────────────────────── Sonido ─────────────────────────────

pub const SALIDA: &str = "@DEFAULT_AUDIO_SINK@";
pub const ENTRADA: &str = "@DEFAULT_AUDIO_SOURCE@";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Volumen {
    /// Hay un dispositivo de sonido
    pub disponible: bool,
    /// De 0.0 a 1.0
    pub nivel: f64,
    pub silencio: bool,
}

impl Volumen {
    pub fn icono(&self) -> String {
        if !self.disponible || self.silencio || self.nivel <= 0.001 {
            "volumen_mute".into()
        } else if self.nivel < 0.34 {
            "volumen_1".into()
        } else if self.nivel < 0.67 {
            "volumen_2".into()
        } else {
            "volumen_3".into()
        }
    }

    pub fn porcentaje(&self) -> u32 {
        (self.nivel * 100.0).round() as u32
    }
}

/// Un altavoz, auriculares o micrófono.
#[derive(Clone, Debug, PartialEq)]
pub struct DispositivoAudio {
    pub id: u32,
    pub nombre: String,
    pub predeterminado: bool,
}

/// Lee `wpctl get-volume`: "Volume: 0.40" o "Volume: 0.40 [MUTED]".
pub fn analizar_volumen(texto: &str) -> Volumen {
    let Some(resto) = texto.trim().strip_prefix("Volume:") else { return Volumen::default() };
    let nivel = resto.split_whitespace().next().and_then(|n| n.parse::<f64>().ok());
    match nivel {
        Some(nivel) => Volumen {
            disponible: true,
            nivel: nivel.clamp(0.0, 1.0),
            silencio: resto.contains("MUTED"),
        },
        None => Volumen::default(),
    }
}

/// Lee `wpctl status` y saca las salidas (altavoces) y entradas (micrófonos) de sonido.
pub fn analizar_estado_audio(texto: &str) -> (Vec<DispositivoAudio>, Vec<DispositivoAudio>) {
    let (mut salidas, mut entradas) = (Vec::new(), Vec::new());
    let mut en_audio = false;
    // 1 = salidas, 2 = entradas, 0 = otra cosa
    let mut apartado = 0;
    for linea in texto.lines() {
        let limpia = linea.trim_start_matches(|c: char| "│├└─ ".contains(c)).trim_end();
        if !linea.starts_with([' ', '│', '├', '└']) && !limpia.is_empty() {
            // Las secciones principales van pegadas a la izquierda: "Audio", "Video", "Settings"…
            en_audio = limpia == "Audio";
            apartado = 0;
            continue;
        }
        if !en_audio || limpia.is_empty() {
            continue;
        }
        if limpia.ends_with(':') {
            apartado = match limpia {
                "Sinks:" => 1,
                "Sources:" => 2,
                _ => 0,
            };
            continue;
        }
        if apartado == 0 {
            continue;
        }
        let predeterminado = limpia.starts_with('*');
        let limpia = limpia.trim_start_matches('*').trim_start();
        let Some((id, resto)) = limpia.split_once(". ") else { continue };
        let Ok(id) = id.trim().parse::<u32>() else { continue };
        let nombre = resto.split(" [vol:").next().unwrap_or(resto).trim().to_string();
        let dispositivo = DispositivoAudio {
            id,
            nombre,
            predeterminado,
        };
        if apartado == 1 {
            salidas.push(dispositivo);
        } else {
            entradas.push(dispositivo);
        }
    }
    (salidas, entradas)
}

pub async fn leer_volumen(objetivo: &str) -> Volumen {
    ejecutar_con_tiempo(&["wpctl", "get-volume", objetivo], 4)
        .await
        .map(|texto| analizar_volumen(&texto))
        .unwrap_or_default()
}

pub async fn poner_volumen(objetivo: &str, nivel: f64) -> Result<String, String> {
    let nivel = format!("{:.2}", nivel.clamp(0.0, 1.0));
    ejecutar_con_tiempo(&["wpctl", "set-volume", "-l", "1.0", objetivo, &nivel], 4).await
}

pub async fn poner_silencio(objetivo: &str, silencio: bool) -> Result<String, String> {
    ejecutar_con_tiempo(&["wpctl", "set-mute", objetivo, if silencio { "1" } else { "0" }], 4).await
}

pub async fn dispositivos_audio() -> (Vec<DispositivoAudio>, Vec<DispositivoAudio>) {
    ejecutar_con_tiempo(&["wpctl", "status"], 4)
        .await
        .map(|texto| analizar_estado_audio(&texto))
        .unwrap_or_default()
}

pub async fn elegir_audio(id: u32) -> Result<String, String> {
    ejecutar_con_tiempo(&["wpctl", "set-default", &id.to_string()], 4).await
}

// ───────────────────────────── Brillo ─────────────────────────────

/// La pantalla con brillo regulable (portátiles), si hay: (nombre, actual, máximo).
pub fn leer_brillo() -> Option<(String, u32, u32)> {
    let carpetas = std::fs::read_dir("/sys/class/backlight").ok()?;
    carpetas.flatten().find_map(|carpeta| {
        let leer = |archivo: &str| -> Option<u32> {
            std::fs::read_to_string(carpeta.path().join(archivo)).ok()?.trim().parse().ok()
        };
        let maximo = leer("max_brightness").filter(|m| *m > 0)?;
        let actual = leer("brightness")?;
        Some((carpeta.file_name().to_string_lossy().to_string(), actual, maximo))
    })
}

/// Cambia el brillo (a través de logind, que es quien tiene permiso).
pub async fn poner_brillo(nombre: &str, valor: u32) -> Result<String, String> {
    ejecutar(&[
        "busctl",
        "call",
        "org.freedesktop.login1",
        "/org/freedesktop/login1/session/auto",
        "org.freedesktop.login1.Session",
        "SetBrightness",
        "ssu",
        "backlight",
        nombre,
        &valor.to_string(),
    ])
    .await
}

// ───────────────────────────── Batería ─────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bateria {
    pub porcentaje: u8,
    pub cargando: bool,
}

impl Bateria {
    pub fn icono(&self) -> String {
        if self.cargando && self.porcentaje < 100 {
            "bateria_cargando".into()
        } else {
            format!("bateria_{}", ((self.porcentaje as u32 + 12) / 25).min(4))
        }
    }

    pub fn descripcion(&self) -> String {
        match (self.cargando, self.porcentaje) {
            (true, 100) => "Batería: cargada".into(),
            (true, _) => format!("Batería: {} % (cargando)", self.porcentaje),
            (false, _) => format!("Batería: {} % restante", self.porcentaje),
        }
    }
}

/// La batería del ordenador (no la de un ratón o unos cascos), si tiene.
pub fn leer_bateria() -> Option<Bateria> {
    let carpetas = std::fs::read_dir("/sys/class/power_supply").ok()?;
    carpetas.flatten().map(|c| c.path()).find_map(|carpeta: PathBuf| {
        let leer = |archivo: &str| std::fs::read_to_string(carpeta.join(archivo)).ok().map(|t| t.trim().to_string());
        if leer("type")? != "Battery" || leer("scope").as_deref() == Some("Device") {
            return None;
        }
        let porcentaje = leer("capacity")?.parse::<u8>().ok()?.min(100);
        let estado = leer("status").unwrap_or_default();
        Some(Bateria {
            porcentaje,
            cargando: estado == "Charging" || estado == "Full",
        })
    })
}

// ───────────────────────────── Ahorro de energía ─────────────────────────────

pub(crate) const PERFILES: [(&str, &str, &str); 2] = [
    ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles", "net.hadess.PowerProfiles"),
    (
        "org.freedesktop.UPower.PowerProfiles",
        "/org/freedesktop/UPower/PowerProfiles",
        "org.freedesktop.UPower.PowerProfiles",
    ),
];

/// El perfil de energía ("power-saver", "balanced", "performance"), si el sistema tiene.
pub async fn leer_perfil() -> Option<String> {
    for (servicio, ruta, interfaz) in PERFILES {
        if let Ok(texto) = ejecutar_con_tiempo(&["busctl", "get-property", servicio, ruta, interfaz, "ActiveProfile"], 4).await
        {
            // Contesta: s "balanced"
            return texto.split('"').nth(1).map(str::to_string);
        }
    }
    None
}

pub async fn poner_perfil(perfil: &str) -> Result<String, String> {
    let mut ultimo_error = String::new();
    for (servicio, ruta, interfaz) in PERFILES {
        match ejecutar(&["busctl", "set-property", servicio, ruta, interfaz, "ActiveProfile", "s", perfil]).await {
            Ok(salida) => return Ok(salida),
            Err(error) => ultimo_error = error,
        }
    }
    Err(ultimo_error)
}

// ───────────────────────────── Apagar ─────────────────────────────

pub async fn sistema(accion: &str) -> Result<String, String> {
    ejecutar(&["systemctl", accion]).await
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn campos_con_dos_puntos_escapados() {
        assert_eq!(campos_nmcli(r"*:80:WPA2:Casa\:5G"), vec!["*", "80", "WPA2", "Casa:5G"]);
        assert_eq!(campos_nmcli("a::b"), vec!["a", "", "b"]);
    }

    #[test]
    fn dispositivos_de_red() {
        let red = analizar_dispositivos(
            "wlp2s0:wifi:connected:MiCasa\nenp1s0:ethernet:unavailable:\nlo:loopback:connected (externally):lo\np2p-dev-wlp2s0:wifi-p2p:disconnected:\n",
        );
        assert_eq!(red.dispositivo_wifi.as_deref(), Some("wlp2s0"));
        assert_eq!(red.wifi.as_deref(), Some("MiCasa"));
        assert!(!red.cable);

        let cable = analizar_dispositivos("enp1s0:ethernet:connected:Wired connection 1\nlo:loopback:connected (externally):lo\n");
        assert!(cable.cable && !cable.hay_wifi());
        assert_eq!(cable.icono(), "ethernet");
    }

    #[test]
    fn lista_de_redes() {
        let texto = " :35:WPA2:Vecino\n*:72:WPA2 WPA3:MiCasa\n :80:WPA2:Vecino\n :50::Bar libre\n :60:WPA2:\n";
        let redes = analizar_redes(texto, &["Trabajo".into(), "Bar libre".into()]);
        let nombres: Vec<_> = redes.iter().map(|r| r.nombre.as_str()).collect();
        assert_eq!(nombres, ["MiCasa", "Bar libre", "Vecino"]);
        assert_eq!(redes[2].senal, 80);
        assert!(!redes[1].segura && redes[1].conocida);
        assert!(redes[0].conectada && redes[0].segura);
    }

    #[test]
    fn senal_en_rayitas() {
        assert_eq!(nivel_senal(5), 1);
        assert_eq!(nivel_senal(30), 2);
        assert_eq!(nivel_senal(60), 3);
        assert_eq!(nivel_senal(95), 4);
    }

    #[test]
    fn contrasena_que_falta() {
        assert!(falta_contrasena("Error: Connection activation failed: Secrets were required, but not provided."));
        assert!(!falta_contrasena("Error: No network with SSID 'X' found."));
    }

    #[test]
    fn bluetooth() {
        assert_eq!(analizar_adaptador("Controller 00:1A:7D:DA:71:13 (public)\n\tName: pc\n\tPowered: yes\n"), (true, true));
        assert_eq!(analizar_adaptador("Controller 00:1A:7D:DA:71:13 (public)\n\tPowered: no\n"), (true, false));
        assert_eq!(analizar_adaptador("No default controller available\n"), (false, false));

        let lista = analizar_lista_bt(
            "Device 11:22:33:44:55:66 WH-1000XM4\nDevice 7A:2B:3C:4D:5E:6F 7A-2B-3C-4D-5E-6F\nDevice AA:BB:CC:DD:EE:FF MX Master 3\n",
        );
        assert_eq!(lista.len(), 2);
        assert_eq!(lista[1], ("AA:BB:CC:DD:EE:FF".to_string(), "MX Master 3".to_string()));

        let (tipo, bateria) = analizar_info_bt("Device 11:22\n\tIcon: audio-headset\n\tBattery Percentage: 0x50 (80)\n");
        assert_eq!(tipo, "audio-headset");
        assert_eq!(bateria, Some(80));
    }

    #[test]
    fn volumen() {
        assert_eq!(
            analizar_volumen("Volume: 0.40\n"),
            Volumen { disponible: true, nivel: 0.4, silencio: false }
        );
        assert!(analizar_volumen("Volume: 0.40 [MUTED]").silencio);
        assert!(!analizar_volumen("").disponible);
        assert_eq!(analizar_volumen("Volume: 0.05").icono(), "volumen_1");
    }

    #[test]
    fn estado_de_pipewire() {
        let texto = "PipeWire 'pipewire-0' [1.2.7, fer@kaze, cookie:1]
 └─ Clients:
        33. WirePlumber                         [1.2.7, fer@kaze, pid:1200]

Audio
 ├─ Devices:
 │      42. Built-in Audio                      [alsa]
 │
 ├─ Sinks:
 │  *   46. Built-in Audio Analog Stereo        [vol: 0.40]
 │      51. WH-1000XM4                          [vol: 1.00 MUTED]
 │
 ├─ Sources:
 │  *   47. Built-in Audio Analog Stereo        [vol: 1.00]
 │
 ├─ Filters:
 │
 └─ Streams:
        60. Firefox

Video
 ├─ Devices:
 │      55. Integrated Camera                   [v4l2]
 ├─ Sinks:
 │      70. Algo de vídeo
";
        let (salidas, entradas) = analizar_estado_audio(texto);
        assert_eq!(salidas.len(), 2);
        assert_eq!(salidas[0], DispositivoAudio { id: 46, nombre: "Built-in Audio Analog Stereo".into(), predeterminado: true });
        assert_eq!(salidas[1].nombre, "WH-1000XM4");
        assert!(!salidas[1].predeterminado);
        assert_eq!(entradas.len(), 1);
        assert_eq!(entradas[0].id, 47);
    }

    #[test]
    fn iconos_de_bateria() {
        assert_eq!(Bateria { porcentaje: 100, cargando: false }.icono(), "bateria_4");
        assert_eq!(Bateria { porcentaje: 50, cargando: false }.icono(), "bateria_2");
        assert_eq!(Bateria { porcentaje: 5, cargando: false }.icono(), "bateria_0");
        assert_eq!(Bateria { porcentaje: 5, cargando: true }.icono(), "bateria_cargando");
    }
}
