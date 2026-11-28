//! Los sitios de la barra lateral: tus carpetas, la papelera y los discos.

use std::path::{Path, PathBuf};

use kaze_ui::sistema;

/// A dónde se puede ir.
#[derive(Clone, Debug, PartialEq)]
pub enum Ubicacion {
    Carpeta(PathBuf),
    Papelera,
}

pub struct Lugar {
    pub nombre: String,
    pub icono: &'static str,
    pub destino: Ubicacion,
}

/// Inicio y las carpetas de siempre (solo las que existen).
pub fn favoritos() -> Vec<Lugar> {
    let casa = sistema::casa();
    let mut lugares = vec![Lugar {
        nombre: "Inicio".into(),
        icono: "inicio",
        destino: Ubicacion::Carpeta(casa.clone()),
    }];
    let especiales: [(&str, &str, &str, [&str; 2]); 6] = [
        ("DESKTOP", "Escritorio", "pantalla", ["Escritorio", "Desktop"]),
        ("DOWNLOAD", "Descargas", "descargas", ["Descargas", "Downloads"]),
        ("DOCUMENTS", "Documentos", "documento", ["Documentos", "Documents"]),
        ("PICTURES", "Imágenes", "fondo", ["Imágenes", "Pictures"]),
        ("MUSIC", "Música", "musica", ["Música", "Music"]),
        ("VIDEOS", "Vídeos", "videos", ["Vídeos", "Videos"]),
    ];
    for (tipo, nombre, icono, alternativas) in especiales {
        let carpeta = sistema::carpeta_usuario(tipo)
            .filter(|c| c.is_dir())
            .or_else(|| alternativas.iter().map(|a| casa.join(a)).find(|c| c.is_dir()));
        if let Some(carpeta) = carpeta {
            lugares.push(Lugar {
                nombre: nombre.into(),
                icono,
                destino: Ubicacion::Carpeta(carpeta),
            });
        }
    }
    lugares
}

/// El disco del sistema y los discos y pendrives conectados.
pub fn dispositivos() -> Vec<Lugar> {
    let mut lugares = vec![Lugar {
        nombre: "Sistema".into(),
        icono: "disco",
        destino: Ubicacion::Carpeta(PathBuf::from("/")),
    }];
    let usuario = std::env::var("USER").unwrap_or_default();
    for base in [format!("/run/media/{usuario}"), format!("/media/{usuario}")] {
        let Ok(montados) = std::fs::read_dir(&base) else { continue };
        let mut montados: Vec<PathBuf> = montados.flatten().map(|e| e.path()).filter(|r| r.is_dir()).collect();
        montados.sort();
        for ruta in montados {
            lugares.push(Lugar {
                nombre: ruta.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                icono: "disco",
                destino: Ubicacion::Carpeta(ruta),
            });
        }
    }
    lugares
}

/// Cómo se llama una carpeta para la gente: "Inicio", "Descargas", "Sistema"…
pub fn nombre_de(ruta: &Path) -> String {
    if ruta == sistema::casa() {
        return "Inicio".into();
    }
    if ruta == Path::new("/") {
        return "Sistema".into();
    }
    ruta.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| ruta.to_string_lossy().to_string())
}
