//! Lo que cuenta systemd-logind (el que gestiona sesiones, suspender y apagar):
//!
//! - Antes de suspender, bloqueamos la pantalla (pedimos a logind que espere un
//!   momento para que dé tiempo a que se vea el bloqueo, y no tu escritorio, al volver).
//! - `loginctl lock-session` (o un programa que pida bloquear) → bloqueamos.
//! - Le decimos a logind si la sesión está bloqueada (otros programas lo miran).

use std::{cell::RefCell, os::fd::OwnedFd, rc::Rc, time::Duration};

use gtk::{gio, glib, prelude::*};

const LOGIND: &str = "org.freedesktop.login1";
const RUTA: &str = "/org/freedesktop/login1";
const GESTOR: &str = "org.freedesktop.login1.Manager";
const SESION: &str = "org.freedesktop.login1.Session";

#[derive(Clone)]
pub struct Logind {
    i: Rc<Interior>,
}

struct Interior {
    conexion: RefCell<Option<gio::DBusConnection>>,
    /// Nuestra sesión en logind (para "bloqueada sí/no")
    sesion: RefCell<Option<String>>,
    /// Mientras lo tengamos, logind espera a que bloqueemos antes de suspender
    espera: RefCell<Option<OwnedFd>>,
    _avisos: RefCell<Vec<gio::SignalSubscription>>,
}

impl Logind {
    /// Empieza a escuchar. `bloquear` se llama cuando hay que bloquear la pantalla.
    /// `despertar`, al volver de suspender.
    pub fn conectar(bloquear: impl Fn() + 'static, despertar: impl Fn() + 'static) -> Self {
        let logind = Logind {
            i: Rc::new(Interior {
                conexion: RefCell::new(None),
                sesion: RefCell::new(None),
                espera: RefCell::new(None),
                _avisos: RefCell::new(Vec::new()),
            }),
        };
        let yo = logind.clone();
        let bloquear = Rc::new(bloquear);
        glib::spawn_future_local(async move {
            let Ok(conexion) = gio::bus_get_future(gio::BusType::System).await else { return };
            yo.i.conexion.replace(Some(conexion.clone()));
            yo.i.sesion.replace(nuestra_sesion(&conexion).await);

            let mut avisos = Vec::new();
            // Antes de suspender (true) y al volver (false)
            let (debil, bloquear_aqui) = (Rc::downgrade(&yo.i), bloquear.clone());
            let despertar = Rc::new(despertar);
            avisos.push(conexion.subscribe_to_signal(
                Some(LOGIND),
                Some(GESTOR),
                Some("PrepareForSleep"),
                Some(RUTA),
                None,
                gio::DBusSignalFlags::NONE,
                move |senal| {
                    let Some(i) = debil.upgrade() else { return };
                    let yo = Logind { i };
                    if senal.parameters.child_value(0).get::<bool>().unwrap_or(false) {
                        bloquear_aqui();
                        // Un momento para que se pinte el bloqueo y luego dejamos suspender
                        glib::timeout_add_local_once(Duration::from_millis(400), move || {
                            yo.i.espera.replace(None);
                        });
                    } else {
                        despertar();
                        yo.pedir_espera();
                    }
                },
            ));
            // loginctl lock-session (va a la ruta de nuestra sesión)
            if let Some(ruta) = yo.i.sesion.borrow().clone() {
                let bloquear_aqui = bloquear.clone();
                avisos.push(conexion.subscribe_to_signal(
                    Some(LOGIND),
                    Some(SESION),
                    Some("Lock"),
                    Some(&ruta),
                    None,
                    gio::DBusSignalFlags::NONE,
                    move |_| bloquear_aqui(),
                ));
            }
            yo.i._avisos.replace(avisos);
            yo.pedir_espera();
        });
        logind
    }

    /// Le pide a logind que, antes de suspender, nos espere (hasta que soltemos).
    fn pedir_espera(&self) {
        let Some(conexion) = self.i.conexion.borrow().clone() else { return };
        let debil = Rc::downgrade(&self.i);
        glib::spawn_future_local(async move {
            let parametros = ("sleep", "Kaze", "Bloquear la pantalla antes de suspender", "delay").to_variant();
            let respuesta = conexion
                .call_with_unix_fd_list_future(
                    Some(LOGIND),
                    RUTA,
                    GESTOR,
                    "Inhibit",
                    Some(&parametros),
                    Some(glib::VariantTy::new("(h)").unwrap()),
                    gio::DBusCallFlags::NONE,
                    3000,
                    gio::UnixFDList::NONE,
                )
                .await;
            let Ok((valor, Some(lista))) = respuesta else { return };
            let indice = valor.child_value(0).get::<glib::variant::Handle>().map(|h| h.0).unwrap_or(0);
            if let (Some(i), Ok(fd)) = (debil.upgrade(), lista.get(indice)) {
                i.espera.replace(Some(fd));
            }
        });
    }

    /// Le cuenta a logind si la sesión está bloqueada.
    pub fn marcar_bloqueada(&self, bloqueada: bool) {
        let (Some(conexion), Some(ruta)) = (self.i.conexion.borrow().clone(), self.i.sesion.borrow().clone()) else {
            return;
        };
        glib::spawn_future_local(async move {
            let _ = conexion
                .call_future(
                    Some(LOGIND),
                    &ruta,
                    SESION,
                    "SetLockedHint",
                    Some(&(bloqueada,).to_variant()),
                    None,
                    gio::DBusCallFlags::NONE,
                    2000,
                )
                .await;
        });
    }
}

/// La ruta de nuestra sesión en logind (la de este programa).
async fn nuestra_sesion(conexion: &gio::DBusConnection) -> Option<String> {
    let respuesta = conexion
        .call_future(
            Some(LOGIND),
            RUTA,
            GESTOR,
            "GetSessionByPID",
            Some(&(std::process::id(),).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            2000,
        )
        .await
        .ok()?;
    let ruta = respuesta.child_value(0);
    ruta.str().map(str::to_string).or_else(|| ruta.get::<glib::variant::ObjectPath>().map(|r| r.as_str().to_string()))
}
