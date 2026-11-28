//! La ficha de Propiedades: qué es, dónde está, cuánto ocupa y fechas. El tamaño
//! de las carpetas se calcula en otro hilo (puede tardar con carpetas grandes).

use std::path::{Path, PathBuf};

use gtk::{gio, glib, prelude::*};
use kaze_ui::formato;

/// Lo que ocupa una carpeta (o archivo): (bytes, archivos, carpetas). Sin seguir enlaces.
fn medir(ruta: &Path) -> (u64, u64, u64) {
    let Ok(datos) = std::fs::symlink_metadata(ruta) else { return (0, 0, 0) };
    if !datos.is_dir() {
        return (datos.len(), 1, 0);
    }
    let (mut bytes, mut archivos, mut carpetas) = (0, 0, 0);
    let mut pendientes = vec![ruta.to_path_buf()];
    while let Some(carpeta) = pendientes.pop() {
        let Ok(entradas) = std::fs::read_dir(&carpeta) else { continue };
        for entrada in entradas.flatten() {
            let Ok(datos) = entrada.metadata() else { continue };
            if entrada.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
                archivos += 1;
            } else if datos.is_dir() {
                carpetas += 1;
                pendientes.push(entrada.path());
            } else {
                bytes += datos.len();
                archivos += 1;
            }
        }
    }
    (bytes, archivos, carpetas)
}

/// El contenido de la ficha para lo seleccionado.
pub fn contenido(rutas: &[PathBuf]) -> gtk::Box {
    let caja = gtk::Box::new(gtk::Orientation::Vertical, 14);
    caja.add_css_class("propiedades");
    let tabla = gtk::Grid::builder().column_spacing(18).row_spacing(8).build();
    let mut fila = 0;
    let mut anadir = |clave: &str, valor: &gtk::Label| {
        let etiqueta = gtk::Label::new(Some(clave));
        etiqueta.add_css_class("propiedades-clave");
        etiqueta.set_xalign(0.0);
        etiqueta.set_valign(gtk::Align::Start);
        valor.set_xalign(0.0);
        valor.set_selectable(true);
        valor.set_wrap(true);
        valor.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        valor.set_max_width_chars(42);
        tabla.attach(&etiqueta, 0, fila, 1, 1);
        tabla.attach(valor, 1, fila, 1, 1);
        fila += 1;
    };

    let tamano = gtk::Label::new(Some("Calculando…"));
    let contiene = gtk::Label::new(Some("Calculando…"));

    match rutas {
        [ruta] => {
            let info = gio::File::for_path(ruta)
                .query_info("standard::*,time::*", gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS, gio::Cancellable::NONE)
                .ok();
            // Cabecera: icono grande y nombre
            let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 14);
            let icono = match info.as_ref().and_then(|i| i.icon()) {
                Some(icono) => gtk::Image::from_gicon(&icono),
                None => gtk::Image::from_icon_name("text-x-generic"),
            };
            icono.set_pixel_size(48);
            cabecera.append(&icono);
            let nombre = gtk::Label::new(Some(&ruta.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()));
            nombre.add_css_class("propiedades-nombre");
            nombre.set_hexpand(true);
            nombre.set_wrap(true);
            nombre.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            nombre.set_xalign(0.0);
            nombre.set_selectable(true);
            cabecera.append(&nombre);
            caja.append(&cabecera);

            let es_carpeta = ruta.is_dir();
            let tipo = if es_carpeta {
                "Carpeta".to_string()
            } else {
                info.as_ref()
                    .and_then(|i| i.content_type())
                    .map(|t| gio::content_type_get_description(&t).to_string())
                    .unwrap_or_else(|| "Archivo".into())
            };
            anadir("Tipo", &gtk::Label::new(Some(&tipo)));
            if crate::papelera::esta_dentro(ruta) {
                // En la papelera: de dónde venía y cuándo se borró
                if let Some(origen) = crate::papelera::origen(ruta) {
                    let carpeta = origen.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                    anadir("Ubicación original", &gtk::Label::new(Some(&carpeta)));
                }
                if let Some(fecha) = crate::papelera::fecha_borrado(ruta) {
                    anadir("Eliminado", &gtk::Label::new(Some(&fecha)));
                }
            } else {
                let ubicacion = ruta.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                anadir("Ubicación", &gtk::Label::new(Some(&ubicacion)));
            }
            anadir("Tamaño", &tamano);
            if es_carpeta {
                anadir("Contiene", &contiene);
            }
            if let Some(fecha) = info.as_ref().and_then(|i| i.modification_date_time()) {
                anadir("Modificado", &gtk::Label::new(Some(&formato::fecha(&fecha))));
            }
            if let Some(fecha) = std::fs::metadata(ruta).ok().and_then(|d| d.created().ok()) {
                anadir("Creado", &gtk::Label::new(Some(&formato::fecha_sistema(fecha))));
            }
        }
        varias => {
            let titulo = gtk::Label::new(Some(&formato::elementos(varias.len())));
            titulo.add_css_class("propiedades-nombre");
            titulo.set_xalign(0.0);
            caja.append(&titulo);
            let carpeta = varias
                .first()
                .and_then(|r| r.parent())
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            anadir("Ubicación", &gtk::Label::new(Some(&carpeta)));
            anadir("Tamaño", &tamano);
            anadir("Contiene", &contiene);
        }
    }
    caja.append(&tabla);

    // El tamaño se calcula aparte
    let rutas = rutas.to_vec();
    let (emisor, receptor) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let total = rutas.iter().map(|r| medir(r)).fold((0, 0, 0), |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2));
        let _ = emisor.send_blocking(total);
    });
    glib::spawn_future_local(async move {
        if let Ok((bytes, archivos, carpetas)) = receptor.recv().await {
            tamano.set_text(&format!("{} ({} bytes)", formato::tamano(bytes), formato::miles(bytes)));
            let archivos_texto = if archivos == 1 { "1 archivo".to_string() } else { format!("{} archivos", formato::miles(archivos)) };
            let carpetas_texto = if carpetas == 1 { "1 carpeta".to_string() } else { format!("{} carpetas", formato::miles(carpetas)) };
            contiene.set_text(&format!("{archivos_texto}, {carpetas_texto}"));
        }
    });
    caja
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn mide_carpetas() {
        let c = std::env::temp_dir().join(format!("kaze-medir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&c);
        std::fs::create_dir_all(c.join("a/b")).unwrap();
        std::fs::write(c.join("a/x.txt"), "12345").unwrap();
        std::fs::write(c.join("a/b/y.txt"), "123").unwrap();
        assert_eq!(super::medir(&c), (8, 2, 2));
        std::fs::remove_dir_all(c).unwrap();
    }
}
