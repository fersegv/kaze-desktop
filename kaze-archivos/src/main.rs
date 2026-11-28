//! Kaze Archivos: el explorador de archivos de Kaze OS.
//!
//! Se abre desde el menú inicio, con Win+E (Ctrl+Alt+E en desarrollo), al abrir una
//! carpeta del escritorio, o desde la terminal: `kaze-archivos [carpeta o archivo]`.
//! Si ya está abierto, las órdenes nuevas abren otra ventana en el mismo programa.

mod comprimir;
mod lugares;
mod papelera;
mod propiedades;
mod ventana;

use gtk::{gio, glib, prelude::*};
use lugares::Ubicacion;
use ventana::Explorador;

const ESTILO: &str = include_str!("estilo.css");

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("os.kaze.Archivos")
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    app.connect_startup(|_| {
        kaze_ui::tema::iniciar(ESTILO);
        kaze_ui::sistema::anadir_iconos_del_sistema();
    });
    app.connect_activate(|app| {
        Explorador::nuevo(app, Ubicacion::Carpeta(kaze_ui::sistema::casa())).mostrar();
    });
    app.connect_open(|app, archivos, _| {
        for archivo in archivos {
            let Some(ruta) = archivo.path() else { continue };
            if ruta.is_dir() {
                Explorador::nuevo(app, Ubicacion::Carpeta(ruta)).mostrar();
            } else if let Some(carpeta) = ruta.parent() {
                // Un archivo: se abre su carpeta con él seleccionado
                let explorador = Explorador::nuevo(app, Ubicacion::Carpeta(carpeta.to_path_buf()));
                explorador.seleccionar_cuando_aparezca(vec![ruta.clone()], false);
                explorador.mostrar();
            }
        }
    });
    app.run()
}
