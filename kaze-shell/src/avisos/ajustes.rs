//! Ajustes de las notificaciones (~/.config/kaze/avisos.json): no molestar y qué
//! apps pueden avisar.

use std::{cell::RefCell, collections::BTreeMap, path::PathBuf, rc::Rc};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    /// No molestar: no salen avisos en pantalla (siguen guardándose en el centro).
    /// Los urgentes (una alarma, la batería a punto de acabarse) sí salen.
    pub no_molestar: bool,
    /// Decir en la pantalla de bloqueo cuántas notificaciones hay
    pub en_bloqueo: bool,
    /// Las apps que han avisado alguna vez (clave → nombre) y si pueden avisar
    pub apps: BTreeMap<String, App>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct App {
    pub nombre: String,
    pub activa: bool,
}

impl Default for App {
    fn default() -> Self {
        App { nombre: String::new(), activa: true }
    }
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes { no_molestar: false, en_bloqueo: true, apps: BTreeMap::new() }
    }
}

type Aviso = Rc<dyn Fn(&Ajustes)>;

thread_local! {
    static AJUSTES: RefCell<Option<Ajustes>> = const { RefCell::new(None) };
    static AVISOS: RefCell<Vec<Aviso>> = const { RefCell::new(Vec::new()) };
}

fn archivo() -> PathBuf {
    kaze_ui::sistema::carpeta_config().join("avisos.json")
}

fn leer() -> Ajustes {
    std::fs::read_to_string(archivo()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn actuales() -> Ajustes {
    AJUSTES.with(|a| a.borrow_mut().get_or_insert_with(leer).clone())
}

pub fn cambiar(cambio: impl FnOnce(&mut Ajustes)) {
    let nuevos = AJUSTES.with(|a| {
        let mut a = a.borrow_mut();
        let ajustes = a.get_or_insert_with(leer);
        let antes = ajustes.clone();
        cambio(ajustes);
        (*ajustes != antes).then(|| ajustes.clone())
    });
    let Some(nuevos) = nuevos else { return };
    let ruta = archivo();
    if let Some(carpeta) = ruta.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    if let Ok(texto) = serde_json::to_string_pretty(&nuevos) {
        let _ = std::fs::write(ruta, texto);
    }
    let avisos: Vec<Aviso> = AVISOS.with(|a| a.borrow().clone());
    for aviso in avisos {
        aviso(&nuevos);
    }
}

pub fn al_cambiar(funcion: impl Fn(&Ajustes) + 'static) {
    AVISOS.with(|a| a.borrow_mut().push(Rc::new(funcion)));
}

/// ¿Puede avisar esta app? (Y la apunta si es la primera vez.)
pub fn app_puede_avisar(clave: &str, nombre: &str) -> bool {
    let ajustes = actuales();
    match ajustes.apps.get(clave) {
        Some(app) => {
            if app.nombre != nombre && !nombre.is_empty() {
                let (clave, nombre) = (clave.to_string(), nombre.to_string());
                cambiar(|a| {
                    if let Some(app) = a.apps.get_mut(&clave) {
                        app.nombre = nombre;
                    }
                });
            }
            app.activa
        }
        None => {
            let (clave, nombre) = (clave.to_string(), nombre.to_string());
            cambiar(|a| {
                a.apps.insert(clave, App { nombre, activa: true });
            });
            true
        }
    }
}
