//! Lo que se puede elegir en la Bienvenida: idiomas, países, teclados y apps.
//! Todo son listas fijas (y las zonas horarias, del propio sistema). Los nombres en
//! cada idioma están en `textos.rs`.

use std::path::Path;

use super::textos::{T, t};

/// Un idioma para el sistema y las apps.
pub struct Idioma {
    /// Código de locale (ej. "es_ES")
    pub codigo: &'static str,
    /// Su nombre en su propio idioma
    pub nombre: &'static str,
    /// El país y el teclado que se proponen al elegirlo
    pub pais: &'static str,
    pub teclado: &'static str,
}

pub const IDIOMAS: &[Idioma] = &[
    Idioma { codigo: "es_ES", nombre: "Español (España)", pais: "ES", teclado: "es" },
    Idioma { codigo: "es_MX", nombre: "Español (México)", pais: "MX", teclado: "latam" },
    Idioma { codigo: "es_AR", nombre: "Español (Argentina)", pais: "AR", teclado: "latam" },
    Idioma { codigo: "es_CO", nombre: "Español (Colombia)", pais: "CO", teclado: "latam" },
    Idioma { codigo: "es_CL", nombre: "Español (Chile)", pais: "CL", teclado: "latam" },
    Idioma { codigo: "es_PE", nombre: "Español (Perú)", pais: "PE", teclado: "latam" },
    Idioma { codigo: "es_US", nombre: "Español (Estados Unidos)", pais: "US", teclado: "latam" },
    Idioma { codigo: "ca_ES", nombre: "Català", pais: "ES", teclado: "es:cat" },
    Idioma { codigo: "eu_ES", nombre: "Euskara", pais: "ES", teclado: "es" },
    Idioma { codigo: "gl_ES", nombre: "Galego", pais: "ES", teclado: "es" },
    Idioma { codigo: "en_US", nombre: "English (United States)", pais: "US", teclado: "us" },
    Idioma { codigo: "en_GB", nombre: "English (United Kingdom)", pais: "GB", teclado: "gb" },
    Idioma { codigo: "fr_FR", nombre: "Français", pais: "FR", teclado: "fr" },
    Idioma { codigo: "de_DE", nombre: "Deutsch", pais: "DE", teclado: "de" },
    Idioma { codigo: "it_IT", nombre: "Italiano", pais: "IT", teclado: "it" },
    Idioma { codigo: "pt_PT", nombre: "Português (Portugal)", pais: "PT", teclado: "pt" },
    Idioma { codigo: "pt_BR", nombre: "Português (Brasil)", pais: "BR", teclado: "br" },
];

/// Un país o región y su zona horaria principal (el nombre, en `textos::pais`).
pub struct Pais {
    pub codigo: &'static str,
    pub zona: &'static str,
}

pub const PAISES: &[Pais] = &[
    Pais { codigo: "ES", zona: "Europe/Madrid" },
    Pais { codigo: "AD", zona: "Europe/Andorra" },
    Pais { codigo: "MX", zona: "America/Mexico_City" },
    Pais { codigo: "AR", zona: "America/Argentina/Buenos_Aires" },
    Pais { codigo: "BO", zona: "America/La_Paz" },
    Pais { codigo: "CL", zona: "America/Santiago" },
    Pais { codigo: "CO", zona: "America/Bogota" },
    Pais { codigo: "CR", zona: "America/Costa_Rica" },
    Pais { codigo: "CU", zona: "America/Havana" },
    Pais { codigo: "EC", zona: "America/Guayaquil" },
    Pais { codigo: "SV", zona: "America/El_Salvador" },
    Pais { codigo: "GQ", zona: "Africa/Malabo" },
    Pais { codigo: "GT", zona: "America/Guatemala" },
    Pais { codigo: "HN", zona: "America/Tegucigalpa" },
    Pais { codigo: "NI", zona: "America/Managua" },
    Pais { codigo: "PA", zona: "America/Panama" },
    Pais { codigo: "PY", zona: "America/Asuncion" },
    Pais { codigo: "PE", zona: "America/Lima" },
    Pais { codigo: "PR", zona: "America/Puerto_Rico" },
    Pais { codigo: "DO", zona: "America/Santo_Domingo" },
    Pais { codigo: "UY", zona: "America/Montevideo" },
    Pais { codigo: "VE", zona: "America/Caracas" },
    Pais { codigo: "US", zona: "America/New_York" },
    Pais { codigo: "CA", zona: "America/Toronto" },
    Pais { codigo: "BR", zona: "America/Sao_Paulo" },
    Pais { codigo: "PT", zona: "Europe/Lisbon" },
    Pais { codigo: "FR", zona: "Europe/Paris" },
    Pais { codigo: "DE", zona: "Europe/Berlin" },
    Pais { codigo: "IT", zona: "Europe/Rome" },
    Pais { codigo: "GB", zona: "Europe/London" },
    Pais { codigo: "IE", zona: "Europe/Dublin" },
    Pais { codigo: "NL", zona: "Europe/Amsterdam" },
    Pais { codigo: "BE", zona: "Europe/Brussels" },
    Pais { codigo: "CH", zona: "Europe/Zurich" },
    Pais { codigo: "AT", zona: "Europe/Vienna" },
    Pais { codigo: "SE", zona: "Europe/Stockholm" },
    Pais { codigo: "NO", zona: "Europe/Oslo" },
    Pais { codigo: "DK", zona: "Europe/Copenhagen" },
    Pais { codigo: "PL", zona: "Europe/Warsaw" },
    Pais { codigo: "GR", zona: "Europe/Athens" },
    Pais { codigo: "MA", zona: "Africa/Casablanca" },
    Pais { codigo: "JP", zona: "Asia/Tokyo" },
    Pais { codigo: "AU", zona: "Australia/Sydney" },
];

pub fn pais(codigo: &str) -> Option<&'static Pais> {
    PAISES.iter().find(|p| p.codigo == codigo)
}

pub fn idioma(codigo: &str) -> Option<&'static Idioma> {
    IDIOMAS.iter().find(|i| i.codigo == codigo)
}

/// Una distribución de teclado. `clave` es "distribución" o "distribución:variante"
/// (el nombre, en `textos::teclado`).
pub struct Teclado {
    pub clave: &'static str,
    /// Teclas que lo distinguen (sin palabras: vale en cualquier idioma)
    pub pista: &'static str,
}

pub const TECLADOS: &[Teclado] = &[
    Teclado { clave: "es", pista: "ñ  ç  º  ¡" },
    Teclado { clave: "latam", pista: "ñ  ¿  ¡  AltGr+Q = @" },
    Teclado { clave: "es:cat", pista: "ñ  ç  ŀ" },
    Teclado { clave: "us", pista: "⇧2 = @" },
    Teclado { clave: "us:intl", pista: "'  +  a = á" },
    Teclado { clave: "gb", pista: "⇧3 = £" },
    Teclado { clave: "fr", pista: "AZERTY  é  è  à" },
    Teclado { clave: "de", pista: "QWERTZ  ß  ü  ö" },
    Teclado { clave: "it", pista: "ò  à  ù  è" },
    Teclado { clave: "pt", pista: "ç  º  ´" },
    Teclado { clave: "br", pista: "ABNT2  ç" },
];

/// "es:cat" → ("es", "cat")
pub fn partes_teclado(clave: &str) -> (&str, &str) {
    clave.split_once(':').unwrap_or((clave, ""))
}

pub fn teclado(clave: &str) -> Option<&'static Teclado> {
    TECLADOS.iter().find(|t| t.clave == clave)
}

/// Una app de Flathub que se puede instalar al terminar.
pub struct App {
    pub id: &'static str,
    pub nombre: &'static str,
    pub detalle: T,
    /// Un icono nuestro según lo que hace (no usamos los logos de nadie)
    pub icono: &'static str,
    /// Color de su cuadrado
    pub color: (u8, u8, u8),
    /// Ya viene con Kaze OS (se instala sola en el primer arranque)
    pub incluida: bool,
}

pub const APPS: &[App] = &[
    App { id: "com.google.Chrome", nombre: "Chrome", detalle: T::DNavegadorGoogle, icono: "globo", color: (0x2f, 0x7d, 0xd6), incluida: true },
    App { id: "com.spotify.Client", nombre: "Spotify", detalle: T::DMusica, icono: "musica", color: (0x1d, 0x9a, 0x52), incluida: true },
    App { id: "com.discordapp.Discord", nombre: "Discord", detalle: T::DChat, icono: "auriculares", color: (0x58, 0x65, 0xd8), incluida: true },
    App { id: "com.valvesoftware.Steam", nombre: "Steam", detalle: T::DJuegos, icono: "play", color: (0x24, 0x3a, 0x5a), incluida: true },
    App { id: "org.videolan.VLC", nombre: "VLC", detalle: T::DVideos, icono: "videos", color: (0xe0, 0x78, 0x1c), incluida: true },
    App { id: "org.libreoffice.LibreOffice", nombre: "LibreOffice", detalle: T::DDocumentos, icono: "documento", color: (0x1f, 0x8a, 0x70), incluida: true },
    App { id: "org.mozilla.firefox", nombre: "Firefox", detalle: T::DNavegador, icono: "globo", color: (0xd8, 0x55, 0x2b), incluida: false },
    App { id: "org.telegram.desktop", nombre: "Telegram", detalle: T::DMensajes, icono: "avion", color: (0x2a, 0x9c, 0xd8), incluida: false },
    App { id: "com.obsproject.Studio", nombre: "OBS Studio", detalle: T::DGrabar, icono: "pantalla", color: (0x3a, 0x3a, 0x44), incluida: false },
    App { id: "org.gimp.GIMP", nombre: "GIMP", detalle: T::DFotos, icono: "fondo", color: (0x7a, 0x6a, 0x52), incluida: false },
    App { id: "org.kde.krita", nombre: "Krita", detalle: T::DDibujar, icono: "personalizar", color: (0xc0, 0x3a, 0x6a), incluida: false },
    App { id: "org.kde.kdenlive", nombre: "Kdenlive", detalle: T::DEditarVideo, icono: "videos", color: (0x3a, 0x6a, 0xc0), incluida: false },
    App { id: "org.blender.Blender", nombre: "Blender", detalle: T::D3d, icono: "chip", color: (0xe8, 0x7d, 0x0d), incluida: false },
    App { id: "org.godotengine.Godot", nombre: "Godot", detalle: T::DCrearJuegos, icono: "widgets", color: (0x47, 0x8c, 0xbf), incluida: false },
    App { id: "com.visualstudio.code", nombre: "VS Code", detalle: T::DProgramar, icono: "terminal", color: (0x23, 0x7a, 0xcc), incluida: false },
    App { id: "org.mozilla.Thunderbird", nombre: "Thunderbird", detalle: T::DCorreo, icono: "nube", color: (0x2a, 0x5f, 0xb0), incluida: false },
    App { id: "md.obsidian.Obsidian", nombre: "Obsidian", detalle: T::DNotas, icono: "nota", color: (0x6c, 0x4a, 0xc4), incluida: false },
    App { id: "org.audacityteam.Audacity", nombre: "Audacity", detalle: T::DAudio, icono: "microfono", color: (0x24, 0x4f, 0x9a), incluida: false },
    App { id: "com.heroicgameslauncher.hgl", nombre: "Heroic", detalle: T::DEpic, icono: "play", color: (0x6b, 0x3f, 0xa0), incluida: false },
    App { id: "com.usebottles.bottles", nombre: "Bottles", detalle: T::DWindows, icono: "ventana", color: (0x8a, 0x2a, 0x3a), incluida: false },
];

/// Saludos en varios idiomas para la primera pantalla.
pub const SALUDOS: &[&str] = &[
    "Hola", "Hello", "Bonjour", "Hallo", "Ciao", "Olá", "Bon dia", "Kaixo", "Ola", "Hej", "Привет", "こんにちは", "안녕하세요",
    "你好", "مرحبا", "Γειά σου",
];

// ───────────── Cuenta ─────────────

/// "Fernando Pérez" → "fernando". Solo minúsculas sin acentos, números, "-" y "_".
pub fn usuario_desde_nombre(nombre: &str) -> String {
    let primera = nombre.split_whitespace().next().unwrap_or("");
    let mut usuario: String = primera.chars().filter_map(sin_acento).collect();
    // No puede empezar por un número ni por "-"
    while usuario.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
        usuario.remove(0);
    }
    usuario.truncate(32);
    usuario
}

fn sin_acento(c: char) -> Option<char> {
    let c = c.to_lowercase().next()?;
    Some(match c {
        'a'..='z' | '0'..='9' | '_' | '-' => c,
        'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        _ => return None,
    })
}

/// Nombres que no se pueden usar (son del sistema).
const RESERVADOS: &[&str] = &[
    "root", "bin", "daemon", "adm", "lp", "sync", "shutdown", "halt", "mail", "operator", "games", "ftp", "nobody",
    "kaze-bienvenida", "sddm", "gdm", "polkitd", "dbus", "systemd-network", "admin", "wheel", "users", "kaze",
];

/// ¿Vale como nombre de usuario? Si no, por qué.
pub fn problema_usuario(usuario: &str, existe: impl Fn(&str) -> bool) -> Option<&'static str> {
    if usuario.is_empty() {
        return Some(t(T::ErrUsuarioVacio));
    }
    if usuario.len() > 32 {
        return Some(t(T::ErrUsuarioLargo));
    }
    let mut letras = usuario.chars();
    let primera = letras.next().unwrap_or('0');
    if !(primera.is_ascii_lowercase() || primera == '_') {
        return Some(t(T::ErrUsuarioLetra));
    }
    if !usuario.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') {
        return Some(t(T::ErrUsuarioCaracteres));
    }
    if RESERVADOS.contains(&usuario) || existe(usuario) {
        return Some(t(T::ErrUsuarioCogido));
    }
    None
}

/// Qué tal es una contraseña: (0 a 3, texto).
pub fn fuerza_clave(clave: &str) -> (u8, &'static str) {
    let largo = clave.chars().count();
    let tipos = [
        clave.chars().any(|c| c.is_lowercase()),
        clave.chars().any(|c| c.is_uppercase()),
        clave.chars().any(|c| c.is_ascii_digit()),
        clave.chars().any(|c| !c.is_alphanumeric()),
    ]
    .iter()
    .filter(|t| **t)
    .count();
    match (largo, tipos) {
        (0, _) => (0, ""),
        (1..=5, _) => (1, t(T::FuerzaMuyCorta)),
        (6..=7, _) | (8..=11, 0..=1) => (1, t(T::FuerzaFloja)),
        (8..=11, _) | (12.., 0..=1) => (2, t(T::FuerzaBien)),
        _ => (3, t(T::FuerzaMuyBuena)),
    }
}

/// "PC de Fer" → "pc-de-fer" (el nombre del equipo en la red).
pub fn nombre_red(equipo: &str) -> String {
    let mut nombre = String::new();
    for c in equipo.chars() {
        match sin_acento(c) {
            Some('_') | None if c.is_whitespace() || c == '_' || c == '.' => nombre.push('-'),
            Some(c) => nombre.push(c),
            None => {}
        }
    }
    let mut limpio = String::new();
    for c in nombre.chars() {
        if c == '-' && (limpio.is_empty() || limpio.ends_with('-')) {
            continue;
        }
        limpio.push(c);
    }
    let mut limpio = limpio.trim_end_matches('-').to_string();
    limpio.truncate(63);
    let limpio = limpio.trim_end_matches('-').to_string();
    if limpio.is_empty() { "kaze".into() } else { limpio }
}

// ───────────── Zonas horarias ─────────────

/// Una zona horaria de un país.
#[derive(Clone, Debug, PartialEq)]
pub struct Zona {
    /// "Europe/Madrid"
    pub id: String,
    /// Lo que se enseña: "Madrid", "Canarias"…
    pub nombre: String,
}

/// Las zonas horarias de un país, sacadas del propio sistema (zone.tab).
pub fn zonas_de(pais: &str) -> Vec<Zona> {
    let texto = ["/usr/share/zoneinfo/zone.tab", "/run/host/usr/share/zoneinfo/zone.tab"]
        .iter()
        .find_map(|ruta| std::fs::read_to_string(ruta).ok())
        .unwrap_or_default();
    let mut zonas = leer_zone_tab(&texto, pais);
    if zonas.is_empty()
        && let Some(p) = self::pais(pais)
    {
        zonas.push(Zona { id: p.zona.into(), nombre: nombre_zona(p.zona) });
    }
    // La principal del país la primera
    if let Some(principal) = self::pais(pais).map(|p| p.zona)
        && let Some(posicion) = zonas.iter().position(|z| z.id == principal)
    {
        let zona = zonas.remove(posicion);
        zonas.insert(0, zona);
    }
    zonas
}

/// Las líneas de zone.tab de un país (separadas por tabuladores):
/// `ES +4024-00341 Europe/Madrid Spain (mainland)`.
pub fn leer_zone_tab(texto: &str, pais: &str) -> Vec<Zona> {
    texto
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut campos = l.split('\t');
            let codigo = campos.next()?;
            let _coordenadas = campos.next()?;
            let id = campos.next()?;
            (codigo == pais).then(|| Zona { id: id.to_string(), nombre: nombre_zona(id) })
        })
        .collect()
}

/// "America/Argentina/Buenos_Aires" → "Buenos Aires" (y en español, algunas traducidas).
pub fn nombre_zona(id: &str) -> String {
    let ciudad = id.rsplit('/').next().unwrap_or(id).replace('_', " ");
    if super::textos::actual() != super::textos::Lengua::Es {
        return ciudad;
    }
    let traducida = match ciudad.as_str() {
        "Canary" => "Canarias",
        "Mexico City" => "Ciudad de México",
        "Ceuta" => "Ceuta y Melilla",
        "Havana" => "La Habana",
        "Asuncion" => "Asunción",
        "Bogota" => "Bogotá",
        "Sao Paulo" => "São Paulo",
        "Lisbon" => "Lisboa",
        "Madeira" => "Madeira",
        "Azores" => "Azores",
        "London" => "Londres",
        "Rome" => "Roma",
        "Brussels" => "Bruselas",
        "Zurich" => "Zúrich",
        "Vienna" => "Viena",
        "Warsaw" => "Varsovia",
        "Athens" => "Atenas",
        "Copenhagen" => "Copenhague",
        "Stockholm" => "Estocolmo",
        "Berlin" => "Berlín",
        "Paris" => "París",
        "Amsterdam" => "Ámsterdam",
        "Tokyo" => "Tokio",
        "Sydney" => "Sídney",
        "New York" => "Nueva York (Este)",
        "Chicago" => "Chicago (Centro)",
        "Denver" => "Denver (Montaña)",
        "Phoenix" => "Phoenix (Arizona)",
        "Los Angeles" => "Los Ángeles (Pacífico)",
        "Anchorage" => "Anchorage (Alaska)",
        "Honolulu" => "Honolulu (Hawái)",
        "Easter" => "Isla de Pascua",
        "Galapagos" => "Galápagos",
        "Cancun" => "Cancún",
        "Merida" => "Mérida",
        "Mazatlan" => "Mazatlán",
        "Tijuana" => "Tijuana",
        "Monterrey" => "Monterrey",
        "Punta Arenas" => "Punta Arenas",
        other => return other.to_string(),
    };
    traducida.to_string()
}

/// Los idiomas que el sistema tiene instalados (`locale -a`), en forma "es_ES".
/// Si no se puede saber, `None` (y se enseñan todos).
pub fn idiomas_instalados() -> Option<Vec<String>> {
    let salida = std::process::Command::new("locale").arg("-a").output().ok()?;
    let texto = String::from_utf8_lossy(&salida.stdout);
    let lista: Vec<String> = texto
        .lines()
        .filter(|l| l.to_lowercase().contains("utf"))
        .map(|l| l.split('.').next().unwrap_or(l).to_string())
        .collect();
    (!lista.is_empty()).then_some(lista)
}

/// Lo que el sistema tiene puesto ahora: (idioma, zona horaria, teclado).
pub fn actuales() -> (Option<String>, Option<String>, Option<String>) {
    let idioma = std::fs::read_to_string("/etc/locale.conf").ok().and_then(|t| {
        t.lines()
            .find_map(|l| l.strip_prefix("LANG="))
            .map(|v| v.trim_matches('"').split('.').next().unwrap_or("").to_string())
    });
    let zona = std::fs::read_link("/etc/localtime").ok().and_then(|ruta| {
        let texto = ruta.to_string_lossy().to_string();
        texto.split_once("zoneinfo/").map(|(_, zona)| zona.to_string())
    });
    let teclado = std::fs::read_to_string("/etc/X11/xorg.conf.d/00-keyboard.conf").ok().and_then(|t| {
        let valor = |clave: &str| {
            t.lines()
                .find(|l| l.contains(clave))
                .and_then(|l| l.split('"').nth(3))
                .map(|v| v.trim().to_string())
                .unwrap_or_default()
        };
        let (distribucion, variante) = (valor("XkbLayout"), valor("XkbVariant"));
        let distribucion = distribucion.split(',').next().unwrap_or("").to_string();
        let variante = variante.split(',').next().unwrap_or("").to_string();
        (!distribucion.is_empty()).then(|| {
            if variante.is_empty() { distribucion } else { format!("{distribucion}:{variante}") }
        })
    });
    (idioma, zona, teclado)
}

/// ¿Existe ya este usuario en el sistema?
pub fn usuario_existe(usuario: &str) -> bool {
    let Ok(nombre) = std::ffi::CString::new(usuario) else { return false };
    unsafe extern "C" {
        fn getpwnam(nombre: *const std::ffi::c_char) -> *mut std::ffi::c_void;
    }
    // SAFETY: getpwnam solo lee el nombre; miramos si devuelve algo
    !unsafe { getpwnam(nombre.as_ptr()) }.is_null()
}

/// ¿La app ya está instalada (para todos o solo para ti)?
pub fn app_instalada(id: &str) -> bool {
    let tuya = kaze_ui::sistema::casa().join(".local/share/flatpak/app").join(id);
    [Path::new("/var/lib/flatpak/app").join(id), tuya].iter().any(|r| r.exists())
}


#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn usuarios() {
        assert_eq!(usuario_desde_nombre("Fernando Pérez"), "fernando");
        assert_eq!(usuario_desde_nombre("Ñandú"), "nandu");
        assert_eq!(usuario_desde_nombre("  José-María "), "jose-maria");
        assert_eq!(usuario_desde_nombre("3D Artist"), "d");
        assert_eq!(usuario_desde_nombre(""), "");
        let nadie = |_: &str| false;
        assert_eq!(problema_usuario("fer", nadie), None);
        assert!(problema_usuario("", nadie).is_some());
        assert!(problema_usuario("Fer", nadie).is_some());
        assert!(problema_usuario("1fer", nadie).is_some());
        assert!(problema_usuario("fer pérez", nadie).is_some());
        assert!(problema_usuario("root", nadie).is_some());
        assert!(problema_usuario("ana", |u| u == "ana").is_some());
    }

    #[test]
    fn claves() {
        assert_eq!(fuerza_clave("").0, 0);
        assert_eq!(fuerza_clave("abc").0, 1);
        assert_eq!(fuerza_clave("abcdefgh").0, 1);
        assert_eq!(fuerza_clave("Abcdefg8").0, 2);
        assert_eq!(fuerza_clave("Kaze-es-guapo-2026").0, 3);
    }

    #[test]
    fn nombres_de_equipo() {
        assert_eq!(nombre_red("PC de Fer"), "pc-de-fer");
        assert_eq!(nombre_red("  Portátil   Ñu!! "), "portatil-nu");
        assert_eq!(nombre_red("¿?"), "kaze");
    }

    #[test]
    fn zonas() {
        let texto = "# comentario\nES\t+4024-00341\tEurope/Madrid\tSpain (mainland)\nES\t+3553-00519\tAfrica/Ceuta\tCeuta, Melilla\nES\t+2806-01524\tAtlantic/Canary\tCanary Islands\nFR\t+4852+00220\tEurope/Paris\n";
        let zonas = leer_zone_tab(texto, "ES");
        assert_eq!(zonas.len(), 3);
        assert_eq!(zonas[2].nombre, "Canarias");
        assert_eq!(nombre_zona("America/Argentina/Buenos_Aires"), "Buenos Aires");
    }

    #[test]
    fn listas_coherentes() {
        for idioma in IDIOMAS {
            assert!(pais(idioma.pais).is_some(), "{}", idioma.codigo);
            assert!(teclado(idioma.teclado).is_some(), "{}", idioma.codigo);
        }
        assert_eq!(partes_teclado("es:cat"), ("es", "cat"));
        assert_eq!(partes_teclado("us"), ("us", ""));
        for app in APPS {
            assert!(kaze_ui::iconos::textura(app.icono).is_some(), "{}", app.icono);
        }
    }
}
