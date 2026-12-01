//! Los iconos de las apps, vengan de donde vengan.
//!
//! Cada app dice en su ficha el nombre de su icono ("org.kde.konsole",
//! "utilities-terminal"…) o la ruta a una imagen. Primero se busca en el tema de
//! iconos; si ahí no está, en el resto de temas instalados (las apps de KDE traen
//! los suyos en Breeze, por ejemplo). Todos salen al mismo tamaño.

use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
};

use gtk::{gdk, gdk_pixbuf, prelude::*};

thread_local! {
    /// Dónde está cada icono fuera del tema (se rellena la primera vez que falta uno)
    static INDICE: RefCell<Option<HashMap<String, PathBuf>>> = const { RefCell::new(None) };
    /// Los iconos ya cargados, por nombre y tamaño
    static CARGADOS: RefCell<HashMap<(String, i32), Option<gdk::Texture>>> = RefCell::new(HashMap::new());
}

/// Temas donde buscar lo que no esté en el tema actual, del mejor al peor.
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

fn recorrer(carpeta: &Path, fondo: u32, tema: usize, indice: &mut HashMap<String, (i64, PathBuf)>) {
    let Ok(entradas) = std::fs::read_dir(carpeta) else { return };
    for entrada in entradas.flatten() {
        let ruta = entrada.path();
        if ruta.is_dir() {
            if fondo > 0 {
                recorrer(&ruta, fondo - 1, tema, indice);
            }
            continue;
        }
        let es_imagen = ruta.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e, "svg" | "png"));
        let Some(nombre) = ruta.file_stem().and_then(|n| n.to_str()) else { continue };
        if !es_imagen {
            continue;
        }
        let Some(valor) = valor(&ruta, tema) else { continue };
        if indice.get(nombre).is_none_or(|(mejor, _)| valor > *mejor) {
            indice.insert(nombre.to_string(), (valor, ruta.clone()));
        }
    }
}

fn construir_indice() -> HashMap<String, PathBuf> {
    let mut indice = HashMap::new();
    for base in carpetas_base() {
        for (orden, tema) in TEMAS.iter().enumerate() {
            recorrer(&base.join(tema), 4, orden, &mut indice);
        }
    }
    for pixmaps in ["/usr/share/pixmaps", "/run/host/usr/share/pixmaps"] {
        recorrer(Path::new(pixmaps), 0, TEMAS.len(), &mut indice);
    }
    indice.into_iter().map(|(nombre, (_, ruta))| (nombre, ruta)).collect()
}

/// La imagen de un icono fuera del tema actual.
fn en_otros_temas(nombre: &str) -> Option<PathBuf> {
    INDICE.with(|indice| {
        let mut indice = indice.borrow_mut();
        indice.get_or_insert_with(construir_indice).get(nombre).cloned()
    })
}

/// Se han instalado o quitado apps: los iconos pueden haber cambiado.
pub fn olvidar() {
    INDICE.with(|indice| indice.replace(None));
    CARGADOS.with(|cargados| cargados.borrow_mut().clear());
}

fn de_archivo(ruta: &Path, tamano: i32) -> Option<gdk::Texture> {
    // Al doble, para que se vea nítido en pantallas con escala
    let lado = tamano * 2;
    let imagen = gdk_pixbuf::Pixbuf::from_file_at_scale(ruta, lado, lado, true).ok()?;
    Some(gdk::Texture::for_pixbuf(&imagen))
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
    if let Some(guardada) = CARGADOS.with(|c| c.borrow().get(&clave).cloned()) {
        return guardada;
    }
    let textura = if nombre.starts_with('/') {
        de_archivo(Path::new(nombre), tamano)
    } else {
        let del_tema = gdk::Display::default().and_then(|pantalla| {
            let tema = gtk::IconTheme::for_display(&pantalla);
            if !tema.has_icon(nombre) {
                return None;
            }
            let icono = tema.lookup_icon(
                nombre,
                &[],
                tamano,
                2,
                gtk::TextDirection::None,
                gtk::IconLookupFlags::empty(),
            );
            icono.file().and_then(|archivo| archivo.path()).and_then(|ruta| de_archivo(&ruta, tamano))
        });
        del_tema.or_else(|| {
            // Algunas fichas ponen "icono.png" en vez de "icono"
            let sin_extension = nombre.trim_end_matches(".png").trim_end_matches(".svg").trim_end_matches(".xpm");
            en_otros_temas(sin_extension).and_then(|ruta| de_archivo(&ruta, tamano))
        })
    };
    CARGADOS.with(|c| c.borrow_mut().insert(clave, textura.clone()));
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
}
