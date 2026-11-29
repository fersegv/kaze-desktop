//! El servicio de notificaciones del escritorio (org.freedesktop.Notifications):
//! el "idioma" estándar con el que las apps de Linux (Discord, Steam, Chrome,
//! Firefox, Thunderbird, notify-send…) piden enseñar un aviso.

use std::collections::HashMap;

use gtk::{gdk, gio, glib, prelude::*};

use super::{Accion, Avisos, Datos, Origen};

const NOMBRE: &str = "org.freedesktop.Notifications";
const RUTA: &str = "/org/freedesktop/Notifications";

const INTERFAZ: &str = r#"
<node>
  <interface name="org.freedesktop.Notifications">
    <method name="GetCapabilities">
      <arg type="as" name="capabilities" direction="out"/>
    </method>
    <method name="Notify">
      <arg type="s" name="app_name" direction="in"/>
      <arg type="u" name="replaces_id" direction="in"/>
      <arg type="s" name="app_icon" direction="in"/>
      <arg type="s" name="summary" direction="in"/>
      <arg type="s" name="body" direction="in"/>
      <arg type="as" name="actions" direction="in"/>
      <arg type="a{sv}" name="hints" direction="in"/>
      <arg type="i" name="expire_timeout" direction="in"/>
      <arg type="u" name="id" direction="out"/>
    </method>
    <method name="CloseNotification">
      <arg type="u" name="id" direction="in"/>
    </method>
    <method name="GetServerInformation">
      <arg type="s" name="name" direction="out"/>
      <arg type="s" name="vendor" direction="out"/>
      <arg type="s" name="version" direction="out"/>
      <arg type="s" name="spec_version" direction="out"/>
    </method>
    <signal name="NotificationClosed">
      <arg type="u" name="id"/>
      <arg type="u" name="reason"/>
    </signal>
    <signal name="ActionInvoked">
      <arg type="u" name="id"/>
      <arg type="s" name="action_key"/>
    </signal>
    <signal name="ActivationToken">
      <arg type="u" name="id"/>
      <arg type="s" name="activation_token"/>
    </signal>
  </interface>
</node>"#;

/// Se queda con el nombre en el bus de la sesión y atiende a las apps.
pub fn iniciar(avisos: &Avisos) {
    let Ok(nodo) = gio::DBusNodeInfo::for_xml(INTERFAZ) else { return };
    let Some(interfaz) = nodo.lookup_interface(NOMBRE) else { return };
    let para_bus = avisos.clone();
    gio::bus_own_name(
        gio::BusType::Session,
        NOMBRE,
        // Si había otro (el de otro escritorio), le pedimos el sitio
        gio::BusNameOwnerFlags::ALLOW_REPLACEMENT | gio::BusNameOwnerFlags::REPLACE,
        move |conexion, _| {
            let avisos = para_bus.clone();
            let registro = conexion
                .register_object(RUTA, &interfaz)
                .method_call(move |_, remitente, _, _, metodo, parametros, invocacion| {
                    atender(&avisos, remitente, metodo, &parametros, invocacion);
                })
                .build();
            match registro {
                Ok(_) => para_bus.poner_conexion(conexion),
                Err(error) => eprintln!("Kaze: no se pudo ofrecer el servicio de notificaciones: {error}"),
            }
        },
        |_, _| {},
        |_, _| eprintln!("Kaze: otro programa se ha quedado con las notificaciones"),
    );
}

fn atender(avisos: &Avisos, remitente: Option<&str>, metodo: &str, parametros: &glib::Variant, invocacion: gio::DBusMethodInvocation) {
    match metodo {
        "GetCapabilities" => {
            let capacidades: Vec<String> = ["actions", "body", "body-markup", "body-hyperlinks", "icon-static", "persistence"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            invocacion.return_value(Some(&(capacidades,).to_variant()));
        }
        "GetServerInformation" => {
            invocacion.return_value(Some(&("Kaze", "Kaze OS", env!("CARGO_PKG_VERSION"), "1.2").to_variant()));
        }
        "CloseNotification" => {
            if let Some((id,)) = parametros.get::<(u32,)>() {
                avisos.cerrar(id, 3);
            }
            invocacion.return_value(None);
        }
        "Notify" => {
            type Notify = (String, u32, String, String, String, Vec<String>, HashMap<String, glib::Variant>, i32);
            let Some((app, reemplaza, icono, titulo, cuerpo, acciones, pistas, caduca)) = parametros.get::<Notify>() else {
                invocacion.return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "Parámetros no válidos");
                return;
            };
            let datos = datos_de(app, icono, titulo, cuerpo, acciones, &pistas, caduca, remitente);
            let id = avisos.publicar(datos, reemplaza);
            invocacion.return_value(Some(&(id,).to_variant()));
        }
        _ => invocacion.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", "No existe ese método"),
    }
}

#[allow(clippy::too_many_arguments)]
fn datos_de(
    app: String,
    icono: String,
    titulo: String,
    cuerpo: String,
    acciones: Vec<String>,
    pistas: &HashMap<String, glib::Variant>,
    caduca: i32,
    remitente: Option<&str>,
) -> Datos {
    let pista_texto = |clave: &str| pistas.get(clave).and_then(|v| v.str().map(str::to_string));
    let pista_bool = |clave: &str| pistas.get(clave).and_then(|v| v.get::<bool>()).unwrap_or(false);
    let entrada = pista_texto("desktop-entry").filter(|e| !e.is_empty());
    let info_app = entrada.as_deref().and_then(crate::apps::por_id);
    let nombre_app = info_app
        .as_ref()
        .map(|i| i.nombre.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| if app.is_empty() { "Notificación".into() } else { app.clone() });
    let clave = entrada.clone().unwrap_or_else(|| app.to_lowercase());

    // El icono de la app: el que manda, o el de su .desktop
    let icono_app: Option<gio::Icon> = icono_de_texto(&icono).or_else(|| info_app.as_ref().and_then(|i| icono_de_texto(&i.icono)));
    // Una imagen grande (la foto de quien te escribe, una carátula…)
    let imagen = ["image-data", "image_data", "icon_data"]
        .iter()
        .find_map(|clave| pistas.get(*clave).and_then(textura_de_datos))
        .or_else(|| {
            ["image-path", "image_path"]
                .iter()
                .find_map(|clave| pista_texto(clave))
                .and_then(|ruta| textura_de_ruta(&ruta))
        });

    // Las acciones vienen en parejas: clave, texto
    let mut lista = Vec::new();
    let mut por_defecto = false;
    for par in acciones.chunks(2) {
        let [clave, texto] = par else { continue };
        if clave == "default" {
            por_defecto = true;
        } else {
            lista.push(Accion { clave: clave.clone(), texto: texto.clone() });
        }
    }
    Datos {
        app: nombre_app,
        clave_app: clave,
        icono: icono_app,
        icono_kaze: None,
        titulo,
        cuerpo: limpiar_marcado(&cuerpo),
        imagen,
        imagen_grande: false,
        acciones: lista,
        por_defecto,
        urgencia: pistas.get("urgency").and_then(|v| v.get::<u8>()).unwrap_or(1),
        caduca,
        transitorio: pista_bool("transient"),
        residente: pista_bool("resident"),
        origen: Origen::Bus { remitente: remitente.map(str::to_string) },
    }
}

/// Un icono que llega como texto: un nombre del tema, una ruta o una dirección file://.
pub fn icono_de_texto(texto: &str) -> Option<gio::Icon> {
    let texto = texto.trim();
    if texto.is_empty() {
        return None;
    }
    if texto.starts_with('/') || texto.starts_with("file://") {
        let archivo = if texto.starts_with('/') { gio::File::for_path(texto) } else { gio::File::for_uri(texto) };
        return Some(gio::FileIcon::new(&archivo).upcast());
    }
    Some(gio::ThemedIcon::new(texto).upcast())
}

fn textura_de_ruta(ruta: &str) -> Option<gdk::Texture> {
    let archivo = if ruta.starts_with("file://") { gio::File::for_uri(ruta) } else { gio::File::for_path(ruta) };
    gdk::Texture::from_file(&archivo).ok()
}

/// La imagen en crudo que mandan algunas apps: (ancho, alto, bytes por fila, con
/// transparencia, bits, canales, píxeles).
fn textura_de_datos(valor: &glib::Variant) -> Option<gdk::Texture> {
    let (ancho, alto, fila, alfa, bits, canales, pixeles) = valor.get::<(i32, i32, i32, bool, i32, i32, Vec<u8>)>()?;
    if ancho <= 0 || alto <= 0 || bits != 8 || !(3..=4).contains(&canales) || pixeles.len() < (fila * (alto - 1) + ancho * canales) as usize {
        return None;
    }
    let formato = if alfa && canales == 4 { gdk::MemoryFormat::R8g8b8a8 } else { gdk::MemoryFormat::R8g8b8 };
    let bytes = glib::Bytes::from_owned(pixeles);
    Some(gdk::MemoryTexture::new(ancho, alto, formato, &bytes, fila as usize).upcast())
}

/// El texto de las notificaciones puede llevar algo de formato (negrita, cursiva,
/// enlaces). Dejamos solo eso y, si no es válido, lo enseñamos como texto normal.
pub fn limpiar_marcado(texto: &str) -> String {
    // Fuera imágenes y lo que no entiende GTK
    let mut limpio = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(inicio) = resto.find('<') {
        limpio.push_str(&resto[..inicio]);
        let Some(fin) = resto[inicio..].find('>') else {
            limpio.push_str(&resto[inicio..]);
            resto = "";
            break;
        };
        let etiqueta = &resto[inicio..inicio + fin + 1];
        let nombre = etiqueta
            .trim_start_matches("</")
            .trim_start_matches('<')
            .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .next()
            .unwrap_or("")
            .to_lowercase();
        if matches!(nombre.as_str(), "b" | "i" | "u" | "a") {
            limpio.push_str(etiqueta);
        }
        resto = &resto[inicio + fin + 1..];
    }
    limpio.push_str(resto);
    // Pango no conoce los enlaces (son cosa de GTK): se comprueba el resto
    if gtk::pango::parse_markup(&sin_enlaces(&limpio), '\0').is_ok() {
        limpio
    } else {
        glib::markup_escape_text(texto).to_string()
    }
}

/// El texto sin las etiquetas de enlace (<a …> y </a>), dejando lo de dentro.
fn sin_enlaces(texto: &str) -> String {
    let mut fuera = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(inicio) = ["<a ", "<a>", "</a>"].iter().filter_map(|e| resto.find(e)).min() {
        fuera.push_str(&resto[..inicio]);
        let fin = resto[inicio..].find('>').map(|f| inicio + f + 1).unwrap_or(resto.len());
        resto = &resto[fin..];
    }
    fuera.push_str(resto);
    fuera
}

/// Manda una señal a la app que pidió la notificación (o a todas si no se sabe cuál).
pub fn emitir(conexion: &gio::DBusConnection, destino: Option<&str>, senal: &str, parametros: glib::Variant) {
    let _ = conexion.emit_signal(destino, RUTA, NOMBRE, senal, Some(&parametros));
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn marcado() {
        assert_eq!(limpiar_marcado("Hola <b>Fer</b>"), "Hola <b>Fer</b>");
        assert_eq!(limpiar_marcado("foto <img src=\"x.png\"/> aquí"), "foto  aquí");
        assert_eq!(limpiar_marcado("Tom & Jerry"), "Tom &amp; Jerry");
        assert_eq!(limpiar_marcado("<a href=\"https://kaze.os\">web</a>"), "<a href=\"https://kaze.os\">web</a>");
        let dos = "<a href=\"a\">1</a> y <a href=\"b\">2</a>";
        assert_eq!(limpiar_marcado(dos), dos);
    }
}
