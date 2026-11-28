//! Comprimir en ZIP y extraer ZIP, TAR y TAR.GZ (hecho con librerías de Rust, sin
//! programas externos). Se llama desde otro hilo: archivos grandes no congelan nada.

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

use kaze_ui::archivos::nombre_libre;

/// ¿Es un archivo comprimido que sabemos abrir?
pub fn es_comprimido(ruta: &Path) -> bool {
    tipo(ruta).is_some()
}

#[derive(PartialEq, Debug)]
enum Tipo {
    Zip,
    Tar,
    TarGz,
}

fn tipo(ruta: &Path) -> Option<Tipo> {
    let nombre = ruta.file_name()?.to_string_lossy().to_lowercase();
    if nombre.ends_with(".zip") {
        Some(Tipo::Zip)
    } else if nombre.ends_with(".tar.gz") || nombre.ends_with(".tgz") {
        Some(Tipo::TarGz)
    } else if nombre.ends_with(".tar") {
        Some(Tipo::Tar)
    } else {
        None
    }
}

/// Nombre sin la extensión de comprimido ("fotos.tar.gz" → "fotos").
fn sin_extension(ruta: &Path) -> String {
    let nombre = ruta.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let minusculas = nombre.to_lowercase();
    for extension in [".tar.gz", ".tgz", ".tar", ".zip"] {
        if minusculas.ends_with(extension) {
            return nombre[..nombre.len() - extension.len()].to_string();
        }
    }
    nombre
}

/// Mete `rutas` (archivos y carpetas) en un ZIP dentro de `carpeta`. Si es una sola
/// cosa, el ZIP se llama como ella; si son varias, "Archivos comprimidos.zip".
pub fn comprimir(rutas: &[PathBuf], carpeta: &Path) -> Result<PathBuf, String> {
    let base = match rutas {
        [una] => {
            let nombre = una.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if una.is_dir() {
                nombre
            } else {
                match nombre.rfind('.') {
                    Some(punto) if punto > 0 => nombre[..punto].to_string(),
                    _ => nombre,
                }
            }
        }
        _ => "Archivos comprimidos".to_string(),
    };
    let destino = nombre_libre(carpeta, &base, ".zip");
    let archivo = File::create(&destino).map_err(|e| format!("No se pudo crear el ZIP: {e}"))?;
    let mut zip = zip::ZipWriter::new(archivo);
    let resultado = (|| -> Result<(), String> {
        for ruta in rutas {
            let nombre = ruta.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            anadir(&mut zip, ruta, &nombre)?;
        }
        zip.finish().map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(error) = resultado {
        let _ = fs::remove_file(&destino);
        return Err(format!("No se pudo comprimir: {error}"));
    }
    Ok(destino)
}

fn anadir(zip: &mut zip::ZipWriter<File>, ruta: &Path, dentro: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let datos = fs::symlink_metadata(ruta).map_err(|e| e.to_string())?;
    let opciones = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(datos.permissions().mode() & 0o777);
    if datos.is_dir() {
        zip.add_directory(format!("{dentro}/"), opciones).map_err(|e| e.to_string())?;
        let mut hijos: Vec<PathBuf> = fs::read_dir(ruta)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .collect();
        hijos.sort();
        for hijo in hijos {
            let nombre = hijo.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            anadir(zip, &hijo, &format!("{dentro}/{nombre}"))?;
        }
    } else if datos.is_file() {
        zip.start_file(dentro, opciones).map_err(|e| e.to_string())?;
        let mut origen = File::open(ruta).map_err(|e| e.to_string())?;
        io::copy(&mut origen, zip).map_err(|e| e.to_string())?;
    }
    // Los enlaces simbólicos y archivos especiales no se meten
    Ok(())
}

/// Extrae un comprimido en una carpeta nueva junto a él, con su mismo nombre
/// (como "Extraer todo" de Windows). Devuelve la carpeta.
pub fn extraer(archivo: &Path) -> Result<PathBuf, String> {
    let tipo = tipo(archivo).ok_or("Este tipo de archivo no se puede extraer.")?;
    let carpeta = archivo.parent().ok_or("Ruta extraña.")?;
    let destino = nombre_libre(carpeta, &sin_extension(archivo), "");
    fs::create_dir(&destino).map_err(|e| format!("No se pudo crear la carpeta: {e}"))?;
    let resultado = match tipo {
        Tipo::Zip => extraer_zip(archivo, &destino),
        Tipo::Tar => File::open(archivo)
            .map_err(|e| e.to_string())
            .and_then(|f| tar::Archive::new(f).unpack(&destino).map_err(|e| e.to_string())),
        Tipo::TarGz => File::open(archivo).map_err(|e| e.to_string()).and_then(|f| {
            tar::Archive::new(flate2::read::GzDecoder::new(f))
                .unpack(&destino)
                .map_err(|e| e.to_string())
        }),
    };
    if let Err(error) = resultado {
        let _ = fs::remove_dir_all(&destino);
        return Err(format!("No se pudo extraer: {error}"));
    }
    Ok(destino)
}

fn extraer_zip(archivo: &Path, destino: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut zip = zip::ZipArchive::new(File::open(archivo).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    for indice in 0..zip.len() {
        let mut entrada = zip.by_index(indice).map_err(|e| e.to_string())?;
        // enclosed_name evita rutas peligrosas ("../../algo") que saldrían de la carpeta
        let Some(relativa) = entrada.enclosed_name() else { continue };
        let ruta = destino.join(relativa);
        if entrada.is_dir() {
            fs::create_dir_all(&ruta).map_err(|e| e.to_string())?;
        } else {
            if let Some(padre) = ruta.parent() {
                fs::create_dir_all(padre).map_err(|e| e.to_string())?;
            }
            let mut salida = File::create(&ruta).map_err(|e| e.to_string())?;
            io::copy(&mut entrada, &mut salida).map_err(|e| e.to_string())?;
            if let Some(modo) = entrada.unix_mode() {
                let _ = fs::set_permissions(&ruta, fs::Permissions::from_mode(modo & 0o777));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn comprimir_y_extraer() {
        let c = std::env::temp_dir().join(format!("kaze-zip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&c);
        fs::create_dir_all(c.join("Fotos/viaje")).unwrap();
        fs::write(c.join("Fotos/viaje/playa.txt"), "arena").unwrap();
        fs::write(c.join("notas.txt"), "hola").unwrap();

        let zip = comprimir(&[c.join("Fotos")], &c).unwrap();
        assert_eq!(zip, c.join("Fotos.zip"));
        let zip2 = comprimir(&[c.join("Fotos"), c.join("notas.txt")], &c).unwrap();
        assert_eq!(zip2, c.join("Archivos comprimidos.zip"));

        let carpeta = extraer(&zip2).unwrap();
        assert_eq!(carpeta, c.join("Archivos comprimidos"));
        assert_eq!(fs::read_to_string(carpeta.join("Fotos/viaje/playa.txt")).unwrap(), "arena");
        assert_eq!(fs::read_to_string(carpeta.join("notas.txt")).unwrap(), "hola");
        assert!(es_comprimido(Path::new("a.TAR.GZ")));
        assert_eq!(sin_extension(Path::new("copia.tar.gz")), "copia");
        fs::remove_dir_all(c).unwrap();
    }
}
