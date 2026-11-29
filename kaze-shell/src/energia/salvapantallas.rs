//! "No apagues la pantalla" para las apps: el servicio org.freedesktop.ScreenSaver
//! (y el antiguo org.freedesktop.PowerManagement.Inhibit). Lo usan Chrome, Firefox,
//! VLC, mpv, los juegos con SDL… mientras ponen un vídeo o se juega.
//!
//! Llevamos la cuenta de quién lo ha pedido; si una app se cierra sin avisar, se le
//! quita sola. También contesta si la pantalla está bloqueada y bloquea si se pide.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{gio, glib, prelude::*};

use super::{Energia, Inhibidor};

const SALVAPANTALLAS: &str = r#"
<node>
  <interface name="org.freedesktop.ScreenSaver">
    <method name="Inhibit">
      <arg type="s" name="application_name" direction="in"/>
      <arg type="s" name="reason_for_inhibit" direction="in"/>
      <arg type="u" name="cookie" direction="out"/>
    </method>
    <method name="UnInhibit">
      <arg type="u" name="cookie" direction="in"/>
    </method>
    <method name="GetActive">
      <arg type="b" name="active" direction="out"/>
    </method>
    <method name="SetActive">
      <arg type="b" name="active" direction="in"/>
      <arg type="b" name="result" direction="out"/>
    </method>
    <method name="Lock"/>
    <method name="GetActiveTime">
      <arg type="u" name="seconds" direction="out"/>
    </method>
    <method name="GetSessionIdleTime">
      <arg type="u" name="seconds" direction="out"/>
    </method>
    <method name="SimulateUserActivity"/>
    <signal name="ActiveChanged">
      <arg type="b" name="active"/>
    </signal>
  </interface>
</node>"#;

const GESTION_ENERGIA: &str = r#"
<node>
  <interface name="org.freedesktop.PowerManagement.Inhibit">
    <method name="Inhibit">
      <arg type="s" name="application" direction="in"/>
      <arg type="s" name="reason" direction="in"/>
      <arg type="u" name="cookie" direction="out"/>
    </method>
    <method name="UnInhibit">
      <arg type="u" name="cookie" direction="in"/>
    </method>
    <method name="HasInhibit">
      <arg type="b" name="has_inhibit" direction="out"/>
    </method>
    <signal name="HasInhibitChanged">
      <arg type="b" name="has_inhibit"/>
    </signal>
  </interface>
</node>"#;

/// Una petición: quién (su nombre en el bus) y su número.
struct Peticion {
    galleta: u32,
    remitente: String,
    inhibidor: Inhibidor,
}

struct Estado {
    energia: std::rc::Weak<super::Interior>,
    peticiones: RefCell<Vec<Peticion>>,
    siguiente: Cell<u32>,
    bloqueada: Rc<dyn Fn() -> bool>,
    bloquear: Rc<dyn Fn()>,
}

impl Estado {
    fn inhibir(&self, remitente: Option<&str>, app: String, motivo: String) -> u32 {
        let galleta = self.siguiente.get();
        self.siguiente.set(galleta.wrapping_add(1).max(1));
        let app = if app.trim().is_empty() { "Una app".to_string() } else { nombre_bonito(&app) };
        self.peticiones.borrow_mut().push(Peticion {
            galleta,
            remitente: remitente.unwrap_or_default().to_string(),
            inhibidor: Inhibidor { app, motivo },
        });
        self.contar();
        galleta
    }

    fn soltar(&self, galleta: u32) {
        self.peticiones.borrow_mut().retain(|p| p.galleta != galleta);
        self.contar();
    }

    /// Una app se ha ido del bus: lo que hubiera pedido, fuera.
    fn se_ha_ido(&self, remitente: &str) {
        let antes = self.peticiones.borrow().len();
        self.peticiones.borrow_mut().retain(|p| p.remitente != remitente);
        if self.peticiones.borrow().len() != antes {
            self.contar();
        }
    }

    fn contar(&self) {
        let lista: Vec<Inhibidor> = self.peticiones.borrow().iter().map(|p| p.inhibidor.clone()).collect();
        if let Some(i) = self.energia.upgrade() {
            Energia { i }.poner_inhibidores_apps(lista);
        }
    }
}

pub fn ofrecer(energia: &Energia, bloqueada: Rc<dyn Fn() -> bool>, bloquear: Rc<dyn Fn()>) {
    let estado = Rc::new(Estado {
        energia: Rc::downgrade(&energia.i),
        peticiones: RefCell::new(Vec::new()),
        siguiente: Cell::new(1),
        bloqueada,
        bloquear,
    });
    for (nombre, rutas, xml, interfaz) in [
        (
            "org.freedesktop.ScreenSaver",
            &["/org/freedesktop/ScreenSaver", "/ScreenSaver"][..],
            SALVAPANTALLAS,
            "org.freedesktop.ScreenSaver",
        ),
        (
            "org.freedesktop.PowerManagement",
            &["/org/freedesktop/PowerManagement/Inhibit"][..],
            GESTION_ENERGIA,
            "org.freedesktop.PowerManagement.Inhibit",
        ),
    ] {
        let Ok(nodo) = gio::DBusNodeInfo::for_xml(xml) else { continue };
        let Some(info) = nodo.lookup_interface(interfaz) else { continue };
        let estado = estado.clone();
        let rutas: Vec<&'static str> = rutas.to_vec();
        gio::bus_own_name(
            gio::BusType::Session,
            nombre,
            gio::BusNameOwnerFlags::ALLOW_REPLACEMENT | gio::BusNameOwnerFlags::REPLACE,
            move |conexion, _| {
                for ruta in &rutas {
                    let estado = estado.clone();
                    let _ = conexion
                        .register_object(ruta, &info)
                        .method_call(move |_, remitente, _, _, metodo, parametros, invocacion| {
                            atender(&estado, remitente, metodo, &parametros, invocacion)
                        })
                        .build();
                }
                // Si una app se cierra (o se cae) sin soltar, lo soltamos nosotros
                let estado = estado.clone();
                let suscripcion = conexion.subscribe_to_signal(
                    Some("org.freedesktop.DBus"),
                    Some("org.freedesktop.DBus"),
                    Some("NameOwnerChanged"),
                    Some("/org/freedesktop/DBus"),
                    None,
                    gio::DBusSignalFlags::NONE,
                    move |senal| {
                        if let Some((nombre, _, nuevo)) = senal.parameters.get::<(String, String, String)>()
                            && nuevo.is_empty()
                            && nombre.starts_with(':')
                        {
                            estado.se_ha_ido(&nombre);
                        }
                    },
                );
                std::mem::forget(suscripcion);
            },
            |_, _| {},
            |_, nombre| eprintln!("Kaze Shell: otro programa tiene {nombre}"),
        );
    }
}

fn atender(estado: &Estado, remitente: Option<&str>, metodo: &str, parametros: &glib::Variant, invocacion: gio::DBusMethodInvocation) {
    match metodo {
        "Inhibit" => {
            let (app, motivo) = parametros.get::<(String, String)>().unwrap_or_default();
            let galleta = estado.inhibir(remitente, app, motivo);
            invocacion.return_value(Some(&(galleta,).to_variant()));
        }
        "UnInhibit" => {
            if let Some((galleta,)) = parametros.get::<(u32,)>() {
                estado.soltar(galleta);
            }
            invocacion.return_value(None);
        }
        "HasInhibit" => {
            let hay = !estado.peticiones.borrow().is_empty();
            invocacion.return_value(Some(&(hay,).to_variant()));
        }
        "GetActive" => invocacion.return_value(Some(&((estado.bloqueada)(),).to_variant())),
        "SetActive" => {
            let activar = parametros.get::<(bool,)>().map(|(a,)| a).unwrap_or(false);
            if activar {
                (estado.bloquear)();
            }
            invocacion.return_value(Some(&(activar,).to_variant()));
        }
        "Lock" => {
            (estado.bloquear)();
            invocacion.return_value(None);
        }
        "GetActiveTime" | "GetSessionIdleTime" => invocacion.return_value(Some(&(0u32,).to_variant())),
        "SimulateUserActivity" => invocacion.return_value(None),
        _ => invocacion.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", "No existe ese método"),
    }
}

/// Las apps dicen su nombre a su manera ("google-chrome", "org.videolan.VLC"…).
fn nombre_bonito(app: &str) -> String {
    let id = app.trim().trim_end_matches(".desktop");
    if let Some(info) = crate::apps::por_id(id) {
        return info.nombre;
    }
    let ultimo = id.rsplit('.').next().unwrap_or(id).replace(['-', '_'], " ");
    let mut letras = ultimo.chars();
    letras.next().map(|c| c.to_uppercase().chain(letras).collect()).unwrap_or_default()
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn nombres_de_apps() {
        assert_eq!(super::nombre_bonito("google-chrome"), "Google chrome");
        assert_eq!(super::nombre_bonito("org.videolan.VLC"), "VLC");
    }
}
