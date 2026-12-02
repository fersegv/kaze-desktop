//! Los iconos de las apps, vengan de donde vengan.
//!
//! Cada app dice en su ficha el nombre de su icono ("org.kde.konsole",
//! "utilities-terminal"…) o la ruta a una imagen. Primero se busca en el tema de
//! iconos; si ahí no está, en el resto de temas instalados (las apps de KDE traen
//! los suyos en Breeze, por ejemplo). Todos salen al mismo tamaño.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use gtk::{gdk, gdk_pixbuf, prelude::*};

type Indice = Arc<HashMap<String, PathBuf>>;
type Cargados = HashMap<(String, i32), Option<gdk::Texture>>;

/// Dónde está cada icono. Recorrer los temas cuesta (Papirus trae decenas de
/// miles de archivos), así que se hace aparte, junto con la lista de apps.
static INDICE: Mutex<Option<Indice>> = Mutex::new(None);
/// Los iconos ya cargados, por nombre y tamaño
static CARGADOS: Mutex<Option<Cargados>> = Mutex::new(None);

/// Temas donde buscar, del mejor al peor (antes de todos va el tema elegido).
const TEMAS: &[&str] = &["hicolor", "Papirus", "breeze", "breeze-dark", "Adwaita", "AdwaitaLegacy", "gnome", "oxygen"];

fn carpetas_base() -> Vec<PathBuf> {
    let casa = kaze_ui::sistema::casa();
    let mut bases = vec![casa.join(".local/share/icons"), casa.join(".local/share/flatpak/exports/share/icons")];
    let datos = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    bases.extend(datos.split(':').filter(|c| !c.is_empty()).map(|c| Path::new(c).join("icons")));
    bases.push("/var/lib/flatpak/exports/share/icons".into());
    bases.push("/run/host/usr/share/icons".into());
    bases.dedup();
    bases
}

/// Lo bueno que es un archivo como icono de app: mejor en "apps", mejor cuanto más
/// grande (los vectoriales, los que más), y nada de iconos de un solo color.
fn valor(ruta: &Path, tema: usize) -> Option<i64> {
    let texto = ruta.to_string_lossy();
    if texto.contains("symbolic") {
        return None;
    }
    let mut tamano = 0;
    for parte in ruta.components().filter_map(|c| c.as_os_str().to_str()) {
        let numero = parte.split(['x', '@']).next().and_then(|n| n.parse::<i64>().ok());
        if let Some(numero) = numero {
            tamano = tamano.max(numero.min(256));
        } else if parte == "scalable" {
            tamano = 256;
        }
    }
    if ruta.extension().is_some_and(|e| e == "svg") {
        tamano = tamano.max(64);
    }
    let en_apps = if texto.contains("/apps/") { 10_000 } else { 0 };
    Some(en_apps + tamano * 10 - tema as i64)
}

/// Carpetas de un tema que nunca traen iconos de apps.
const SIN_APPS: &[&str] = &["symbolic", "actions", "emblems", "emotes", "animations", "cursors", "status", "panel", "ui"];

fn recorrer(carpeta: &Path, fondo: u32, tema: usize, premio: i64, indice: &mut HashMap<String, (i64, PathBuf)>) {
    let Ok(entradas) = std::fs::read_dir(carpeta) else { return };
    for entrada in entradas.flatten() {
        let nombre = entrada.file_name();
        let Some(nombre) = nombre.to_str() else { continue };
        // El tipo viene con la propia lista de la carpeta: sin preguntar por cada archivo
        if entrada.file_type().is_ok_and(|tipo| tipo.is_dir()) {
            if fondo > 0 && !SIN_APPS.contains(&nombre) {
                recorrer(&entrada.path(), fondo - 1, tema, premio, indice);
            }
            continue;
        }
        let Some((sin_extension, extension)) = nombre.rsplit_once('.') else { continue };
        if !matches!(extension, "svg" | "png") {
            continue;
        }
        let ruta = entrada.path();
        let Some(valor) = valor(&ruta, tema) else { continue };
        let valor = valor + premio;
        if indice.get(sin_extension).is_none_or(|(mejor, _)| valor > *mejor) {
            indice.insert(sin_extension.to_string(), (valor, ruta));
        }
    }
}

/// Como lo busca GTK: primero el tema elegido, luego hicolor (donde cada app
/// deja el suyo) y después el resto de temas instalados.
fn construir_indice(tema_actual: &str) -> HashMap<String, PathBuf> {
    let mut temas: Vec<&str> = Vec::new();
    if !tema_actual.is_empty() {
        temas.push(tema_actual);
    }
    temas.extend(TEMAS.iter().filter(|tema| **tema != tema_actual));
    let mut indice = HashMap::new();
    for base in carpetas_base() {
        for (orden, tema) in temas.iter().enumerate() {
            let premio = match *tema {
                tema if tema == tema_actual => 2_000_000,
                "hicolor" => 1_000_000,
                _ => 0,
            };
            recorrer(&base.join(tema), 4, orden, premio, &mut indice);
        }
    }
    for pixmaps in ["/usr/share/pixmaps", "/run/host/usr/share/pixmaps"] {
        recorrer(Path::new(pixmaps), 0, temas.len(), 0, &mut indice);
    }
    indice.into_iter().map(|(nombre, (_, ruta))| (nombre, ruta)).collect()
}

fn indice() -> Option<Indice> {
    INDICE.lock().ok().and_then(|indice| indice.clone())
}

fn guardado(clave: &(String, i32)) -> Option<Option<gdk::Texture>> {
    CARGADOS.lock().ok().and_then(|cargados| cargados.as_ref().and_then(|c| c.get(clave).cloned()))
}

fn guardar(clave: (String, i32), textura: Option<gdk::Texture>) {
    if let Ok(mut cargados) = CARGADOS.lock() {
        cargados.get_or_insert_with(HashMap::new).insert(clave, textura);
    }
}

/// El tema de iconos elegido (hay que preguntarlo desde la shell, no desde otro hilo).
pub fn tema_actual() -> String {
    gtk::Settings::default().and_then(|ajustes| ajustes.gtk_icon_theme_name()).map(|tema| tema.to_string()).unwrap_or_default()
}

/// Deja listos los iconos de estas apps a estos tamaños. Se llama desde otro
/// hilo (lee y descomprime cientos de imágenes): la shell luego solo los coge.
/// Con `de_nuevo`, se han instalado o quitado apps y se empieza de cero.
pub fn preparar(iconos: &[String], tamanos: &[i32], tema_actual: &str, de_nuevo: bool) {
    if de_nuevo || indice().is_none() {
        let nuevo = Arc::new(construir_indice(tema_actual));
        if let Ok(mut indice) = INDICE.lock() {
            *indice = Some(nuevo);
        }
        if let Ok(mut cargados) = CARGADOS.lock() {
            *cargados = None;
        }
    }
    let Some(indice) = indice() else { return };
    for nombre in iconos {
        if nombre.is_empty() || nombre.starts_with("kaze:") {
            continue;
        }
        for tamano in tamanos {
            let clave = (nombre.clone(), *tamano);
            if guardado(&clave).is_some() {
                continue;
            }
            // Los que no estén en ningún tema se le dejan a GTK (ver `textura`)
            if let Some(ruta) = ruta_de(nombre, &indice) {
                guardar(clave, de_archivo(&ruta, *tamano));
            }
        }
    }
}

fn ruta_de(nombre: &str, indice: &HashMap<String, PathBuf>) -> Option<PathBuf> {
    if nombre.starts_with('/') {
        return Some(PathBuf::from(nombre));
    }
    // Algunas fichas ponen "icono.png" en vez de "icono"
    let sin_extension = nombre.trim_end_matches(".png").trim_end_matches(".svg").trim_end_matches(".xpm");
    indice.get(nombre).or_else(|| indice.get(sin_extension)).cloned()
}

fn de_archivo(ruta: &Path, tamano: i32) -> Option<gdk::Texture> {
    // Al doble, para que se vea nítido en pantallas con escala
    let lado = tamano * 2;
    let imagen = gdk_pixbuf::Pixbuf::from_file_at_scale(ruta, lado, lado, true).ok()?;
    Some(gdk::Texture::for_pixbuf(&imagen))
}

/// Lo que GTK encuentre por su cuenta (temas que no conocemos).
fn del_tema(nombre: &str, tamano: i32) -> Option<gdk::Texture> {
    let pantalla = gdk::Display::default()?;
    let tema = gtk::IconTheme::for_display(&pantalla);
    if !tema.has_icon(nombre) {
        return None;
    }
    let icono = tema.lookup_icon(nombre, &[], tamano, 2, gtk::TextDirection::None, gtk::IconLookupFlags::empty());
    icono.file().and_then(|archivo| archivo.path()).and_then(|ruta| de_archivo(&ruta, tamano))
}

/// El icono de una app listo para pintar, o `None` si no hay manera de encontrarlo.
pub fn textura(nombre: &str, tamano: i32) -> Option<gdk::Texture> {
    if nombre.is_empty() {
        return None;
    }
    if let Some(propia) = nombre.strip_prefix("kaze:") {
        return kaze_ui::iconos::textura_app(propia);
    }
    let clave = (nombre.to_string(), tamano);
    if let Some(guardada) = guardado(&clave) {
        return guardada;
    }
    let indice = indice();
    let ruta = match &indice {
        Some(indice) => ruta_de(nombre, indice),
        None => nombre.starts_with('/').then(|| PathBuf::from(nombre)),
    };
    let textura = ruta.and_then(|ruta| de_archivo(&ruta, tamano)).or_else(|| del_tema(nombre, tamano));
    // Sin el índice todavía, puede que luego sí aparezca: no se da por perdido
    if textura.is_some() || indice.is_some() {
        guardar(clave, textura.clone());
    }
    textura
}

/// El icono de una app como imagen de `tamano` píxeles. Si no se encuentra, el
/// icono de "una app" de Kaze.
pub fn imagen(nombre: &str, tamano: i32) -> gtk::Image {
    let imagen = gtk::Image::builder().pixel_size(tamano).build();
    poner(&imagen, nombre, tamano);
    imagen
}

/// Cambia el icono de una imagen ya creada.
pub fn poner(imagen: &gtk::Image, nombre: &str, tamano: i32) {
    imagen.set_pixel_size(tamano);
    match textura(nombre, tamano).or_else(|| kaze_ui::iconos::textura_app("app")) {
        Some(textura) => imagen.set_paintable(Some(&textura)),
        None => imagen.set_icon_name(Some("application-x-executable")),
    }
}

#[cfg(test)]
mod pruebas {
    use super::valor;
    use std::path::Path;

    #[test]
    fn se_prefieren_los_iconos_de_app_grandes() {
        let v = |ruta: &str| valor(Path::new(ruta), 0);
        assert!(v("/usr/share/icons/breeze/apps/48/konsole.svg") > v("/usr/share/icons/breeze/actions/22/konsole.svg"));
        assert!(v("/usr/share/icons/hicolor/256x256/apps/x.png") > v("/usr/share/icons/hicolor/32x32/apps/x.png"));
        assert!(v("/usr/share/icons/hicolor/scalable/apps/x.svg") >= v("/usr/share/icons/hicolor/128x128/apps/x.png"));
        assert_eq!(v("/usr/share/icons/Adwaita/symbolic/apps/x-symbolic.svg"), None);
        // A igualdad, el tema que va antes en la lista
        assert!(valor(Path::new("/i/hicolor/48x48/apps/x.png"), 0) > valor(Path::new("/i/breeze/apps/48/x.png"), 2));
    }

    #[test]
    fn el_tema_elegido_va_antes_y_no_se_miran_carpetas_sin_apps() {
        let raiz = std::env::temp_dir().join(format!("kaze-iconos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        for archivo in [
            "icons/hicolor/48x48/apps/editor.png",
            "icons/Papirus/64x64/apps/editor.svg",
            "icons/Mio/32x32/apps/editor.png",
            "icons/Papirus/64x64/apps/solo-papirus.svg",
            "icons/Papirus/64x64/actions/accion.svg",
        ] {
            let ruta = raiz.join(archivo);
            std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
            std::fs::write(ruta, b"").unwrap();
        }
        let mut indice = std::collections::HashMap::new();
        for (orden, (tema, premio)) in [("Mio", 2_000_000), ("hicolor", 1_000_000), ("Papirus", 0)].into_iter().enumerate() {
            super::recorrer(&raiz.join("icons").join(tema), 4, orden, premio, &mut indice);
        }
        assert!(indice["editor"].1.starts_with(raiz.join("icons/Mio")));
        assert!(indice.contains_key("solo-papirus"));
        assert!(!indice.contains_key("accion"));
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
