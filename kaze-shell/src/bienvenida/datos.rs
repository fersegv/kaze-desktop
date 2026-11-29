//! Lo que se puede elegir en la Bienvenida: idiomas, países, teclados y apps.
//! Todo son listas fijas (y las zonas horarias, del propio sistema).

use std::path::Path;

/// Un idioma para el sistema y las apps.
pub struct Idioma {
    /// Código de locale (ej. "es_ES")
    pub codigo: &'static str,
    /// Su nombre en su propio idioma
    pub nombre: &'static str,
    /// Su nombre en español (si es otro idioma)
    pub en_espanol: &'static str,
    /// El país y el teclado que se proponen al elegirlo
    pub pais: &'static str,
    pub teclado: &'static str,
}

pub const IDIOMAS: &[Idioma] = &[
    Idioma { codigo: "es_ES", nombre: "Español (España)", en_espanol: "", pais: "ES", teclado: "es" },
    Idioma { codigo: "es_MX", nombre: "Español (México)", en_espanol: "", pais: "MX", teclado: "latam" },
    Idioma { codigo: "es_AR", nombre: "Español (Argentina)", en_espanol: "", pais: "AR", teclado: "latam" },
    Idioma { codigo: "es_CO", nombre: "Español (Colombia)", en_espanol: "", pais: "CO", teclado: "latam" },
    Idioma { codigo: "es_CL", nombre: "Español (Chile)", en_espanol: "", pais: "CL", teclado: "latam" },
    Idioma { codigo: "es_PE", nombre: "Español (Perú)", en_espanol: "", pais: "PE", teclado: "latam" },
    Idioma { codigo: "es_US", nombre: "Español (Estados Unidos)", en_espanol: "", pais: "US", teclado: "latam" },
    Idioma { codigo: "ca_ES", nombre: "Català", en_espanol: "Catalán", pais: "ES", teclado: "es:cat" },
    Idioma { codigo: "eu_ES", nombre: "Euskara", en_espanol: "Euskera", pais: "ES", teclado: "es" },
    Idioma { codigo: "gl_ES", nombre: "Galego", en_espanol: "Gallego", pais: "ES", teclado: "es" },
    Idioma { codigo: "en_US", nombre: "English (United States)", en_espanol: "Inglés (Estados Unidos)", pais: "US", teclado: "us" },
    Idioma { codigo: "en_GB", nombre: "English (United Kingdom)", en_espanol: "Inglés (Reino Unido)", pais: "GB", teclado: "gb" },
    Idioma { codigo: "fr_FR", nombre: "Français", en_espanol: "Francés", pais: "FR", teclado: "fr" },
    Idioma { codigo: "de_DE", nombre: "Deutsch", en_espanol: "Alemán", pais: "DE", teclado: "de" },
    Idioma { codigo: "it_IT", nombre: "Italiano", en_espanol: "Italiano", pais: "IT", teclado: "it" },
    Idioma { codigo: "pt_PT", nombre: "Português (Portugal)", en_espanol: "Portugués (Portugal)", pais: "PT", teclado: "pt" },
    Idioma { codigo: "pt_BR", nombre: "Português (Brasil)", en_espanol: "Portugués (Brasil)", pais: "BR", teclado: "br" },
];

/// Un país o región: su nombre y su zona horaria principal.
pub struct Pais {
    pub codigo: &'static str,
    pub nombre: &'static str,
    pub zona: &'static str,
}

pub const PAISES: &[Pais] = &[
    Pais { codigo: "ES", nombre: "España", zona: "Europe/Madrid" },
    Pais { codigo: "AD", nombre: "Andorra", zona: "Europe/Andorra" },
    Pais { codigo: "MX", nombre: "México", zona: "America/Mexico_City" },
    Pais { codigo: "AR", nombre: "Argentina", zona: "America/Argentina/Buenos_Aires" },
    Pais { codigo: "BO", nombre: "Bolivia", zona: "America/La_Paz" },
    Pais { codigo: "CL", nombre: "Chile", zona: "America/Santiago" },
    Pais { codigo: "CO", nombre: "Colombia", zona: "America/Bogota" },
    Pais { codigo: "CR", nombre: "Costa Rica", zona: "America/Costa_Rica" },
    Pais { codigo: "CU", nombre: "Cuba", zona: "America/Havana" },
    Pais { codigo: "EC", nombre: "Ecuador", zona: "America/Guayaquil" },
    Pais { codigo: "SV", nombre: "El Salvador", zona: "America/El_Salvador" },
    Pais { codigo: "GQ", nombre: "Guinea Ecuatorial", zona: "Africa/Malabo" },
    Pais { codigo: "GT", nombre: "Guatemala", zona: "America/Guatemala" },
    Pais { codigo: "HN", nombre: "Honduras", zona: "America/Tegucigalpa" },
    Pais { codigo: "NI", nombre: "Nicaragua", zona: "America/Managua" },
    Pais { codigo: "PA", nombre: "Panamá", zona: "America/Panama" },
    Pais { codigo: "PY", nombre: "Paraguay", zona: "America/Asuncion" },
    Pais { codigo: "PE", nombre: "Perú", zona: "America/Lima" },
    Pais { codigo: "PR", nombre: "Puerto Rico", zona: "America/Puerto_Rico" },
    Pais { codigo: "DO", nombre: "República Dominicana", zona: "America/Santo_Domingo" },
    Pais { codigo: "UY", nombre: "Uruguay", zona: "America/Montevideo" },
    Pais { codigo: "VE", nombre: "Venezuela", zona: "America/Caracas" },
    Pais { codigo: "US", nombre: "Estados Unidos", zona: "America/New_York" },
    Pais { codigo: "CA", nombre: "Canadá", zona: "America/Toronto" },
    Pais { codigo: "BR", nombre: "Brasil", zona: "America/Sao_Paulo" },
    Pais { codigo: "PT", nombre: "Portugal", zona: "Europe/Lisbon" },
    Pais { codigo: "FR", nombre: "Francia", zona: "Europe/Paris" },
    Pais { codigo: "DE", nombre: "Alemania", zona: "Europe/Berlin" },
    Pais { codigo: "IT", nombre: "Italia", zona: "Europe/Rome" },
    Pais { codigo: "GB", nombre: "Reino Unido", zona: "Europe/London" },
    Pais { codigo: "IE", nombre: "Irlanda", zona: "Europe/Dublin" },
    Pais { codigo: "NL", nombre: "Países Bajos", zona: "Europe/Amsterdam" },
    Pais { codigo: "BE", nombre: "Bélgica", zona: "Europe/Brussels" },
    Pais { codigo: "CH", nombre: "Suiza", zona: "Europe/Zurich" },
    Pais { codigo: "AT", nombre: "Austria", zona: "Europe/Vienna" },
    Pais { codigo: "SE", nombre: "Suecia", zona: "Europe/Stockholm" },
    Pais { codigo: "NO", nombre: "Noruega", zona: "Europe/Oslo" },
    Pais { codigo: "DK", nombre: "Dinamarca", zona: "Europe/Copenhagen" },
    Pais { codigo: "PL", nombre: "Polonia", zona: "Europe/Warsaw" },
    Pais { codigo: "GR", nombre: "Grecia", zona: "Europe/Athens" },
    Pais { codigo: "MA", nombre: "Marruecos", zona: "Africa/Casablanca" },
    Pais { codigo: "JP", nombre: "Japón", zona: "Asia/Tokyo" },
    Pais { codigo: "AU", nombre: "Australia", zona: "Australia/Sydney" },
];

pub fn pais(codigo: &str) -> Option<&'static Pais> {
    PAISES.iter().find(|p| p.codigo == codigo)
}

pub fn idioma(codigo: &str) -> Option<&'static Idioma> {
    IDIOMAS.iter().find(|i| i.codigo == codigo)
}

/// Una distribución de teclado. `clave` es "distribución" o "distribución:variante".
pub struct Teclado {
    pub clave: &'static str,
    pub nombre: &'static str,
    /// Teclas que lo distinguen (para la pista de debajo)
    pub pista: &'static str,
}

pub const TECLADOS: &[Teclado] = &[
    Teclado { clave: "es", nombre: "Español (España)", pista: "Tiene ñ, ç y la tecla º" },
    Teclado { clave: "latam", nombre: "Español (Latinoamérica)", pista: "Tiene ñ, la @ en AltGr+Q y la tecla |" },
    Teclado { clave: "es:cat", nombre: "Catalán", pista: "Como el español, con ŀ en AltGr+L" },
    Teclado { clave: "us", nombre: "Inglés (Estados Unidos)", pista: "Sin ñ; @ en Mayús+2" },
    Teclado { clave: "us:intl", nombre: "Inglés (EE. UU., internacional)", pista: "Con acentos: ' + a = á" },
    Teclado { clave: "gb", nombre: "Inglés (Reino Unido)", pista: "Con £ en Mayús+3" },
    Teclado { clave: "fr", nombre: "Francés", pista: "AZERTY" },
    Teclado { clave: "de", nombre: "Alemán", pista: "QWERTZ, con ß y ü" },
    Teclado { clave: "it", nombre: "Italiano", pista: "Con ò, à, ù" },
    Teclado { clave: "pt", nombre: "Portugués (Portugal)", pista: "Con ç y acentos" },
    Teclado { clave: "br", nombre: "Portugués (Brasil)", pista: "ABNT2, con ç" },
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
    pub detalle: &'static str,
    /// Un icono nuestro según lo que hace (no usamos los logos de nadie)
    pub icono: &'static str,
    /// Color de su cuadrado
    pub color: (u8, u8, u8),
    /// Ya viene con Kaze OS (se instala sola en el primer arranque)
    pub incluida: bool,
}

pub const APPS: &[App] = &[
    App { id: "com.google.Chrome", nombre: "Chrome", detalle: "Navegador de Google", icono: "globo", color: (0x2f, 0x7d, 0xd6), incluida: true },
    App { id: "com.spotify.Client", nombre: "Spotify", detalle: "Música", icono: "musica", color: (0x1d, 0x9a, 0x52), incluida: true },
    App { id: "com.discordapp.Discord", nombre: "Discord", detalle: "Chat y voz", icono: "auriculares", color: (0x58, 0x65, 0xd8), incluida: true },
    App { id: "com.valvesoftware.Steam", nombre: "Steam", detalle: "Juegos", icono: "play", color: (0x24, 0x3a, 0x5a), incluida: true },
    App { id: "org.videolan.VLC", nombre: "VLC", detalle: "Vídeos", icono: "videos", color: (0xe0, 0x78, 0x1c), incluida: true },
    App { id: "org.libreoffice.LibreOffice", nombre: "LibreOffice", detalle: "Documentos", icono: "documento", color: (0x1f, 0x8a, 0x70), incluida: true },
    App { id: "org.mozilla.firefox", nombre: "Firefox", detalle: "Navegador", icono: "globo", color: (0xd8, 0x55, 0x2b), incluida: false },
    App { id: "org.telegram.desktop", nombre: "Telegram", detalle: "Mensajes", icono: "avion", color: (0x2a, 0x9c, 0xd8), incluida: false },
    App { id: "com.obsproject.Studio", nombre: "OBS Studio", detalle: "Grabar y emitir", icono: "pantalla", color: (0x3a, 0x3a, 0x44), incluida: false },
    App { id: "org.gimp.GIMP", nombre: "GIMP", detalle: "Editar fotos", icono: "fondo", color: (0x7a, 0x6a, 0x52), incluida: false },
    App { id: "org.kde.krita", nombre: "Krita", detalle: "Dibujar", icono: "personalizar", color: (0xc0, 0x3a, 0x6a), incluida: false },
    App { id: "org.kde.kdenlive", nombre: "Kdenlive", detalle: "Editar vídeo", icono: "videos", color: (0x3a, 0x6a, 0xc0), incluida: false },
    App { id: "org.blender.Blender", nombre: "Blender", detalle: "3D", icono: "chip", color: (0xe8, 0x7d, 0x0d), incluida: false },
    App { id: "org.godotengine.Godot", nombre: "Godot", detalle: "Crear juegos", icono: "widgets", color: (0x47, 0x8c, 0xbf), incluida: false },
    App { id: "com.visualstudio.code", nombre: "VS Code", detalle: "Programar", icono: "terminal", color: (0x23, 0x7a, 0xcc), incluida: false },
    App { id: "org.mozilla.Thunderbird", nombre: "Thunderbird", detalle: "Correo", icono: "nube", color: (0x2a, 0x5f, 0xb0), incluida: false },
    App { id: "md.obsidian.Obsidian", nombre: "Obsidian", detalle: "Notas", icono: "nota", color: (0x6c, 0x4a, 0xc4), incluida: false },
    App { id: "org.audacityteam.Audacity", nombre: "Audacity", detalle: "Grabar audio", icono: "microfono", color: (0x24, 0x4f, 0x9a), incluida: false },
    App { id: "com.heroicgameslauncher.hgl", nombre: "Heroic", detalle: "Juegos de Epic y GOG", icono: "play", color: (0x6b, 0x3f, 0xa0), incluida: false },
    App { id: "com.usebottles.bottles", nombre: "Bottles", detalle: "Apps de Windows", icono: "ventana", color: (0x8a, 0x2a, 0x3a), incluida: false },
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
        return Some("Escribe un nombre de usuario");
    }
    if usuario.len() > 32 {
        return Some("El nombre de usuario es demasiado largo");
    }
    let mut letras = usuario.chars();
    let primera = letras.next().unwrap_or('0');
    if !(primera.is_ascii_lowercase() || primera == '_') {
        return Some("El nombre de usuario tiene que empezar por una letra");
    }
    if !usuario.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') {
        return Some("Solo minúsculas sin acentos, números, «-» y «_»");
    }
    if RESERVADOS.contains(&usuario) || existe(usuario) {
        return Some("Ese nombre de usuario ya está cogido");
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
        (1..=5, _) => (1, "Muy corta"),
        (6..=7, _) | (8..=11, 0..=1) => (1, "Floja"),
        (8..=11, _) | (12.., 0..=1) => (2, "Está bien"),
        _ => (3, "Muy buena"),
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

/// "America/Argentina/Buenos_Aires" → "Buenos Aires" (y algunas, en español).
pub fn nombre_zona(id: &str) -> String {
    let ciudad = id.rsplit('/').next().unwrap_or(id).replace('_', " ");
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

/// Días y meses en español (no dependemos del idioma del sistema).
pub const DIAS: [&str; 7] = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];
pub const MESES: [&str; 12] =
    ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];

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
