//! Modo claro y oscuro de Kaze, y los estilos que comparten todas las apps.
//!
//! El tema elegido se guarda en `~/.config/kaze/apariencia.json`. Cada parte de Kaze
//! (la shell, Archivos…) vigila ese archivo: en cuanto cambia, todo cambia de color
//! a la vez, sin reiniciar nada.
//!
//! Los colores tienen nombre (`@kaze_texto`, `@kaze_fondo`…) y se definen en
//! `oscuro.css` y `claro.css`. El resto del CSS solo usa esos nombres.

use std::{cell::RefCell, path::PathBuf};

use gtk::{gdk, gio, prelude::*};
pub use kaze_ipc::Tema;

use crate::sistema;

const BASE: &str = include_str!("base.css");
const OSCURO: &str = include_str!("oscuro.css");
const CLARO: &str = include_str!("claro.css");

struct Estado {
    colores: gtk::CssProvider,
    tema: Tema,
    _vigilante: Option<gio::FileMonitor>,
    al_cambiar: Vec<Box<dyn Fn(Tema)>>,
}

thread_local! {
    static ESTADO: RefCell<Option<Estado>> = const { RefCell::new(None) };
}

/// Dónde se guarda la apariencia.
pub fn archivo() -> PathBuf {
    sistema::carpeta_config().join("apariencia.json")
}

/// El tema guardado.
pub fn leer() -> Tema {
    std::fs::read_to_string(archivo())
        .ok()
        .and_then(|texto| serde_json::from_str::<kaze_ipc::Apariencia>(&texto).ok())
        .map(|a| a.tema)
        .unwrap_or_default()
}

/// Guarda el tema. Todas las partes de Kaze lo notan y cambian solas.
pub fn guardar(tema: Tema) {
    let _ = std::fs::create_dir_all(sistema::carpeta_config());
    let apariencia = kaze_ipc::Apariencia { tema };
    if let Ok(texto) = serde_json::to_string_pretty(&apariencia)
        && let Err(error) = std::fs::write(archivo(), texto)
    {
        eprintln!("Kaze: no se pudo guardar el tema: {error}");
    }
    // En esta misma app, sin esperar al aviso del archivo
    aplicar(tema);
}

/// El tema que se está usando ahora.
pub fn actual() -> Tema {
    ESTADO.with(|e| e.borrow().as_ref().map(|e| e.tema)).unwrap_or_else(leer)
}

/// Carga los estilos de Kaze (comunes + los de la app) y empieza a seguir el tema.
/// Se llama una vez, al arrancar la app.
pub fn iniciar(css_app: &str) {
    let Some(pantalla) = gdk::Display::default() else { return };
    let prioridad = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION;

    let base = gtk::CssProvider::new();
    base.load_from_string(BASE);
    gtk::style_context_add_provider_for_display(&pantalla, &base, prioridad);
    let app = gtk::CssProvider::new();
    app.load_from_string(css_app);
    gtk::style_context_add_provider_for_display(&pantalla, &app, prioridad);
    // Los colores, por encima: el modo claro también cambia algún detalle (iconos)
    let colores = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(&pantalla, &colores, prioridad + 1);

    // Vigilamos el archivo: si otra parte de Kaze cambia el tema, cambiamos también
    let _ = std::fs::create_dir_all(sistema::carpeta_config());
    let vigilante = gio::File::for_path(archivo())
        .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        .ok();
    if let Some(vigilante) = &vigilante {
        vigilante.connect_changed(|_, _, _, evento| {
            if matches!(
                evento,
                gio::FileMonitorEvent::ChangesDoneHint | gio::FileMonitorEvent::Created | gio::FileMonitorEvent::Changed
            ) {
                aplicar(leer());
            }
        });
    }

    let tema = leer();
    ESTADO.with(|e| {
        e.replace(Some(Estado {
            colores,
            tema,
            _vigilante: vigilante,
            al_cambiar: Vec::new(),
        }))
    });
    poner_colores(tema);
}

/// Para hacer algo más cuando cambia el tema (por ejemplo, avisar al compositor).
pub fn al_cambiar(funcion: impl Fn(Tema) + 'static) {
    ESTADO.with(|e| {
        if let Some(estado) = e.borrow_mut().as_mut() {
            estado.al_cambiar.push(Box::new(funcion));
        }
    });
}

fn aplicar(tema: Tema) {
    let cambia = ESTADO.with(|e| {
        let mut e = e.borrow_mut();
        match e.as_mut() {
            Some(estado) if estado.tema != tema => {
                estado.tema = tema;
                true
            }
            _ => false,
        }
    });
    if !cambia {
        return;
    }
    poner_colores(tema);
    ESTADO.with(|e| {
        if let Some(estado) = e.borrow().as_ref() {
            for funcion in &estado.al_cambiar {
                funcion(tema);
            }
        }
    });
}

fn poner_colores(tema: Tema) {
    ESTADO.with(|e| {
        if let Some(estado) = e.borrow().as_ref() {
            estado.colores.load_from_string(match tema {
                Tema::Oscuro => OSCURO,
                Tema::Claro => CLARO,
            });
        }
    });
    // Las piezas de GTK que no estilamos nosotros (barras de desplazamiento, interruptores…)
    if let Some(ajustes) = gtk::Settings::default() {
        poner_esquema(&ajustes, tema);
    }
}

/// Le dice a GTK si queremos sus piezas en claro u oscuro. Desde GTK 4.20 se hace con
/// "gtk-interface-color-scheme" (la forma antigua avisa en la terminal de que está obsoleta).
fn poner_esquema(ajustes: &gtk::Settings, tema: Tema) {
    use gtk::glib;
    if let Some(propiedad) = ajustes.find_property("gtk-interface-color-scheme")
        && let Some(clase) = glib::EnumClass::with_type(propiedad.value_type())
    {
        // Valores de GtkInterfaceColorScheme: 2 = oscuro, 3 = claro
        let valor = clase.to_value(if tema == Tema::Oscuro { 2 } else { 3 });
        if let Some(valor) = valor {
            ajustes.set_property_from_value("gtk-interface-color-scheme", &valor);
            return;
        }
    }
    ajustes.set_gtk_application_prefer_dark_theme(tema == Tema::Oscuro);
}
