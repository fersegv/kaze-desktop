//! Operaciones con archivos: crear, renombrar, copiar, mover y mandar a la papelera.
//!
//! Lo usa el escritorio (y lo usará Kaze Archivos, el explorador). Los nombres
//! siguen las costumbres de Windows: "Nueva carpeta (2)", "foto - copia.png"…

use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Separa "foto.png" en ("foto", ".png"). Las carpetas y los nombres que empiezan
/// por punto no tienen extensión.
fn dividir(nombre: &str, es_carpeta: bool) -> (&str, &str) {
    if es_carpeta {
        return (nombre, "");
    }
    match nombre.rfind('.') {
        Some(punto) if punto > 0 => nombre.split_at(punto),
        _ => (nombre, ""),
    }
}

/// Un nombre que no exista todavía: "base.ext", "base (2).ext", "base (3).ext"…
pub fn nombre_libre(carpeta: &Path, base: &str, extension: &str) -> PathBuf {
    let primero = carpeta.join(format!("{base}{extension}"));
    if !primero.exists() {
        return primero;
    }
    (2..)
        .map(|n| carpeta.join(format!("{base} ({n}){extension}")))
        .find(|ruta| !ruta.exists())
        .expect("siempre hay un número libre")
}

pub fn nueva_carpeta(carpeta: &Path) -> io::Result<PathBuf> {
    let ruta = nombre_libre(carpeta, "Nueva carpeta", "");
    fs::create_dir(&ruta)?;
    Ok(ruta)
}

pub fn nuevo_documento(carpeta: &Path) -> io::Result<PathBuf> {
    let ruta = nombre_libre(carpeta, "Nuevo documento de texto", ".txt");
    fs::File::create_new(&ruta)?;
    Ok(ruta)
}

/// Cambia el nombre. Devuelve la ruta nueva o un mensaje para el usuario.
pub fn renombrar(ruta: &Path, nuevo: &str) -> Result<PathBuf, String> {
    let nuevo = nuevo.trim();
    if nuevo.is_empty() {
        return Err("El nombre no puede estar vacío.".into());
    }
    if nuevo.contains('/') || nuevo == "." || nuevo == ".." {
        return Err("El nombre no puede contener «/».".into());
    }
    let carpeta = ruta.parent().ok_or("No se puede renombrar esto.")?;
    let destino = carpeta.join(nuevo);
    if destino == ruta {
        return Ok(destino);
    }
    // Cambiar solo mayúsculas/minúsculas sí se puede, aunque "exista"
    let mismo = ruta.file_name().map(|n| n.to_string_lossy().to_lowercase()) == Some(nuevo.to_lowercase());
    if destino.exists() && !mismo {
        return Err(format!("Ya hay algo que se llama «{nuevo}»."));
    }
    fs::rename(ruta, &destino).map_err(|error| error.to_string())?;
    Ok(destino)
}

/// Nombre para una copia cuando ya existe: "foto - copia.png", "foto - copia (2).png"…
fn nombre_de_copia(carpeta: &Path, nombre: &str, es_carpeta: bool) -> PathBuf {
    let (base, extension) = dividir(nombre, es_carpeta);
    nombre_libre(carpeta, &format!("{base} - copia"), extension)
}

/// Copia un archivo o una carpeta entera (con todo lo de dentro).
fn copiar_todo(origen: &Path, destino: &Path) -> io::Result<()> {
    let tipo = fs::symlink_metadata(origen)?.file_type();
    if tipo.is_symlink() {
        std::os::unix::fs::symlink(fs::read_link(origen)?, destino)
    } else if tipo.is_dir() {
        fs::create_dir(destino)?;
        for entrada in fs::read_dir(origen)? {
            let entrada = entrada?;
            copiar_todo(&entrada.path(), &destino.join(entrada.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(origen, destino).map(|_| ())
    }
}

/// Pega en `destino` lo copiado (o cortado). Devuelve lo que ha quedado en `destino`.
pub fn pegar(origenes: &[PathBuf], destino: &Path, cortar: bool) -> Result<Vec<PathBuf>, String> {
    let mut pegados = Vec::new();
    for origen in origenes {
        let Some(nombre) = origen.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        if !origen.exists() {
            return Err(format!("«{nombre}» ya no existe."));
        }
        if destino.starts_with(origen) {
            return Err(format!("No se puede meter «{nombre}» dentro de sí misma."));
        }
        // Cortar y pegar en la misma carpeta: no hay nada que hacer
        if cortar && origen.parent() == Some(destino) {
            pegados.push(origen.clone());
            continue;
        }
        let mut final_ = destino.join(&nombre);
        if final_.exists() {
            final_ = nombre_de_copia(destino, &nombre, origen.is_dir());
        }
        let resultado = if cortar {
            // Mover es instantáneo si es el mismo disco; si no, se copia y se borra
            fs::rename(origen, &final_).or_else(|_| {
                copiar_todo(origen, &final_)?;
                if origen.is_dir() {
                    fs::remove_dir_all(origen)
                } else {
                    fs::remove_file(origen)
                }
            })
        } else {
            copiar_todo(origen, &final_)
        };
        resultado.map_err(|error| format!("No se pudo pegar «{nombre}»: {error}"))?;
        pegados.push(final_);
    }
    Ok(pegados)
}

/// Manda a la papelera (se puede recuperar, como en Windows).
pub fn a_la_papelera(rutas: &[PathBuf]) -> Result<(), String> {
    use gtk::gio::{self, prelude::*};
    for ruta in rutas {
        gio::File::for_path(ruta)
            .trash(None::<&gio::Cancellable>)
            .map_err(|error| format!("No se pudo enviar a la papelera: {error}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn carpeta_de_prueba(nombre: &str) -> PathBuf {
        let carpeta = std::env::temp_dir().join(format!("kaze-prueba-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&carpeta);
        fs::create_dir_all(&carpeta).unwrap();
        carpeta
    }

    #[test]
    fn nombres_como_windows() {
        let c = carpeta_de_prueba("nombres");
        assert_eq!(nueva_carpeta(&c).unwrap(), c.join("Nueva carpeta"));
        assert_eq!(nueva_carpeta(&c).unwrap(), c.join("Nueva carpeta (2)"));
        assert_eq!(nuevo_documento(&c).unwrap(), c.join("Nuevo documento de texto.txt"));
        assert_eq!(nuevo_documento(&c).unwrap(), c.join("Nuevo documento de texto (2).txt"));
        assert_eq!(dividir("foto.png", false), ("foto", ".png"));
        assert_eq!(dividir(".bashrc", false), (".bashrc", ""));
        assert_eq!(dividir("v1.2", true), ("v1.2", ""));
        fs::remove_dir_all(c).unwrap();
    }

    #[test]
    fn copiar_y_mover() {
        let c = carpeta_de_prueba("copiar");
        let origen = c.join("foto.png");
        fs::write(&origen, "x").unwrap();
        let sub = c.join("Fotos");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("a.txt"), "a").unwrap();

        // Copiar en la misma carpeta: "- copia"
        let pegados = pegar(std::slice::from_ref(&origen), &c, false).unwrap();
        assert_eq!(pegados, vec![c.join("foto - copia.png")]);
        let pegados = pegar(std::slice::from_ref(&origen), &c, false).unwrap();
        assert_eq!(pegados, vec![c.join("foto - copia (2).png")]);

        // Copiar una carpeta con lo de dentro
        let pegados = pegar(std::slice::from_ref(&sub), &c, false).unwrap();
        assert_eq!(fs::read_to_string(pegados[0].join("a.txt")).unwrap(), "a");

        // No se puede meter una carpeta dentro de sí misma
        assert!(pegar(std::slice::from_ref(&sub), &sub, false).is_err());

        // Cortar = mover
        let pegados = pegar(std::slice::from_ref(&origen), &sub, true).unwrap();
        assert_eq!(pegados, vec![sub.join("foto.png")]);
        assert!(!origen.exists());

        // Renombrar
        assert!(renombrar(&sub.join("a.txt"), "foto.png").is_err());
        assert!(renombrar(&sub.join("a.txt"), "").is_err());
        assert_eq!(renombrar(&sub.join("a.txt"), "b.txt").unwrap(), sub.join("b.txt"));
        fs::remove_dir_all(c).unwrap();
    }
}
