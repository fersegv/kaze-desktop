//! Qué ventanas son juegos.
//!
//! Sirve para dos cosas: que la barra de tareas les ponga su icono (Steam los
//! guarda con el número del juego) y saber cuándo hay un juego delante, para
//! que el resto de Kaze no gaste mientras tanto.
//!
//! Los juegos de Windows (Proton) llevan el número en el nombre de su ventana
//! ("steam_app_1030300"). Los demás no: ahí se mira con qué variables arrancó
//! Steam el programa. En X11 hay que preguntarle antes al servidor X de quién
//! es la ventana, y eso se hace en otro hilo para no parar nunca el escritorio.

use std::{collections::HashMap, sync::mpsc};

use smithay::{
    desktop::Window,
    reexports::{
        calloop::{LoopHandle, channel},
        wayland_server::Resource,
        x11rb::{
            self,
            protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _},
        },
    },
};

use crate::{Kaze, ipc::id_de, ventana::Ventana};

#[derive(Default)]
pub struct Juegos {
    /// Para preguntar por una ventana X11: (su número en Kaze, su ventana en X)
    preguntas: Option<mpsc::Sender<(u64, u32)>>,
    /// Lo que se sabe ya de cada ventana
    steam: HashMap<u64, Option<u32>>,
    /// Lo último que se le contó a la shell
    pub contado: Option<bool>,
}

/// Dentro de cada ventana: si ha pedido alguna vez quedarse con el ratón (lo
/// hacen los juegos para mover la cámara).
pub struct PideRaton;

/// "steam_app_1030300" → 1030300. El 0 es de los juegos que no son de Steam.
pub fn steam_de_clase(clase: &str) -> Option<u32> {
    clase.strip_prefix("steam_app_")?.parse().ok().filter(|numero| *numero != 0)
}

/// El juego con que Steam arrancó un programa, mirando sus variables de entorno
/// (el contenido de /proc/<pid>/environ).
pub fn steam_de_entorno(entorno: &[u8]) -> Option<u32> {
    let valor = |nombre: &str| {
        entorno
            .split(|byte| *byte == 0)
            .filter_map(|variable| std::str::from_utf8(variable).ok())
            .find_map(|variable| variable.strip_prefix(nombre)?.strip_prefix('='))
            .and_then(|numero| numero.parse::<u32>().ok())
            .filter(|numero| *numero != 0)
    };
    valor("SteamAppId").or_else(|| valor("SteamGameId"))
}

fn steam_de_proceso(pid: u32) -> Option<u32> {
    steam_de_entorno(&std::fs::read(format!("/proc/{pid}/environ")).ok()?)
}

/// El propio Steam no es un juego (aunque algunas de sus ventanas arranquen
/// con las variables del último que lanzó).
fn es_steam(clase: &str) -> bool {
    matches!(clase.to_lowercase().as_str(), "steam" | "steamwebhelper" | "")
}

/// Empieza a atender preguntas sobre las ventanas del servidor X de Kaze.
pub fn vigilar(kaze: &mut Kaze, pantalla: String) {
    let (preguntar, preguntas) = mpsc::channel::<(u64, u32)>();
    let (responder, respuestas) = channel::channel::<(u64, Option<u32>)>();
    let manejador: LoopHandle<'static, Kaze> = kaze.handle.clone();
    let registrado = manejador.insert_source(respuestas, |evento, _, kaze| {
        if let channel::Event::Msg((id, steam)) = evento {
            kaze.juegos.steam.insert(id, steam);
            if steam.is_some() {
                kaze.pedir_fotograma();
            }
        }
    });
    if registrado.is_err() {
        return;
    }
    std::thread::spawn(move || {
        let Ok((conn, _)) = x11rb::connect(Some(&pantalla)) else { return };
        while let Ok((id, ventana)) = preguntas.recv() {
            let pid = conn
                .res_query_client_ids(&[ClientIdSpec { client: ventana, mask: ClientIdMask::LOCAL_CLIENT_PID }])
                .ok()
                .and_then(|respuesta| respuesta.reply().ok())
                .and_then(|respuesta| respuesta.ids.iter().find_map(|dato| dato.value.first().copied()));
            if responder.send((id, pid.and_then(steam_de_proceso))).is_err() {
                break;
            }
        }
    });
    kaze.juegos.preguntas = Some(preguntar);
}

impl Kaze {
    /// El número de Steam del juego de esta ventana, si es un juego de Steam.
    /// La primera vez puede no saberse todavía: se pregunta y llega enseguida.
    pub fn steam_de(&mut self, ventana: &Window) -> Option<u32> {
        let id = id_de(ventana);
        if let Some(sabido) = self.juegos.steam.get(&id) {
            return *sabido;
        }
        if let Some(x11) = ventana.x11_surface() {
            let clase = x11.class();
            if let Some(steam) = steam_de_clase(&clase) {
                self.juegos.steam.insert(id, Some(steam));
                return Some(steam);
            }
            // Sin nombre todavía (lo pone un momento después) no se decide nada
            if clase.is_empty() {
                return None;
            }
            self.juegos.steam.insert(id, None);
            if !es_steam(&clase)
                && let Some(preguntas) = &self.juegos.preguntas
            {
                let _ = preguntas.send((id, x11.window_id()));
            }
            return None;
        }
        let steam = ventana
            .toplevel()
            .and_then(|toplevel| toplevel.wl_surface().client())
            .and_then(|cliente| cliente.get_credentials(&self.display_handle).ok())
            .and_then(|credenciales| steam_de_proceso(credenciales.pid as u32));
        self.juegos.steam.insert(id, steam);
        steam
    }

    /// ¿Es un juego? Los de Steam, los de Windows que corren con Wine y lo que
    /// está a pantalla completa y se queda con el ratón.
    fn es_juego(&mut self, ventana: &Window) -> bool {
        if self.steam_de(ventana).is_some() {
            return true;
        }
        let de_windows = ventana.x11_surface().is_some_and(|x11| x11.class().to_lowercase().ends_with(".exe"));
        de_windows || (ventana.a_pantalla_completa() && ventana.user_data().get::<PideRaton>().is_some())
    }

    /// El juego que ocupa entera una pantalla (el que tapa hasta la barra de tareas).
    pub fn juego_completo_en(&mut self, salida: &smithay::output::Output) -> Option<Window> {
        if self.bloqueo.activo {
            return None;
        }
        let ventana = self.completa_arriba(salida)?;
        self.es_juego(&ventana).then_some(ventana)
    }

    /// ¿Hay un juego delante ahora mismo? (la ventana que tiene el teclado)
    pub fn juego_delante(&mut self) -> bool {
        if self.bloqueo.activo {
            return false;
        }
        let Some(foco) = self.seat.get_keyboard().and_then(|teclado| teclado.current_focus()) else {
            return false;
        };
        let activa = self.space.elements().find(|ventana| ventana.foco().as_ref() == Some(&foco)).cloned();
        activa.is_some_and(|ventana| self.es_juego(&ventana))
    }

    /// Ya no hay que acordarse de las ventanas que se han cerrado.
    pub fn olvidar_juegos(&mut self) {
        if self.juegos.steam.len() < 64 {
            return;
        }
        let vivas: Vec<u64> =
            self.space.elements().chain(self.ipc.minimizadas.iter().map(|(v, _)| v)).map(id_de).collect();
        self.juegos.steam.retain(|id, _| vivas.contains(id));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_numero_va_en_el_nombre_de_la_ventana() {
        assert_eq!(steam_de_clase("steam_app_1030300"), Some(1030300));
        assert_eq!(steam_de_clase("steam_app_0"), None);
        assert_eq!(steam_de_clase("steam"), None);
        assert_eq!(steam_de_clase("steam_app_"), None);
        assert_eq!(steam_de_clase("Hollow Knight Silksong"), None);
    }

    #[test]
    fn o_en_las_variables_con_que_arranco() {
        let entorno = b"HOME=/home/fer\0SteamAppId=1030300\0SteamGameId=1030300\0LANG=es_ES.UTF-8\0";
        assert_eq!(steam_de_entorno(entorno), Some(1030300));
        // Los atajos a juegos que no son de Steam llevan un número enorme o un cero
        assert_eq!(steam_de_entorno(b"SteamAppId=0\0SteamGameId=12345678901234567890\0"), None);
        assert_eq!(steam_de_entorno(b"SteamGameId=620\0"), Some(620));
        assert_eq!(steam_de_entorno(b"OTRA_SteamAppId=5\0PATH=/usr/bin\0"), None);
        assert_eq!(steam_de_entorno(b""), None);
    }

    #[test]
    fn steam_no_es_un_juego() {
        assert!(es_steam("steam"));
        assert!(es_steam("Steam"));
        assert!(es_steam("steamwebhelper"));
        assert!(!es_steam("hollow_knight"));
    }
}
