//! Ajustes que leen las apps: modo claro u oscuro y color de énfasis
//! (`org.freedesktop.appearance`). Con esto Chrome, Firefox, las apps de GNOME y
//! las de Flatpak se ponen oscuras o claras a la vez que Kaze.

use std::collections::HashMap;

use gtk::{gio, glib, prelude::*};
use kaze_ipc::{Apariencia, Tema};

const INTERFAZ: &str = r#"
<node>
  <interface name="org.freedesktop.impl.portal.Settings">
    <method name="ReadAll">
      <arg type="as" name="namespaces" direction="in"/>
      <arg type="a{sa{sv}}" name="value" direction="out"/>
    </method>
    <method name="Read">
      <arg type="s" name="namespace" direction="in"/>
      <arg type="s" name="key" direction="in"/>
      <arg type="v" name="value" direction="out"/>
    </method>
    <signal name="SettingChanged">
      <arg type="s" name="namespace"/>
      <arg type="s" name="key"/>
      <arg type="v" name="value"/>
    </signal>
    <property name="version" type="u" access="read"/>
  </interface>
</node>"#;

const APARIENCIA: &str = "org.freedesktop.appearance";

pub fn registrar(conexion: &gio::DBusConnection) {
    let Ok(nodo) = gio::DBusNodeInfo::for_xml(INTERFAZ) else { return };
    let Some(interfaz) = nodo.lookup_interface("org.freedesktop.impl.portal.Settings") else { return };
    let registro = conexion
        .register_object(crate::RUTA, &interfaz)
        .method_call(|_, _, _, _, metodo, parametros, invocacion| atender(metodo, &parametros, invocacion))
        .property(|_, _, _, _, _| 2u32.to_variant())
        .build();
    if let Err(error) = registro {
        eprintln!("Kaze Portal: no se pudieron ofrecer los ajustes: {error}");
        return;
    }
    // Cuando cambias el tema o el color en Configuración, se lo contamos a las apps
    let conexion = conexion.clone();
    let antes = std::cell::RefCell::new(valores(&kaze_ui::tema::apariencia_actual()));
    kaze_ui::tema::al_cambiar_apariencia(move |apariencia| {
        let ahora = valores(apariencia);
        for (clave, valor) in &ahora {
            if antes.borrow().get(clave).map(|v| v.to_string()) != Some(valor.to_string()) {
                let _ = conexion.emit_signal(
                    None,
                    crate::RUTA,
                    "org.freedesktop.impl.portal.Settings",
                    "SettingChanged",
                    Some(&(APARIENCIA, clave.as_str(), valor.to_variant()).to_variant()),
                );
            }
        }
        antes.replace(ahora);
    });
}

fn atender(metodo: &str, parametros: &glib::Variant, invocacion: gio::DBusMethodInvocation) {
    let apariencia = kaze_ui::tema::apariencia_actual();
    match metodo {
        "ReadAll" => {
            let espacios = parametros.get::<(Vec<String>,)>().map(|(e,)| e).unwrap_or_default();
            let mut todo: HashMap<String, HashMap<String, glib::Variant>> = HashMap::new();
            if espacios.is_empty() || espacios.iter().any(|e| coincide(e, APARIENCIA)) {
                todo.insert(APARIENCIA.into(), valores(&apariencia));
            }
            invocacion.return_value(Some(&(todo,).to_variant()));
        }
        "Read" => {
            let Some((espacio, clave)) = parametros.get::<(String, String)>() else {
                invocacion.return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "Parámetros no válidos");
                return;
            };
            match (espacio == APARIENCIA).then(|| valores(&apariencia).remove(&clave)).flatten() {
                Some(valor) => invocacion.return_value(Some(&(valor.to_variant(),).to_variant())),
                None => invocacion.return_dbus_error("org.freedesktop.portal.Error.NotFound", "Ese ajuste no existe"),
            }
        }
        _ => invocacion.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", "No existe ese método"),
    }
}

/// Los valores de org.freedesktop.appearance según la apariencia de Kaze.
fn valores(apariencia: &Apariencia) -> HashMap<String, glib::Variant> {
    // 1 = prefiere oscuro, 2 = prefiere claro
    let esquema: u32 = if apariencia.tema == Tema::Oscuro { 1 } else { 2 };
    let (r, g, b) = apariencia.acento.rgb(apariencia.tema);
    let color = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    HashMap::from([
        ("color-scheme".to_string(), esquema.to_variant()),
        ("accent-color".to_string(), color.to_variant()),
        ("contrast".to_string(), 0u32.to_variant()),
    ])
}

/// Los espacios se pueden pedir con comodín al final ("org.freedesktop.*").
fn coincide(patron: &str, espacio: &str) -> bool {
    match patron.strip_suffix('*') {
        Some(prefijo) => espacio.starts_with(prefijo),
        None => patron == espacio,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn comodines_y_valores() {
        assert!(coincide("org.freedesktop.*", APARIENCIA));
        assert!(coincide(APARIENCIA, APARIENCIA));
        assert!(!coincide("org.gnome.*", APARIENCIA));
        let mut apariencia = Apariencia { tema: Tema::Oscuro, ..Default::default() };
        assert_eq!(valores(&apariencia)["color-scheme"].get::<u32>(), Some(1));
        apariencia.tema = Tema::Claro;
        assert_eq!(valores(&apariencia)["color-scheme"].get::<u32>(), Some(2));
    }
}
