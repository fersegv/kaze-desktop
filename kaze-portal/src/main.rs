//! Kaze Portal: lo que Kaze ofrece a las apps a través de los "portales" de Linux.
//!
//! Las apps de Flatpak (Chrome, Discord, Spotify, LibreOffice…) viven en una caja y no
//! pueden ver tus archivos ni tu escritorio directamente: se lo piden a
//! xdg-desktop-portal, que a su vez le pide a cada escritorio que lo haga. Kaze se
//! encarga de:
//!
//! - **Elegir archivos** (Abrir, Guardar como…): con nuestra ventana, en castellano y
//!   con el aspecto de Kaze. Solo lo que elijas queda al alcance de la app.
//! - **Ajustes**: modo claro u oscuro y color de énfasis, para que las apps los sigan.
//! - **No apagar la pantalla**: cuando una app lo pide (un vídeo, una llamada).
//! - **Compartir la pantalla**: la pregunta de si se comparte y cuál (`compartir.rs`).
//!
//! Lo demás (abrir con…, imprimir…) lo hace el portal de GTK (ver
//! `sistema/usr/share/xdg-desktop-portal/kaze-portals.conf`). D-Bus arranca este
//! programa solo cuando una app lo necesita.

mod ajustes;
mod compartir;
mod inhibir;
mod selector;

use gtk::{gio, glib};

const NOMBRE: &str = "org.freedesktop.impl.portal.desktop.kaze";
pub const RUTA: &str = "/org/freedesktop/portal/desktop";
const ESTILO: &str = include_str!("estilo.css");

fn main() -> glib::ExitCode {
    // Nosotros SOMOS el portal: si GTK le preguntara al portal (por el tema, por
    // ejemplo) al arrancar, se esperarían el uno al otro y no arrancaría ninguno
    let depuracion = std::env::var("GDK_DEBUG").map(|d| format!("{d},no-portals")).unwrap_or_else(|_| "no-portals".into());
    unsafe {
        std::env::set_var("GDK_DEBUG", depuracion);
        std::env::set_var("GTK_USE_PORTAL", "0");
    }
    // Sin GtkApplication: al arrancar, intentaría hablar con el propio portal (para
    // "no suspender") y nos quedaríamos esperándonos a nosotros mismos
    glib::set_prgname(Some("os.kaze.Portal"));
    if gtk::init().is_err() {
        eprintln!("Kaze Portal: no hay pantalla (¿falta WAYLAND_DISPLAY?)");
        return glib::ExitCode::FAILURE;
    }
    kaze_ui::tema::iniciar(ESTILO);
    kaze_ui::sistema::anadir_iconos_del_sistema();
    // "¿Compartir la pantalla?": se contesta y se acaba (no es el servicio)
    if std::env::args().any(|argumento| argumento == "--compartir-pantalla") {
        return compartir::preguntar();
    }
    ofrecer();
    // D-Bus nos ha arrancado para atender: seguimos en marcha aunque no haya ventanas
    glib::MainLoop::new(None, false).run();
    glib::ExitCode::SUCCESS
}

/// Se queda con el nombre del portal de Kaze en el bus y atiende a xdg-desktop-portal.
fn ofrecer() {
    gio::bus_own_name(
        gio::BusType::Session,
        NOMBRE,
        gio::BusNameOwnerFlags::ALLOW_REPLACEMENT | gio::BusNameOwnerFlags::REPLACE,
        move |conexion, _| {
            selector::registrar(&conexion);
            ajustes::registrar(&conexion);
            inhibir::registrar(&conexion);
            println!("Kaze Portal: en marcha");
        },
        |_, _| {},
        |_, _| {
            eprintln!("Kaze Portal: otro programa tiene el nombre del portal de Kaze; me cierro");
            std::process::exit(0);
        },
    );
}

/// Registra un objeto "Request" en la ruta que nos da el portal: si la app se
/// cancela o se cierra, nos lo dice llamando a su Close.
pub fn registrar_peticion(conexion: &gio::DBusConnection, ruta: &str, al_cerrar: impl Fn() + 'static) -> Option<gio::RegistrationId> {
    const PETICION: &str = r#"
<node>
  <interface name="org.freedesktop.impl.portal.Request">
    <method name="Close"/>
  </interface>
</node>"#;
    let nodo = gio::DBusNodeInfo::for_xml(PETICION).ok()?;
    let interfaz = nodo.lookup_interface("org.freedesktop.impl.portal.Request")?;
    conexion
        .register_object(ruta, &interfaz)
        .method_call(move |_, _, _, _, metodo, _, invocacion| {
            if metodo == "Close" {
                al_cerrar();
            }
            invocacion.return_value(None);
        })
        .build()
        .ok()
}

/// Una ruta de archivo que llega como bytes terminados en 0 (tipo `ay`).
pub fn ruta_de_bytes(bytes: &[u8]) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let sin_cero = bytes.split(|b| *b == 0).next()?;
    (!sin_cero.is_empty()).then(|| std::path::PathBuf::from(std::ffi::OsStr::from_bytes(sin_cero)))
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn rutas_en_bytes() {
        assert_eq!(super::ruta_de_bytes(b"/home/fer/Descargas\0"), Some("/home/fer/Descargas".into()));
        assert_eq!(super::ruta_de_bytes(b"\0"), None);
        assert_eq!(super::ruta_de_bytes(b""), None);
    }
}
