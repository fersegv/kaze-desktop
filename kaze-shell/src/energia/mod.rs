//! Energía: cuándo se apaga la pantalla y cuándo se suspende el equipo (distinto con
//! batería y enchufado, como en Windows), el aviso de batería baja y el ahorro de
//! batería automático.
//!
//! Quien apaga la pantalla y suspende es el compositor (es el que sabe si tocas el
//! teclado o el ratón); aquí decidimos los minutos según si estás con batería, y le
//! contamos si alguna app pide que no (un vídeo en el navegador, una llamada…).
//! La batería la cuenta UPower.

pub mod pagina;
mod salvapantallas;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};

use gtk::{gio, glib, prelude::*};
use kaze_ipc::Orden;
use serde::{Deserialize, Serialize};

use crate::{avisos::Avisos, centro::servicios, ipc::Canal};

const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_RUTA: &str = "/org/freedesktop/UPower";
const PANTALLA_BATERIA: &str = "/org/freedesktop/UPower/devices/DisplayDevice";

/// Por debajo de esto, "batería baja" (y ahorro automático); por debajo de lo otro, urgente.
pub const BATERIA_BAJA: f64 = 20.0;
pub const BATERIA_CRITICA: f64 = 10.0;

thread_local! {
    static PRINCIPAL: RefCell<Option<Energia>> = const { RefCell::new(None) };
}

/// La de la shell (para Configuración).
pub fn principal() -> Option<Energia> {
    PRINCIPAL.with(|p| p.borrow().clone())
}

/// Ajustes de energía (~/.config/kaze/energia.json). Minutos; None = nunca.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    pub pantalla_red: Option<u32>,
    pub suspender_red: Option<u32>,
    pub pantalla_bateria: Option<u32>,
    pub suspender_bateria: Option<u32>,
    /// Activar el ahorro de batería al bajar del 20 % (y quitarlo al enchufar)
    pub ahorro_automatico: bool,
}

impl Default for Ajustes {
    fn default() -> Self {
        // Como Windows, pero sin suspender solo si está enchufado (descargas, VM…)
        Ajustes {
            pantalla_red: Some(10),
            suspender_red: None,
            pantalla_bateria: Some(5),
            suspender_bateria: Some(15),
            ahorro_automatico: true,
        }
    }
}

fn archivo_ajustes() -> std::path::PathBuf {
    kaze_ui::sistema::carpeta_config().join("energia.json")
}

pub fn leer_ajustes() -> Ajustes {
    std::fs::read_to_string(archivo_ajustes())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn guardar_ajustes(ajustes: &Ajustes) {
    let ruta = archivo_ajustes();
    if let Some(carpeta) = ruta.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    if let Ok(texto) = serde_json::to_string_pretty(ajustes) {
        let _ = std::fs::write(ruta, texto);
    }
}

/// Cómo está la batería.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Bateria {
    pub porcentaje: f64,
    pub cargando: bool,
    /// Funcionando con la batería (desenchufado)
    pub en_bateria: bool,
    /// Lo que le queda (segundos; 0 si no se sabe)
    pub restante: i64,
}

impl Bateria {
    /// "54 %", "54 % · quedan 2 h 10 min", "80 % · cargando"…
    pub fn texto(&self) -> String {
        let porcentaje = format!("{:.0} %", self.porcentaje);
        if self.cargando {
            format!("{porcentaje} · cargando")
        } else if self.en_bateria && self.restante > 60 {
            format!("{porcentaje} · quedan {}", duracion(self.restante))
        } else {
            porcentaje
        }
    }
}

/// "2 h 10 min", "45 min".
pub fn duracion(segundos: i64) -> String {
    let minutos = segundos / 60;
    match (minutos / 60, minutos % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Una app que ha pedido que no se apague la pantalla.
#[derive(Clone, Debug, PartialEq)]
pub struct Inhibidor {
    pub app: String,
    pub motivo: String,
}

type AlCambiar = Rc<dyn Fn()>;

#[derive(Clone)]
pub struct Energia {
    i: Rc<Interior>,
}

struct Interior {
    canal: Canal,
    avisos: Avisos,
    bateria: RefCell<Option<Bateria>>,
    aviso_baja: Cell<Option<u32>>,
    aviso_critica: Cell<Option<u32>>,
    /// Si el ahorro lo hemos puesto nosotros, el modo que había antes (para volver)
    ahorro_puesto: RefCell<Option<String>>,
    /// Apps que piden que no se apague (por D-Bus) y programas (por logind)
    por_apps: RefCell<Vec<Inhibidor>>,
    por_logind: RefCell<Vec<Inhibidor>>,
    inhibida_enviada: Cell<Option<bool>>,
    al_cambiar: RefCell<Vec<AlCambiar>>,
    _avisos_upower: RefCell<Vec<gio::SignalSubscription>>,
}

impl Energia {
    /// `bloqueada` y `bloquear` son para las apps que preguntan por la pantalla de
    /// bloqueo (org.freedesktop.ScreenSaver).
    pub fn nueva(canal: Canal, avisos: Avisos, bloqueada: impl Fn() -> bool + 'static, bloquear: impl Fn() + 'static) -> Self {
        let energia = Energia {
            i: Rc::new(Interior {
                canal,
                avisos,
                bateria: RefCell::new(None),
                aviso_baja: Cell::new(None),
                aviso_critica: Cell::new(None),
                ahorro_puesto: RefCell::new(None),
                por_apps: RefCell::new(Vec::new()),
                por_logind: RefCell::new(Vec::new()),
                inhibida_enviada: Cell::new(None),
                al_cambiar: RefCell::new(Vec::new()),
                _avisos_upower: RefCell::new(Vec::new()),
            }),
        };
        PRINCIPAL.with(|p| p.replace(Some(energia.clone())));
        salvapantallas::ofrecer(&energia, Rc::new(bloqueada), Rc::new(bloquear));
        energia.vigilar_bateria();
        energia.vigilar_logind();
        energia.aplicar();
        energia.mandar_inhibicion();
        energia
    }

    /// Para que la página de Configuración se repinte cuando algo cambia.
    pub fn al_cambiar(&self, funcion: impl Fn() + 'static) {
        self.i.al_cambiar.borrow_mut().push(Rc::new(funcion));
    }

    fn avisar(&self) {
        let funciones: Vec<AlCambiar> = self.i.al_cambiar.borrow().clone();
        for funcion in funciones {
            funcion();
        }
    }

    pub fn bateria(&self) -> Option<Bateria> {
        self.i.bateria.borrow().clone()
    }

    /// Quién pide ahora mismo que no se apague la pantalla.
    pub fn inhibidores(&self) -> Vec<Inhibidor> {
        let mut todos = self.i.por_apps.borrow().clone();
        todos.extend(self.i.por_logind.borrow().iter().cloned());
        todos
    }

    /// Manda al compositor los minutos que tocan (con batería o enchufado).
    pub fn aplicar(&self) {
        let ajustes = leer_ajustes();
        let en_bateria = self.bateria().is_some_and(|b| b.en_bateria);
        let (pantalla, suspender) = if en_bateria {
            (ajustes.pantalla_bateria, ajustes.suspender_bateria)
        } else {
            (ajustes.pantalla_red, ajustes.suspender_red)
        };
        self.i.canal.enviar(&Orden::AjustesEnergia { pantalla, suspender });
    }

    // ───────────── Apps que piden que no se apague ─────────────

    pub(crate) fn poner_inhibidores_apps(&self, lista: Vec<Inhibidor>) {
        self.i.por_apps.replace(lista);
        self.mandar_inhibicion();
    }

    fn mandar_inhibicion(&self) {
        let activo = !self.i.por_apps.borrow().is_empty() || !self.i.por_logind.borrow().is_empty();
        if self.i.inhibida_enviada.replace(Some(activo)) != Some(activo) {
            self.i.canal.enviar(&Orden::InhibirInactividad { activo });
        }
        self.avisar();
    }

    /// Programas que piden a logind que no se quede en reposo (`systemd-inhibit`):
    /// se mira cada poco.
    fn vigilar_logind(&self) {
        let debil = Rc::downgrade(&self.i);
        glib::spawn_future_local(async move {
            let Ok(conexion) = gio::bus_get_future(gio::BusType::System).await else { return };
            loop {
                let Some(i) = debil.upgrade() else { return };
                let lista = inhibidores_logind(&conexion).await;
                if *i.por_logind.borrow() != lista {
                    i.por_logind.replace(lista);
                    Energia { i }.mandar_inhibicion();
                }
                glib::timeout_future(Duration::from_secs(20)).await;
            }
        });
    }

    // ───────────── Batería ─────────────

    fn vigilar_bateria(&self) {
        let debil = Rc::downgrade(&self.i);
        glib::spawn_future_local(async move {
            let Ok(conexion) = gio::bus_get_future(gio::BusType::System).await else { return };
            let Some(i) = debil.upgrade() else { return };
            let yo = Energia { i };
            let mut suscripciones = Vec::new();
            for ruta in [UPOWER_RUTA, PANTALLA_BATERIA] {
                let debil = Rc::downgrade(&yo.i);
                let conexion_aviso = conexion.clone();
                suscripciones.push(conexion.subscribe_to_signal(
                    Some(UPOWER),
                    Some("org.freedesktop.DBus.Properties"),
                    Some("PropertiesChanged"),
                    Some(ruta),
                    None,
                    gio::DBusSignalFlags::NONE,
                    move |_| {
                        if let Some(i) = debil.upgrade() {
                            let conexion = conexion_aviso.clone();
                            glib::spawn_future_local(async move { Energia { i }.leer_bateria(&conexion).await });
                        }
                    },
                ));
            }
            yo.i._avisos_upower.replace(suscripciones);
            yo.leer_bateria(&conexion).await;
            // Sin UPower: leemos la batería del sistema de vez en cuando
            if yo.bateria().is_none() {
                loop {
                    let nueva = servicios::leer_bateria().map(|b| Bateria {
                        porcentaje: b.porcentaje as f64,
                        cargando: b.cargando,
                        en_bateria: !b.cargando,
                        restante: 0,
                    });
                    yo.poner_bateria(nueva);
                    glib::timeout_future(Duration::from_secs(60)).await;
                }
            }
        });
    }

    async fn leer_bateria(&self, conexion: &gio::DBusConnection) {
        let en_bateria = propiedad(conexion, UPOWER_RUTA, "org.freedesktop.UPower", "OnBattery")
            .await
            .and_then(|v| v.get::<bool>());
        let Some(datos) = propiedades(conexion, PANTALLA_BATERIA, "org.freedesktop.UPower.Device").await else {
            return;
        };
        let presente = datos.get("IsPresent").and_then(|v| v.get::<bool>()).unwrap_or(false);
        // Tipo 2 = batería (un PC de sobremesa no tiene)
        let tipo = datos.get("Type").and_then(|v| v.get::<u32>()).unwrap_or(0);
        if !presente || tipo != 2 {
            self.poner_bateria(None);
            return;
        }
        let estado = datos.get("State").and_then(|v| v.get::<u32>()).unwrap_or(0);
        let bateria = Bateria {
            porcentaje: datos.get("Percentage").and_then(|v| v.get::<f64>()).unwrap_or(0.0),
            // 1 cargando, 4 cargada, 5 esperando a cargar
            cargando: matches!(estado, 1 | 4 | 5),
            en_bateria: en_bateria.unwrap_or(estado == 2),
            restante: datos.get("TimeToEmpty").and_then(|v| v.get::<i64>()).unwrap_or(0),
        };
        self.poner_bateria(Some(bateria));
    }

    fn poner_bateria(&self, bateria: Option<Bateria>) {
        let antes = self.i.bateria.replace(bateria.clone());
        let cambio_enchufe = antes.as_ref().map(|b| b.en_bateria) != bateria.as_ref().map(|b| b.en_bateria);
        if cambio_enchufe {
            self.aplicar();
        }
        self.revisar_bateria();
        if antes != bateria {
            self.avisar();
        }
    }

    /// Avisos de batería baja y ahorro automático.
    fn revisar_bateria(&self) {
        let Some(bateria) = self.bateria() else { return };
        if !bateria.en_bateria || bateria.cargando {
            // Enchufado: fuera los avisos y, si pusimos el ahorro, lo quitamos
            for aviso in [&self.i.aviso_baja, &self.i.aviso_critica] {
                if let Some(id) = aviso.take() {
                    self.i.avisos.cerrar(id, 3);
                }
            }
            if let Some(antes) = self.i.ahorro_puesto.take() {
                glib::spawn_future_local(async move {
                    let _ = servicios::poner_perfil(&antes).await;
                });
            }
            return;
        }
        let quedan = if bateria.restante > 60 { format!(" (unos {})", duracion(bateria.restante)) } else { String::new() };
        if bateria.porcentaje <= BATERIA_CRITICA && self.i.aviso_critica.get().is_none() {
            if let Some(id) = self.i.aviso_baja.take() {
                self.i.avisos.cerrar(id, 3);
            }
            let id = self.i.avisos.publicar_sistema(
                "Energía",
                "bateria_0",
                "Batería muy baja",
                &format!(
                    "Queda un {:.0} %{quedan}. Conecta el cargador ya o guarda lo que estés haciendo.",
                    bateria.porcentaje
                ),
                true,
                &[],
                |_| {},
            );
            self.i.aviso_critica.set(Some(id));
        } else if bateria.porcentaje <= BATERIA_BAJA
            && self.i.aviso_baja.get().is_none()
            && self.i.aviso_critica.get().is_none()
        {
            let ahorro = leer_ajustes().ahorro_automatico;
            let mut cuerpo = format!("Queda un {:.0} %{quedan}. Conecta el cargador.", bateria.porcentaje);
            if ahorro {
                cuerpo.push_str(" Se ha activado el ahorro de batería.");
                let yo = self.clone();
                glib::spawn_future_local(async move {
                    let actual = servicios::leer_perfil().await;
                    if let Some(actual) = actual.filter(|p| p != "power-saver")
                        && servicios::poner_perfil("power-saver").await.is_ok()
                    {
                        yo.i.ahorro_puesto.replace(Some(actual));
                    }
                });
            }
            let id = self.i.avisos.publicar_sistema("Energía", "bateria_1", "Batería baja", &cuerpo, false, &[], |_| {});
            self.i.aviso_baja.set(Some(id));
        }
    }
}

async fn propiedad(conexion: &gio::DBusConnection, ruta: &str, interfaz: &str, nombre: &str) -> Option<glib::Variant> {
    let respuesta = conexion
        .call_future(
            Some(UPOWER),
            ruta,
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&(interfaz, nombre).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            3000,
        )
        .await
        .ok()?;
    respuesta.child_value(0).as_variant()
}

async fn propiedades(conexion: &gio::DBusConnection, ruta: &str, interfaz: &str) -> Option<HashMap<String, glib::Variant>> {
    let respuesta = conexion
        .call_future(
            Some(UPOWER),
            ruta,
            "org.freedesktop.DBus.Properties",
            "GetAll",
            Some(&(interfaz,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            3000,
        )
        .await
        .ok()?;
    respuesta.child_value(0).get::<HashMap<String, glib::Variant>>()
}

/// Los programas que piden a logind que el equipo no se quede en reposo.
async fn inhibidores_logind(conexion: &gio::DBusConnection) -> Vec<Inhibidor> {
    let respuesta = conexion
        .call_future(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "ListInhibitors",
            None,
            None,
            gio::DBusCallFlags::NONE,
            3000,
        )
        .await;
    let Ok(respuesta) = respuesta else { return Vec::new() };
    let Some((lista,)) = respuesta.get::<(Vec<(String, String, String, String, u32, u32)>,)>() else {
        return Vec::new();
    };
    lista
        .into_iter()
        .filter(|(que, _, _, modo, _, _)| que.split(':').any(|q| q == "idle") && modo == "block")
        .map(|(_, quien, motivo, _, _, _)| Inhibidor { app: quien, motivo })
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn textos_de_bateria() {
        assert_eq!(duracion(45 * 60), "45 min");
        assert_eq!(duracion(2 * 3600 + 10 * 60), "2 h 10 min");
        assert_eq!(duracion(3600), "1 h");
        let b = Bateria { porcentaje: 54.4, cargando: false, en_bateria: true, restante: 7800 };
        assert_eq!(b.texto(), "54 % · quedan 2 h 10 min");
        let b = Bateria { porcentaje: 80.0, cargando: true, en_bateria: false, restante: 0 };
        assert_eq!(b.texto(), "80 % · cargando");
    }

    #[test]
    fn ajustes_por_defecto_y_viejos() {
        let viejos: Ajustes = serde_json::from_str("{\"pantalla_red\": 3}").unwrap();
        assert_eq!(viejos.pantalla_red, Some(3));
        assert_eq!(viejos.suspender_bateria, Some(15));
        let nunca: Ajustes = serde_json::from_str("{\"pantalla_red\": null}").unwrap();
        assert_eq!(nunca.pantalla_red, None);
    }
}
