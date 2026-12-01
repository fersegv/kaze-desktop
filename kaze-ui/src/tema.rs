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

/// Un color de Kaze por su nombre ("kaze_lateral"), tal como está en el CSS del tema.
fn color_de(tema: Tema, nombre: &str) -> Option<&'static str> {
    let css = if tema == Tema::Oscuro { OSCURO } else { CLARO };
    let marca = format!("@define-color {nombre} ");
    css.lines().find_map(|linea| linea.strip_prefix(marca.as_str())).map(|valor| valor.trim_end_matches(';').trim())
}

/// La primera línea del CSS que Kaze escribe para las demás apps (así se sabe que
/// el archivo es suyo y no uno que hayas escrito tú).
pub const MARCA_CSS_APPS: &str = "/* Kaze: la barra de título de las apps, como las de Kaze. Se reescribe solo. */";

/// El estilo que se les da a las apps de GTK (Chrome, Firefox, las de GNOME…)
/// para que su barra de título y sus botones de ventana sean como los de Kaze:
/// mismo color, botones anchos hasta el borde y cerrar en rojo.
pub fn css_apps_gtk(apariencia: &Apariencia) -> String {
    let tema = apariencia.tema;
    let color = |nombre: &str, si_no: &'static str| color_de(tema, nombre).unwrap_or(si_no);
    let barra = color("kaze_lateral", "#161619");
    let texto = color("kaze_texto", "#ececf0");
    let peligro = color("kaze_peligro", "#c42b1c");
    let mut css = format!(
        "{MARCA_CSS_APPS}
headerbar, .titlebar:not(headerbar) {{
  background: {barra};
  color: {texto};
  border: none;
  box-shadow: none;
}}
headerbar:backdrop {{
  background: {barra};
}}
"
    );
    // Con los círculos de Mac, cada app pone los suyos; los botones anchos son los de Windows
    if apariencia.ventanas.botones != kaze_ipc::BotonesVentana::Mac {
        css.push_str(&format!(
            "headerbar {{
  padding-right: 0;
}}
headerbar button.titlebutton,
headerbar windowcontrols > button {{
  min-width: 46px;
  min-height: 32px;
  padding: 0;
  margin: 0;
  border: none;
  border-radius: 0;
  box-shadow: none;
  background: none;
  color: {texto};
  -gtk-icon-shadow: none;
}}
headerbar windowcontrols {{
  border-spacing: 0;
  margin: 0;
}}
headerbar windowcontrols > button > image {{
  background: none;
  border-radius: 0;
  padding: 0;
  transition: none;
}}
headerbar button.titlebutton:hover,
headerbar windowcontrols > button:hover {{
  background: alpha({texto}, 0.08);
}}
headerbar button.titlebutton.close:hover,
headerbar windowcontrols > button.close:hover {{
  background: {peligro};
  color: #ffffff;
}}
headerbar windowcontrols > button:hover > image,
headerbar windowcontrols > button:active > image {{
  background: none;
}}
"
        ));
    }
    css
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

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn estilo_para_las_apps_de_gtk() {
        let mut apariencia = Apariencia::default();
        apariencia.tema = Tema::Oscuro;
        let css = css_apps_gtk(&apariencia);
        assert!(css.starts_with(MARCA_CSS_APPS));
        assert!(css.contains("background: #161619;"));
        assert!(css.contains("min-width: 46px;"));
        assert!(css.contains("background: #c42b1c;"));
        if let Ok(destino) = std::env::var("KAZE_CSS_PRUEBA") {
            std::fs::write(destino, &css).unwrap();
        }
        apariencia.tema = Tema::Claro;
        assert!(css_apps_gtk(&apariencia).contains("background: #eeeef2;"));
        // Con los círculos de Mac, las apps se quedan con sus botones
        apariencia.ventanas.botones = kaze_ipc::BotonesVentana::Mac;
        assert!(!css_apps_gtk(&apariencia).contains("min-width: 46px;"));
    }

    #[test]
    fn botones_como_los_entiende_gtk() {
        let mut apariencia = Apariencia::default();
        apariencia.ventanas.botones = kaze_ipc::BotonesVentana::Windows;
        assert_eq!(botones_gtk(&apariencia), ":minimize,maximize,close");
        apariencia.ventanas.botones = kaze_ipc::BotonesVentana::Mac;
        assert_eq!(botones_gtk(&apariencia), "close,minimize,maximize:");
    }
}
