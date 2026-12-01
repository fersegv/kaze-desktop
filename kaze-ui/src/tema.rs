//! Modo claro y oscuro de Kaze, color de énfasis, y los estilos que comparten todas
//! las apps.
//!
//! La apariencia (tema, color de énfasis, barra de tareas, ventanas) se guarda en
//! `~/.config/kaze/apariencia.json`. Cada parte de Kaze (la shell, Archivos…) vigila
//! ese archivo: en cuanto cambia, todo cambia a la vez, sin reiniciar nada.
//!
//! Los colores tienen nombre (`@kaze_texto`, `@kaze_fondo`…) y se definen en
//! `oscuro.css` y `claro.css`. El resto del CSS solo usa esos nombres.

use std::{cell::RefCell, path::PathBuf};

use gtk::{gdk, gio, prelude::*};
pub use kaze_ipc::{Acento, Apariencia, Tema};

use crate::sistema;

const BASE: &str = include_str!("base.css");
const OSCURO: &str = include_str!("oscuro.css");
const CLARO: &str = include_str!("claro.css");

/// Lo que se avisa cuando cambia la apariencia.
type AvisosApariencia = Vec<Box<dyn Fn(&Apariencia)>>;

struct Estado {
    colores: gtk::CssProvider,
    acento: gtk::CssProvider,
    apariencia: Apariencia,
    _vigilante: Option<gio::FileMonitor>,
    al_cambiar: Vec<Box<dyn Fn(Tema)>>,
    al_cambiar_apariencia: AvisosApariencia,
}

thread_local! {
    static ESTADO: RefCell<Option<Estado>> = const { RefCell::new(None) };
}

/// Dónde se guarda la apariencia.
pub fn archivo() -> PathBuf {
    sistema::carpeta_config().join("apariencia.json")
}

/// La apariencia guardada (si no hay archivo o está mal, la de serie).
pub fn leer_apariencia() -> Apariencia {
    std::fs::read_to_string(archivo())
        .ok()
        .and_then(|texto| serde_json::from_str::<Apariencia>(&texto).ok())
        .unwrap_or_default()
}

/// El tema guardado.
pub fn leer() -> Tema {
    leer_apariencia().tema
}

/// Guarda la apariencia entera. Todas las partes de Kaze lo notan y cambian solas.
pub fn guardar_apariencia(apariencia: &Apariencia) {
    let _ = std::fs::create_dir_all(sistema::carpeta_config());
    // Primero a un archivo temporal y luego se cambia de nombre: así nadie lee
    // nunca un archivo a medio escribir
    let temporal = archivo().with_extension("json.tmp");
    if let Ok(texto) = serde_json::to_string_pretty(apariencia)
        && let Err(error) = std::fs::write(&temporal, texto).and_then(|_| std::fs::rename(&temporal, archivo()))
    {
        eprintln!("Kaze: no se pudo guardar la apariencia: {error}");
    }
    // En esta misma app, sin esperar al aviso del archivo
    aplicar(apariencia.clone());
}

/// Cambia solo una parte de la apariencia y la guarda.
pub fn cambiar(cambio: impl FnOnce(&mut Apariencia)) {
    let mut apariencia = apariencia_actual();
    cambio(&mut apariencia);
    guardar_apariencia(&apariencia);
}

/// Guarda el tema. Todas las partes de Kaze lo notan y cambian solas.
pub fn guardar(tema: Tema) {
    cambiar(|a| a.tema = tema);
}

/// La apariencia que se está usando ahora.
pub fn apariencia_actual() -> Apariencia {
    ESTADO.with(|e| e.borrow().as_ref().map(|e| e.apariencia.clone())).unwrap_or_else(leer_apariencia)
}

/// Los botones de ventana, como los entienden GTK y Chrome (`button-layout`).
pub fn botones_gtk(apariencia: &Apariencia) -> &'static str {
    match apariencia.ventanas.botones {
        kaze_ipc::BotonesVentana::Mac => "close,minimize,maximize:",
        _ => ":minimize,maximize,close",
    }
}

/// El tema que se está usando ahora.
pub fn actual() -> Tema {
    apariencia_actual().tema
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
    // Y el color de énfasis elegido, por encima de los colores del tema
    let acento = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(&pantalla, &acento, prioridad + 2);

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
                aplicar(leer_apariencia());
            }
        });
    }

    let apariencia = leer_apariencia();
    ESTADO.with(|e| {
        e.replace(Some(Estado {
            colores,
            acento,
            apariencia: apariencia.clone(),
            _vigilante: vigilante,
            al_cambiar: Vec::new(),
            al_cambiar_apariencia: Vec::new(),
        }))
    });
    poner_colores(apariencia.tema);
    poner_acento(apariencia.acento, apariencia.tema);
}

/// Para hacer algo más cuando cambia el tema (por ejemplo, avisar al compositor).
pub fn al_cambiar(funcion: impl Fn(Tema) + 'static) {
    ESTADO.with(|e| {
        if let Some(estado) = e.borrow_mut().as_mut() {
            estado.al_cambiar.push(Box::new(funcion));
        }
    });
}

/// Para hacer algo más cuando cambia cualquier cosa de la apariencia
/// (la barra de tareas, las ventanas, el color de énfasis…).
pub fn al_cambiar_apariencia(funcion: impl Fn(&Apariencia) + 'static) {
    ESTADO.with(|e| {
        if let Some(estado) = e.borrow_mut().as_mut() {
            estado.al_cambiar_apariencia.push(Box::new(funcion));
        }
    });
}

fn aplicar(apariencia: Apariencia) {
    let antes = ESTADO.with(|e| {
        let mut e = e.borrow_mut();
        match e.as_mut() {
            Some(estado) if estado.apariencia != apariencia => {
                Some(std::mem::replace(&mut estado.apariencia, apariencia.clone()))
            }
            _ => None,
        }
    });
    let Some(antes) = antes else { return };
    let cambia_tema = antes.tema != apariencia.tema;
    if cambia_tema {
        poner_colores(apariencia.tema);
    }
    if cambia_tema || antes.acento != apariencia.acento {
        poner_acento(apariencia.acento, apariencia.tema);
    }
    // Avisos (sin tener prestado el estado: un aviso puede querer leerlo)
    let (de_tema, de_apariencia) = ESTADO.with(|e| {
        let mut e = e.borrow_mut();
        match e.as_mut() {
            Some(estado) => (
                std::mem::take(&mut estado.al_cambiar),
                std::mem::take(&mut estado.al_cambiar_apariencia),
            ),
            None => (Vec::new(), Vec::new()),
        }
    });
    if cambia_tema {
        for funcion in &de_tema {
            funcion(apariencia.tema);
        }
    }
    for funcion in &de_apariencia {
        funcion(&apariencia);
    }
    // Se devuelven (y se conservan los que se hayan añadido mientras tanto)
    ESTADO.with(|e| {
        if let Some(estado) = e.borrow_mut().as_mut() {
            let nuevos_tema = std::mem::replace(&mut estado.al_cambiar, de_tema);
            estado.al_cambiar.extend(nuevos_tema);
            let nuevos = std::mem::replace(&mut estado.al_cambiar_apariencia, de_apariencia);
            estado.al_cambiar_apariencia.extend(nuevos);
        }
    });
}

/// El color de énfasis elegido, en lugar del azul de serie.
fn poner_acento(acento: Acento, tema: Tema) {
    let (r, g, b) = acento.rgb(tema);
    let (tr, tg, tb) = Acento::rgb_texto(tema);
    let (relleno, borde) = match tema {
        Tema::Oscuro => (0.26, 0.55),
        Tema::Claro => (0.15, 0.45),
    };
    let css = format!(
        "@define-color kaze_acento rgb({r},{g},{b});\n\
         @define-color kaze_texto_acento rgb({tr},{tg},{tb});\n\
         @define-color kaze_seleccion rgba({r},{g},{b},{relleno});\n\
         @define-color kaze_seleccion_borde rgba({r},{g},{b},{borde});\n"
    );
    ESTADO.with(|e| {
        if let Some(estado) = e.borrow().as_ref() {
            estado.acento.load_from_string(&css);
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
