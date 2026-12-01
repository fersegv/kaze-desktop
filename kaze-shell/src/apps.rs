//! Las apps instaladas: dónde están, cómo se buscan y cómo se abren.
//!
//! En Linux cada app instalada deja un archivo `.desktop` (un texto con su nombre,
//! su icono y el comando para abrirla). Aquí los leemos nosotros, sin librerías.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Command,
};

/// Una app que se puede abrir desde el menú inicio.
#[derive(Debug, Clone)]
pub struct App {
    /// Nombre que se ve (en español si la app lo trae traducido)
    pub nombre: String,
    /// Descripción corta (ej. "Navegador web")
    pub descripcion: String,
    /// Palabras extra para el buscador
    pub palabras: Vec<String>,
    /// Nombre del icono o ruta a una imagen
    pub icono: String,
    /// Comando para abrirla, ya separado en partes
    comando: Vec<String>,
    /// ¿Hay que abrirla dentro de una terminal?
    en_terminal: bool,
    /// ¿Está instalada fuera de la "caja" de desarrollo (en Kaze OS)?
    del_sistema: bool,
    /// Su archivo `.desktop` (las de Kaze no tienen)
    pub archivo: Option<PathBuf>,
    /// Su identificador: el nombre de su `.desktop` sin la extensión
    /// (ej. "org.kde.konsole"); las de Kaze, "kaze:archivos"
    pub id: String,
    /// El nombre con el que se presentan sus ventanas, si no es el identificador
    /// (`StartupWMClass`; ej. "Google-chrome", "spotify")
    pub clase: String,
    /// Herramientas del sistema y piezas de otros escritorios: no salen en el menú
    /// de entrada, pero se encuentran al buscar
    pub secundaria: bool,
}

/// Carpetas donde buscar apps. Las primeras mandan si una app está repetida.
fn carpetas() -> Vec<(PathBuf, bool)> {
    let casa = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let datos_usuario = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| casa.join(".local/share"));
    let datos_sistema = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());

    let mut lista = vec![
        (datos_usuario.join("applications"), false),
        (datos_usuario.join("flatpak/exports/share/applications"), false),
    ];
    lista.extend(
        datos_sistema
            .split(':')
            .filter(|c| !c.is_empty())
            .map(|c| (Path::new(c).join("applications"), false)),
    );
    lista.push((PathBuf::from("/var/lib/flatpak/exports/share/applications"), false));

    // En la caja de desarrollo, el sistema de verdad (Kaze OS) está en /run/host
    let anfitrion = Path::new("/run/host");
    if anfitrion.join("usr/share/applications").is_dir() {
        lista.push((anfitrion.join("usr/share/applications"), true));
        lista.push((anfitrion.join("usr/local/share/applications"), true));
        lista.push((anfitrion.join("var/lib/flatpak/exports/share/applications"), true));
    }
    lista
}

/// Una app por su identificador (el nombre de su .desktop, ej. "com.discordapp.Discord").
pub fn por_id(id: &str) -> Option<App> {
    let archivo = format!("{}.desktop", id.trim_end_matches(".desktop"));
    carpetas().into_iter().find_map(|(carpeta, del_sistema)| {
        let ruta = carpeta.join(&archivo);
        ruta.is_file().then(|| leer_desktop(&ruta, del_sistema)).flatten()
    })
}

/// Carpetas de iconos que hay que añadir para ver los iconos de las apps del sistema.
pub fn carpetas_de_iconos() -> Vec<PathBuf> {
    let casa = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    [
        casa.join(".local/share/flatpak/exports/share/icons"),
        PathBuf::from("/var/lib/flatpak/exports/share/icons"),
        PathBuf::from("/run/host/usr/share/icons"),
        PathBuf::from("/run/host/var/lib/flatpak/exports/share/icons"),
    ]
    .into_iter()
    .filter(|c| c.is_dir())
    .collect()
}

/// Todas las apps instaladas, ordenadas por nombre.
pub fn todas() -> Vec<App> {
    let mut vistas = HashSet::new();
    let mut apps = incorporadas();
    for (carpeta, del_sistema) in carpetas() {
        let Ok(archivos) = std::fs::read_dir(&carpeta) else { continue };
        let mut archivos: Vec<PathBuf> = archivos.flatten().map(|a| a.path()).collect();
        archivos.sort();
        for ruta in archivos {
            if ruta.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            // Cada app cuenta una vez, aunque esté en varias carpetas
            let Some(id) = ruta.file_name().map(|n| n.to_owned()) else { continue };
            if !vistas.insert(id) {
                continue;
            }
            if let Some(app) = leer_desktop(&ruta, del_sistema) {
                apps.push(app);
            }
        }
    }
    apps.sort_by_key(|app| normalizar(&app.nombre));
    apps
}

/// Las apps que vienen con Kaze (no necesitan archivo `.desktop`).
fn incorporadas() -> Vec<App> {
    let palabras = |lista: &[&str]| lista.iter().map(|p| normalizar(p)).collect();
    let mut apps = vec![App {
        nombre: "Configuración".into(),
        descripcion: "Fondo de pantalla, modo claro u oscuro y pantalla".into(),
        palabras: palabras(&[
            "ajustes", "personalizar", "tema", "modo oscuro", "modo claro", "colores", "fondo", "pantalla",
            "resolución",
        ]),
        icono: "kaze:configuracion".into(),
        comando: vec!["kaze:configuracion".into()],
        en_terminal: false,
        del_sistema: false,
        archivo: None,
        id: "kaze:configuracion".into(),
        clase: "os.kaze.Shell".into(),
        secundaria: false,
    }];
    if let Some(archivos) = kaze_ui::sistema::programa_kaze("kaze-archivos") {
        apps.push(App {
            nombre: "Archivos".into(),
            descripcion: "Explorador de archivos".into(),
            palabras: palabras(&["explorador", "carpetas", "documentos", "descargas", "ficheros"]),
            icono: "kaze:archivos".into(),
            comando: vec![archivos.to_string_lossy().to_string()],
            en_terminal: false,
            del_sistema: false,
            archivo: None,
            id: "kaze:archivos".into(),
            clase: "os.kaze.Archivos".into(),
            secundaria: false,
        });
    }
    apps
}

impl App {
    /// Si es una parte de la propia shell (ej. "configuracion"), cuál.
    pub fn interna(&self) -> Option<&str> {
        self.comando.first().and_then(|c| c.strip_prefix("kaze:"))
    }
}

/// Una app de mentira, para las pruebas.
#[cfg(test)]
pub fn de_prueba(id: &str) -> App {
    App {
        nombre: id.into(),
        descripcion: String::new(),
        palabras: vec![],
        icono: String::new(),
        comando: vec!["x".into()],
        en_terminal: false,
        del_sistema: false,
        archivo: None,
        id: id.into(),
        clase: String::new(),
        secundaria: false,
    }
}

#[cfg(test)]
impl App {
    pub fn poner_comando(&mut self, exec: &str) {
        self.comando = separar_comando(exec);
    }
}

/// Un acceso directo (archivo `.desktop`) suelto, por ejemplo en el escritorio.
pub fn desde_archivo(ruta: &Path) -> Option<App> {
    leer_desktop(ruta, kaze_ui::sistema::en_caja())
}

/// Lee un archivo `.desktop`. Devuelve None si no es una app que deba salir en el menú.
fn leer_desktop(ruta: &Path, del_sistema: bool) -> Option<App> {
    let texto = std::fs::read_to_string(ruta).ok()?;
    let mut en_seccion = false;
    let mut campos = std::collections::HashMap::new();
    for linea in texto.lines() {
        let linea = linea.trim();
        if linea.starts_with('[') {
            // Solo nos interesa la sección principal (no las "acciones" extra)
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

    let es_si = |clave: &str| campos.get(clave).map(|v| v == "true").unwrap_or(false);
    if campos.get("Type").map(String::as_str) != Some("Application") || es_si("NoDisplay") || es_si("Hidden") {
        return None;
    }
    // La versión en español, si la hay
    let traducido = |clave: &str| {
        ["es_ES", "es"]
            .iter()
            .find_map(|idioma| campos.get(&format!("{clave}[{idioma}]")))
            .or_else(|| campos.get(clave))
            .cloned()
            .unwrap_or_default()
    };

    let nombre = traducido("Name");
    let comando = separar_comando(campos.get("Exec")?);
    if nombre.is_empty() || comando.is_empty() {
        return None;
    }
    let mut descripcion = traducido("GenericName");
    if descripcion.is_empty() {
        descripcion = traducido("Comment");
    }
    let id = ruta.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let lista = |clave: &str| -> Vec<String> {
        campos
            .get(clave)
            .map(|v| v.split(';').filter(|p| !p.is_empty()).map(str::to_string).collect())
            .unwrap_or_default()
    };
    let secundaria = es_secundaria(&id, es_si("Terminal"), &lista("Categories"), &lista("OnlyShowIn"), &lista("NotShowIn"));
    Some(App {
        id,
        clase: campos.get("StartupWMClass").cloned().unwrap_or_default(),
        secundaria,
        nombre,
        descripcion,
        palabras: traducido("Keywords")
            .split(';')
            .filter(|p| !p.is_empty())
            .map(normalizar)
            .collect(),
        icono: campos.get("Icon").cloned().unwrap_or_default(),
        comando,
        en_terminal: es_si("Terminal"),
        del_sistema,
        archivo: Some(ruta.to_path_buf()),
    })
}

/// Apps que no hace falta ver nada más abrir el menú: herramientas de KDE que Kaze
/// ya cubre con lo suyo o que casi nadie abre a mano. Siguen instaladas y salen
/// al buscarlas.
const SECUNDARIAS: &[&str] = &[
    "systemsettings",
    "kdesystemsettings",
    "org.kde.kdebugsettings",
    "org.kde.kmenuedit",
    "org.kde.krfb",
    "org.kde.krfb.virtualmonitor",
    "org.kde.kwalletmanager",
    "org.kde.kwalletmanager5",
    "org.kde.kwalletmanager6",
    "org.kde.kdeconnect.app",
    "org.kde.kdeconnect.nonplasma",
    "org.kde.kdeconnect.sms",
    "org.kde.kdeconnect-settings",
    "org.kde.plasma.emojier",
    "org.kde.kinfocenter",
    "org.kde.khelpcenter",
    "org.kde.kfind",
    "org.kde.kcharselect",
    "org.kde.partitionmanager",
    "org.kde.filelight",
    "org.kde.plasma-welcome",
    "org.kde.drkonqi.coredump.gui",
    "org.kde.kuserfeedback-console",
    "org.kde.plasma.settings.open",
    "org.kde.kjournaldbrowser",
    "org.freedesktop.Xwayland",
    "htop",
    "nvtop",
    "btop",
];

/// ¿Es una herramienta que no debe salir de entrada en el menú?
fn es_secundaria(id: &str, en_terminal: bool, categorias: &[String], solo_en: &[String], no_en: &[String]) -> bool {
    let minuscula = id.to_lowercase();
    if SECUNDARIAS.iter().any(|s| s.to_lowercase() == minuscula) {
        return true;
    }
    // Hecha solo para otro escritorio (o expresamente no para este)
    let aqui = |lista: &[String]| lista.iter().any(|e| e == "Kaze");
    if (!solo_en.is_empty() && !aqui(solo_en)) || aqui(no_en) {
        return true;
    }
    // Paneles de ajustes de otros escritorios y programas de consola
    en_terminal || categorias.iter().any(|c| c == "Settings" || c == "X-KDE-settings-system" || c == "Screensaver")
}

/// Separa el comando en partes, respetando las comillas, y quita los
/// "huecos" como %U o %f (sirven para abrir archivos; desde el menú no hacen falta).
pub fn separar_comando(exec: &str) -> Vec<String> {
    let mut partes = Vec::new();
    let mut actual = String::new();
    let mut entre_comillas = false;
    let mut escapado = false;
    for c in exec.chars() {
        match c {
            _ if escapado => {
                actual.push(c);
                escapado = false;
            }
            '\\' => escapado = true,
            '"' => entre_comillas = !entre_comillas,
            ' ' if !entre_comillas => {
                if !actual.is_empty() {
                    partes.push(std::mem::take(&mut actual));
                }
            }
            _ => actual.push(c),
        }
    }
    if !actual.is_empty() {
        partes.push(actual);
    }
    partes
        .into_iter()
        .filter(|p| !(p.len() == 2 && p.starts_with('%')))
        .map(|p| p.replace("%%", "%"))
        .collect()
}

/// Minúsculas y sin tildes, para que "música" y "MUSICA" se encuentren igual.
pub fn normalizar(texto: &str) -> String {
    texto
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            other => other,
        })
        .collect()
}

/// Qué tal encaja una app con lo que se ha escrito (0 = nada; más = mejor).
pub fn puntuacion(app: &App, busqueda: &str) -> u32 {
    let busqueda = normalizar(busqueda.trim());
    if busqueda.is_empty() {
        return 1;
    }
    let nombre = normalizar(&app.nombre);
    if nombre.starts_with(&busqueda) {
        return 100;
    }
    if nombre.split([' ', '-', '.']).any(|palabra| palabra.starts_with(&busqueda)) {
        return 80;
    }
    if nombre.contains(&busqueda) {
        return 60;
    }
    if app.palabras.iter().any(|p| p.starts_with(&busqueda)) || normalizar(&app.descripcion).contains(&busqueda) {
        return 40;
    }
    // Letras en orden aunque haya otras en medio: "chr" encuentra "Google Chrome"
    let mut letras = nombre.chars();
    if busqueda.chars().all(|b| letras.any(|n| n == b)) {
        return 20;
    }
    0
}

/// Las apps que encajan con la búsqueda, de mejor a peor.
pub fn buscar<'a>(apps: &'a [App], busqueda: &str) -> Vec<&'a App> {
    let mut encontradas: Vec<(u32, &App)> = apps
        .iter()
        .map(|app| (puntuacion(app, busqueda), app))
        .filter(|(puntos, _)| *puntos > 0)
        .collect();
    // De más puntos a menos; a igualdad, primero las apps de verdad y luego las
    // herramientas, por orden alfabético (ya vienen ordenadas)
    encontradas.sort_by_key(|(puntos, app)| (std::cmp::Reverse(*puntos), app.secundaria));
    encontradas.into_iter().map(|(_, app)| app).collect()
}

impl App {
    /// El programa que arranca (sin la ruta): "konsole", "google-chrome-stable"…
    /// En las de Flatpak, su identificador ("com.spotify.Client").
    pub fn programa(&self) -> String {
        let primero = self.comando.first().map(String::as_str).unwrap_or_default();
        let nombre = primero.rsplit('/').next().unwrap_or(primero);
        if nombre == "flatpak" {
            // flatpak run [opciones] com.ejemplo.App
            return self
                .comando
                .iter()
                .skip_while(|p| *p != "run")
                .skip(1)
                .find(|p| !p.starts_with('-'))
                .cloned()
                .unwrap_or_default();
        }
        nombre.to_string()
    }

    /// Abre la app.
    pub fn abrir(&self) {
        let mut comando = self.comando.clone();
        if self.en_terminal {
            comando.splice(0..0, ["foot".to_string(), "-e".to_string()]);
        }
        let resultado = if self.del_sistema {
            // Está en Kaze OS, fuera de la caja de desarrollo: la lanzamos desde allí
            let wayland = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
            Command::new("flatpak-spawn")
                .arg("--host")
                .arg(format!("--env=WAYLAND_DISPLAY={wayland}"))
                .args(&comando)
                .spawn()
        } else {
            Command::new(&comando[0]).args(&comando[1..]).spawn()
        };
        match resultado {
            // Esperamos al proceso en otro hilo para que no quede "zombi"
            Ok(mut proceso) => {
                std::thread::spawn(move || proceso.wait());
            }
            Err(error) => eprintln!("Kaze Shell: no se pudo abrir {}: {error}", self.nombre),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn app(nombre: &str) -> App {
        App {
            nombre: nombre.into(),
            descripcion: String::new(),
            palabras: vec![],
            icono: String::new(),
            comando: vec!["x".into()],
            en_terminal: false,
            del_sistema: false,
            archivo: None,
            id: nombre.to_lowercase(),
            clase: String::new(),
            secundaria: false,
        }
    }

    #[test]
    fn las_herramientas_no_salen_de_entrada() {
        let nada: &[String] = &[];
        let lista = |e: &[&str]| e.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(es_secundaria("org.kde.kwalletmanager", false, nada, nada, nada));
        assert!(es_secundaria("htop", true, nada, nada, nada));
        assert!(es_secundaria("kcm_algo", false, &lista(&["Qt", "KDE", "Settings"]), nada, nada));
        assert!(es_secundaria("org.gnome.algo", false, nada, &lista(&["GNOME"]), nada));
        assert!(!es_secundaria("org.gnome.algo", false, nada, &lista(&["GNOME", "Kaze"]), nada));
        assert!(!es_secundaria("com.google.Chrome", false, &lista(&["Network", "WebBrowser"]), nada, nada));
        assert!(!es_secundaria("org.kde.konsole", false, &lista(&["System", "TerminalEmulator"]), nada, nada));
        assert!(!es_secundaria("com.spotify.Client", false, &lista(&["Audio", "Music"]), nada, nada));
    }

    #[test]
    fn el_programa_de_cada_app() {
        let mut chrome = app("Google Chrome");
        chrome.comando = vec!["/usr/bin/google-chrome-stable".into()];
        assert_eq!(chrome.programa(), "google-chrome-stable");
        let mut spotify = app("Spotify");
        spotify.comando = separar_comando("/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=spotify com.spotify.Client @@u %U @@");
        assert_eq!(spotify.programa(), "com.spotify.Client");
    }

    #[test]
    fn al_buscar_las_herramientas_van_detras() {
        let mut herramienta = app("Konfig");
        herramienta.secundaria = true;
        let apps = vec![herramienta, app("Konsole")];
        let nombres: Vec<&str> = buscar(&apps, "kon").iter().map(|a| a.nombre.as_str()).collect();
        assert_eq!(nombres, vec!["Konsole", "Konfig"]);
    }

    #[test]
    fn separa_comandos_con_comillas_y_huecos() {
        assert_eq!(
            separar_comando(r#"/usr/bin/flatpak run --command="my app" org.x %U"#),
            vec!["/usr/bin/flatpak", "run", "--command=my app", "org.x"]
        );
    }

    #[test]
    fn busca_sin_tildes_ni_mayusculas_y_ordena() {
        let apps = vec![app("Música"), app("Google Chrome"), app("Chromium")];
        let nombres: Vec<&str> = buscar(&apps, "chr").iter().map(|a| a.nombre.as_str()).collect();
        assert_eq!(nombres, vec!["Chromium", "Google Chrome"]);
        assert_eq!(buscar(&apps, "MUSICA")[0].nombre, "Música");
    }
}
