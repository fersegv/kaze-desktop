//! "No apagues la pantalla": lo piden las apps de Flatpak mientras ponen un vídeo o
//! están en una llamada. Se lo pasamos a la shell de Kaze (org.freedesktop.ScreenSaver),
//! que es quien lleva la cuenta, y lo soltamos cuando la app dice que ya no hace falta.

use std::collections::HashMap;

use gtk::{gio, glib, prelude::*};

const INTERFAZ: &str = r#"
<node>
  <interface name="org.freedesktop.impl.portal.Inhibit">
    <method name="Inhibit">
      <arg type="o" name="handle" direction="in"/>
      <arg type="s" name="app_id" direction="in"/>
      <arg type="s" name="window" direction="in"/>
      <arg type="u" name="flags" direction="in"/>
      <arg type="a{sv}" name="options" direction="in"/>
    </method>
    <method name="CreateMonitor">
      <arg type="o" name="handle" direction="in"/>
      <arg type="o" name="session_handle" direction="in"/>
      <arg type="s" name="app_id" direction="in"/>
      <arg type="s" name="window" direction="in"/>
      <arg type="u" name="response" direction="out"/>
    </method>
    <method name="QueryEndResponse">
      <arg type="o" name="session_handle" direction="in"/>
    </method>
    <property name="version" type="u" access="read"/>
  </interface>
</node>"#;

/// Suspender (4) o quedarse sin usar (8): lo que nos toca a nosotros.
const SUSPENDER_O_REPOSO: u32 = 4 | 8;

pub fn registrar(conexion: &gio::DBusConnection) {
    let Ok(nodo) = gio::DBusNodeInfo::for_xml(INTERFAZ) else { return };
    let Some(interfaz) = nodo.lookup_interface("org.freedesktop.impl.portal.Inhibit") else { return };
    let registro = conexion
        .register_object(crate::RUTA, &interfaz)
        .method_call(|conexion, _, _, _, metodo, parametros, invocacion| atender(&conexion, metodo, &parametros, invocacion))
        .property(|_, _, _, _, _| 3u32.to_variant())
        .build();
    if let Err(error) = registro {
        eprintln!("Kaze Portal: no se pudo ofrecer el portal de inhibir: {error}");
    }
}

fn atender(conexion: &gio::DBusConnection, metodo: &str, parametros: &glib::Variant, invocacion: gio::DBusMethodInvocation) {
    match metodo {
        "Inhibit" => {
            type Parametros = (glib::variant::ObjectPath, String, String, u32, HashMap<String, glib::Variant>);
            let Some((ruta, app, _, banderas, opciones)) = parametros.get::<Parametros>() else {
                invocacion.return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "Parámetros no válidos");
                return;
            };
            invocacion.return_value(None);
            if banderas & SUSPENDER_O_REPOSO == 0 {
                return;
            }
            let motivo = opciones.get("reason").and_then(|v| v.str().map(str::to_string)).unwrap_or_default();
            let app = if app.is_empty() { "Una app".to_string() } else { app };
            let conexion = conexion.clone();
            let ruta = ruta.as_str().to_string();
            glib::spawn_future_local(async move { inhibir(conexion, ruta, app, motivo).await });
        }
        "CreateMonitor" => invocacion.return_value(Some(&(2u32,).to_variant())),
        "QueryEndResponse" => invocacion.return_value(None),
        _ => invocacion.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", "No existe ese método"),
    }
}

/// Pide a la shell que no apague ni suspenda, hasta que la app cierre la petición.
async fn inhibir(conexion: gio::DBusConnection, ruta: String, app: String, motivo: String) {
    let respuesta = conexion
        .call_future(
            Some("org.freedesktop.ScreenSaver"),
            "/org/freedesktop/ScreenSaver",
            "org.freedesktop.ScreenSaver",
            "Inhibit",
            Some(&(app.as_str(), motivo.as_str()).to_variant()),
            Some(glib::VariantTy::new("(u)").unwrap()),
            gio::DBusCallFlags::NONE,
            3000,
        )
        .await;
    let Ok(respuesta) = respuesta else { return };
    let Some((galleta,)) = respuesta.get::<(u32,)>() else { return };
    let registro = std::rc::Rc::new(std::cell::Cell::new(None));
    let (para_cerrar, conexion_cerrar) = (registro.clone(), conexion.clone());
    let id = crate::registrar_peticion(&conexion, &ruta, move || {
        conexion_cerrar.call(
            Some("org.freedesktop.ScreenSaver"),
            "/org/freedesktop/ScreenSaver",
            "org.freedesktop.ScreenSaver",
            "UnInhibit",
            Some(&(galleta,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            3000,
            gio::Cancellable::NONE,
            |_| {},
        );
        if let Some(id) = para_cerrar.take() {
            let _ = conexion_cerrar.unregister_object(id);
        }
    });
    registro.set(id);
}
