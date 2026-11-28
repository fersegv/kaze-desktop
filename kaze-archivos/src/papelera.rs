//! La papelera, como la entiende cualquier escritorio de Linux (la de KDE, GNOME…):
//! `~/.local/share/Trash/files` guarda lo borrado e `info/` de dónde venía cada cosa.
//! Así lo que borras desde Kaze se puede recuperar desde Dolphin y al revés.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// La carpeta de la papelera del usuario.
pub fn carpeta() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| kaze_ui::sistema::casa().join(".local/share"))
        .join("Trash")
}

/// Donde están los archivos borrados (se crea si no existe).
pub fn archivos() -> PathBuf {
    let carpeta = carpeta().join("files");
    let _ = fs::create_dir_all(&carpeta);
    let _ = fs::create_dir_all(self::carpeta().join("info"));
    carpeta
}

fn ficha(en_papelera: &Path) -> Option<PathBuf> {
    let nombre = en_papelera.file_name()?.to_string_lossy().to_string();
    Some(carpeta().join("info").join(format!("{nombre}.trashinfo")))
}

fn leer_ficha(en_papelera: &Path, clave: &str) -> Option<String> {
    let texto = fs::read_to_string(ficha(en_papelera)?).ok()?;
    texto
        .lines()
        .find_map(|linea| linea.strip_prefix(clave).and_then(|resto| resto.strip_prefix('=')))
        .map(|valor| valor.trim().to_string())
}

/// De dónde venía algo que está en la papelera.
pub fn origen(en_papelera: &Path) -> Option<PathBuf> {
    let ruta = decodificar(&leer_ficha(en_papelera, "Path")?);
    let ruta = PathBuf::from(ruta);
    // Las rutas relativas son relativas a la carpeta de la papelera (discos externos)
    Some(if ruta.is_absolute() { ruta } else { carpeta().join(ruta) })
}

/// Cuándo se borró, como "28/11/2026 12:45".
pub fn fecha_borrado(en_papelera: &Path) -> Option<String> {
    let fecha = leer_ficha(en_papelera, "DeletionDate")?; // 2026-11-28T12:45:10
    let (dia, hora) = fecha.split_once('T')?;
    let mut partes = dia.split('-');
    let (anio, mes, dia) = (partes.next()?, partes.next()?, partes.next()?);
    Some(format!("{dia}/{mes}/{anio} {}", hora.get(..5)?))
}

/// Devuelve cosas de la papelera a su sitio. Si allí ya hay algo con ese nombre,
/// se restaura como "nombre (2)". Devuelve dónde ha quedado cada cosa.
pub fn restaurar(rutas: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut restaurados = Vec::new();
    for ruta in rutas {
        let nombre = ruta.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let destino = origen(ruta).ok_or_else(|| format!("No se sabe de dónde venía «{nombre}»."))?;
        let carpeta = destino.parent().ok_or("Ruta de origen extraña.")?;
        fs::create_dir_all(carpeta).map_err(|e| format!("No se pudo recrear {}: {e}", carpeta.display()))?;
        let destino = if destino.exists() {
            let original = destino.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let (base, extension) = match original.rfind('.') {
                Some(punto) if punto > 0 && !ruta.is_dir() => original.split_at(punto),
                _ => (original.as_str(), ""),
            };
            kaze_ui::archivos::nombre_libre(carpeta, base, extension)
        } else {
            destino
        };
        fs::rename(ruta, &destino).map_err(|e| format!("No se pudo restaurar «{nombre}»: {e}"))?;
        if let Some(ficha) = ficha(ruta) {
            let _ = fs::remove_file(ficha);
        }
        restaurados.push(destino);
    }
    Ok(restaurados)
}

/// Borra para siempre cosas de la papelera.
pub fn eliminar(rutas: &[PathBuf]) -> Result<(), String> {
    for ruta in rutas {
        borrar(ruta)?;
        if let Some(ficha) = ficha(ruta) {
            let _ = fs::remove_file(ficha);
        }
    }
    Ok(())
}

/// Vacía la papelera entera.
pub fn vaciar() -> Result<(), String> {
    let carpeta = archivos();
    let entradas: Vec<PathBuf> = fs::read_dir(&carpeta)
        .map(|e| e.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    eliminar(&entradas)?;
    let _ = fs::remove_dir_all(self::carpeta().join("info"));
    let _ = fs::create_dir_all(self::carpeta().join("info"));
    Ok(())
}

/// ¿Está esto dentro de la papelera?
pub fn esta_dentro(ruta: &Path) -> bool {
    ruta.parent() == Some(archivos().as_path())
}

/// Borra algo para siempre (sin pasar por la papelera).
pub fn borrar(ruta: &Path) -> Result<(), String> {
    let nombre = ruta.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let tipo = fs::symlink_metadata(ruta).map_err(|e| format!("«{nombre}»: {e}"))?;
    if tipo.is_dir() {
        fs::remove_dir_all(ruta)
    } else {
        fs::remove_file(ruta)
    }
    .map_err(|e| format!("No se pudo eliminar «{nombre}»: {e}"))
}

/// "%C3%A1rbol%20viejo" → "árbol viejo".
fn decodificar(texto: &str) -> String {
    let bytes = texto.as_bytes();
    let mut salida = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hexa = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(alto), Some(bajo)) = (hexa(bytes[i + 1]), hexa(bytes[i + 2]))
        {
            salida.push((alto * 16 + bajo) as u8);
            i += 3;
            continue;
        }
        salida.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&salida).to_string()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn rutas_con_tildes_y_espacios() {
        assert_eq!(decodificar("/home/fer/%C3%81rbol%20viejo.txt"), "/home/fer/Árbol viejo.txt");
        assert_eq!(decodificar("sin%2"), "sin%2");
        assert_eq!(decodificar("normal"), "normal");
    }
}
