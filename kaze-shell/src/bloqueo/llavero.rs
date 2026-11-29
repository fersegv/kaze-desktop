//! El llavero de contraseñas (gnome-keyring): ahí guardan Chrome, Discord, Steam…
//! tus sesiones y contraseñas, cifradas con la contraseña de tu usuario.
//!
//! Normalmente se abre solo al iniciar sesión (la pantalla de inicio se la pasa).
//! Si no ha sido así (por ejemplo, con inicio de sesión automático), al desbloquear
//! la pantalla con tu contraseña aprovechamos para abrirlo, y así ninguna app te la
//! vuelve a pedir. Si aún no existe, se crea con esa misma contraseña.

use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    time::Duration,
};

use gtk::{gio, glib, prelude::*};

const SECRETOS: &str = "org.freedesktop.secrets";
const COLECCION: &str = "/org/freedesktop/secrets/aliases/default";

/// Después de una contraseña correcta: si el llavero está cerrado, se abre con ella.
pub fn abrir_si_hace_falta(clave: String) {
    // Solo si el llavero es gnome-keyring (el de Kaze OS) y está en marcha
    if std::env::var_os("GNOME_KEYRING_CONTROL").is_none() {
        return;
    }
    glib::spawn_future_local(async move {
        if !cerrado().await {
            return;
        }
        let abierto = gio::spawn_blocking(move || abrir(&clave)).await.unwrap_or(false);
        if abierto {
            println!("Kaze Shell: llavero de contraseñas abierto");
        }
    });
}

/// ¿Está cerrado (o aún no existe) el llavero principal?
async fn cerrado() -> bool {
    let Ok(conexion) = gio::bus_get_future(gio::BusType::Session).await else { return false };
    let respuesta = conexion
        .call_future(
            Some(SECRETOS),
            COLECCION,
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&("org.freedesktop.Secret.Collection", "Locked").to_variant()),
            None,
            // Si no hay llavero en marcha, no lo arrancamos solo para esto
            gio::DBusCallFlags::NO_AUTO_START,
            3000,
        )
        .await;
    match respuesta {
        Ok(valor) => valor.child_value(0).as_variant().and_then(|v| v.get::<bool>()).unwrap_or(false),
        // No existe aún (se creará con tu contraseña), salvo que no haya llavero en marcha
        Err(error) => {
            let texto = error.to_string();
            !texto.contains("ServiceUnknown") && !texto.contains("NameHasNoOwner") && !texto.contains("Timeout")
        }
    }
}

/// Le pasa la contraseña al gnome-keyring que ya está en marcha (por su enchufe de
/// control, igual que hace el inicio de sesión) para que abra o cree el llavero.
fn abrir(clave: &str) -> bool {
    let Some(control) = std::env::var_os("GNOME_KEYRING_CONTROL") else { return false };
    let ruta = std::path::Path::new(&control).join("control");
    let Ok(mut enchufe) = UnixStream::connect(&ruta) else { return false };
    let _ = enchufe.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = enchufe.set_write_timeout(Some(Duration::from_secs(5)));
    // Primero un byte a 0 (así comprueba que somos tu usuario); luego el mensaje
    if enchufe.write_all(&[0]).is_err() || enchufe.write_all(&mensaje_abrir(clave)).is_err() {
        return false;
    }
    let mut respuesta = [0u8; 8];
    if enchufe.read_exact(&mut respuesta).is_err() {
        return false;
    }
    // [longitud][resultado]; 0 = bien
    u32::from_be_bytes([respuesta[4], respuesta[5], respuesta[6], respuesta[7]]) == 0
}

/// El mensaje "abre el llavero con esta contraseña": [longitud][operación 1][texto].
fn mensaje_abrir(clave: &str) -> Vec<u8> {
    const ABRIR: u32 = 1;
    let mut mensaje = Vec::with_capacity(12 + clave.len());
    mensaje.extend_from_slice(&0u32.to_be_bytes());
    mensaje.extend_from_slice(&ABRIR.to_be_bytes());
    mensaje.extend_from_slice(&(clave.len() as u32).to_be_bytes());
    mensaje.extend_from_slice(clave.as_bytes());
    let largo = (mensaje.len() as u32).to_be_bytes();
    mensaje[..4].copy_from_slice(&largo);
    mensaje
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn mensaje_de_control() {
        assert_eq!(super::mensaje_abrir("ab"), vec![0, 0, 0, 14, 0, 0, 0, 1, 0, 0, 0, 2, b'a', b'b']);
    }
}
