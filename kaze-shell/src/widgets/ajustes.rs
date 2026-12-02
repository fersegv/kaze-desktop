//! Qué widgets hay en el escritorio, dónde están y sus opciones.
//!
//! Se guarda en `~/.config/kaze/widgets.json`. El escritorio y Configuración viven en
//! el mismo programa (la shell), así que cuando algo cambia se avisan directamente.

use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc};

use serde::{Deserialize, Serialize};

/// Cada widget que puede ir en el escritorio.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Id {
    Reloj,
    Tiempo,
    Musica,
    Sistema,
    Calendario,
    Notas,
}

impl Id {
    pub const TODOS: [Id; 6] = [Id::Reloj, Id::Tiempo, Id::Musica, Id::Sistema, Id::Calendario, Id::Notas];

    pub fn nombre(self) -> &'static str {
        match self {
            Id::Reloj => "Reloj",
            Id::Tiempo => "Tiempo",
            Id::Musica => "Música",
            Id::Sistema => "Sistema",
            Id::Calendario => "Calendario",
            Id::Notas => "Notas",
        }
    }

    pub fn descripcion(self) -> &'static str {
        match self {
            Id::Reloj => "La hora en grande, la fecha y un saludo.",
            Id::Tiempo => "El tiempo donde estás y los próximos días.",
            Id::Musica => "Lo que suena en Spotify (o cualquier reproductor) y sus controles.",
            Id::Sistema => "Cuánto procesador, memoria y disco se está usando.",
            Id::Calendario => "El mes entero, con el día de hoy marcado.",
            Id::Notas => "Una nota rápida que se guarda sola.",
        }
    }

    pub fn icono(self) -> &'static str {
        match self {
            Id::Reloj => "reloj",
            Id::Tiempo => "nube",
            Id::Musica => "musica",
            Id::Sistema => "chip",
            Id::Calendario => "calendario",
            Id::Notas => "nota",
        }
    }

    /// Tamaño de la tarjeta (en píxeles lógicos).
    pub fn tamano(self) -> (f64, f64) {
        match self {
            Id::Reloj => (340.0, 148.0),
            Id::Tiempo => (340.0, 214.0),
            Id::Musica => (340.0, 144.0),
            Id::Sistema => (340.0, 150.0),
            Id::Calendario => (300.0, 306.0),
            Id::Notas => (300.0, 220.0),
        }
    }
}

/// De dónde sacar el tiempo.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "modo")]
pub enum Ubicacion {
    /// La averiguamos por tu conexión a internet
    Automatica,
    /// Una ciudad que has elegido tú
    Ciudad { nombre: String, latitud: f64, longitud: f64 },
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    /// Los widgets que se ven, en orden
    pub activos: Vec<Id>,
    /// Dónde los has dejado: fracción del hueco libre (0 = arriba/izquierda, 1 = abajo/derecha).
    /// Así siguen en su sitio aunque cambie la resolución. Los que no están, se colocan solos.
    pub posiciones: HashMap<Id, (f64, f64)>,
    pub ubicacion: Ubicacion,
    pub fahrenheit: bool,
    /// "Buenas noches, Ferran" encima de la hora
    pub saludo: bool,
    pub segundos: bool,
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes {
            activos: vec![Id::Reloj, Id::Tiempo, Id::Musica, Id::Sistema],
            posiciones: HashMap::new(),
            ubicacion: Ubicacion::Automatica,
            fahrenheit: false,
            saludo: true,
            segundos: false,
        }
    }
}

type Aviso = Rc<dyn Fn(&Ajustes)>;

thread_local! {
    static AJUSTES: RefCell<Option<Ajustes>> = const { RefCell::new(None) };
    static AVISOS: RefCell<Vec<Aviso>> = const { RefCell::new(Vec::new()) };
    static EDITAR: RefCell<Vec<Rc<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
    /// Se han apartado las ventanas para colocar los widgets: al terminar, vuelven
    static APARTADAS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static AL_TERMINAR: RefCell<Vec<Rc<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

fn archivo() -> PathBuf {
    kaze_ui::sistema::carpeta_config().join("widgets.json")
}

fn leer() -> Ajustes {
    std::fs::read_to_string(archivo())
        .ok()
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default()
}

fn guardar(ajustes: &Ajustes) {
    let ruta = archivo();
    if let Some(carpeta) = ruta.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    if let Ok(texto) = serde_json::to_string_pretty(ajustes) {
        // Primero a un archivo aparte y luego se cambia de nombre: nunca queda a medias
        let temporal = ruta.with_extension("json.tmp");
        if std::fs::write(&temporal, texto).is_ok() {
            let _ = std::fs::rename(&temporal, &ruta);
        }
    }
}

/// Los ajustes de ahora.
pub fn actuales() -> Ajustes {
    AJUSTES.with(|a| a.borrow_mut().get_or_insert_with(leer).clone())
}

/// Cambia algo, lo guarda y avisa a quien esté escuchando (si de verdad ha cambiado).
pub fn cambiar(cambio: impl FnOnce(&mut Ajustes)) {
    let nuevos = AJUSTES.with(|a| {
        let mut a = a.borrow_mut();
        let ajustes = a.get_or_insert_with(leer);
        let antes = ajustes.clone();
        cambio(ajustes);
        (*ajustes != antes).then(|| ajustes.clone())
    });
    let Some(nuevos) = nuevos else { return };
    guardar(&nuevos);
    let avisos: Vec<Aviso> = AVISOS.with(|a| a.borrow().clone());
    for aviso in avisos {
        aviso(&nuevos);
    }
}

/// Llama a esta función cada vez que cambien los ajustes.
pub fn al_cambiar(funcion: impl Fn(&Ajustes) + 'static) {
    AVISOS.with(|a| a.borrow_mut().push(Rc::new(funcion)));
}

/// Pide que el escritorio entre en el modo de colocar widgets (desde Configuración).
pub fn pedir_edicion() {
    let avisos: Vec<Rc<dyn Fn()>> = EDITAR.with(|a| a.borrow().clone());
    for aviso in avisos {
        aviso();
    }
}

/// Para colocar los widgets desde Configuración se apartan las ventanas.
pub fn apartar_ventanas() {
    APARTADAS.set(true);
}

/// Se ha terminado de colocar: si se habían apartado las ventanas, se avisa
/// para que vuelvan.
pub fn terminar_edicion() {
    if !APARTADAS.replace(false) {
        return;
    }
    let avisos: Vec<Rc<dyn Fn()>> = AL_TERMINAR.with(|a| a.borrow().clone());
    for aviso in avisos {
        aviso();
    }
}

pub fn al_terminar_edicion(funcion: impl Fn() + 'static) {
    AL_TERMINAR.with(|a| a.borrow_mut().push(Rc::new(funcion)));
}

pub fn al_pedir_edicion(funcion: impl Fn() + 'static) {
    EDITAR.with(|a| a.borrow_mut().push(Rc::new(funcion)));
}

/// Activa o quita un widget.
pub fn poner_activo(id: Id, activo: bool) {
    cambiar(|a| {
        if activo && !a.activos.contains(&id) {
            a.activos.push(id);
        } else if !activo {
            a.activos.retain(|x| *x != id);
        }
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_guarda_y_se_lee() {
        let mut ajustes = Ajustes::default();
        ajustes.posiciones.insert(Id::Musica, (1.0, 0.5));
        ajustes.ubicacion = Ubicacion::Ciudad {
            nombre: "Granollers".into(),
            latitud: 41.6,
            longitud: 2.29,
        };
        let texto = serde_json::to_string(&ajustes).unwrap();
        let leidos: Ajustes = serde_json::from_str(&texto).unwrap();
        assert_eq!(leidos, ajustes);
    }

    #[test]
    fn archivo_a_medias_usa_lo_de_siempre() {
        let leidos: Ajustes = serde_json::from_str(r#"{"fahrenheit": true}"#).unwrap();
        assert!(leidos.fahrenheit);
        assert_eq!(leidos.activos.len(), 4);
        assert_eq!(leidos.ubicacion, Ubicacion::Automatica);
    }
}
