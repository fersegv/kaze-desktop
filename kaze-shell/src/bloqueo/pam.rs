//! Comprobar tu contraseña con PAM (lo mismo que usa la pantalla de inicio de sesión).
//!
//! La librería de PAM se carga al usarla (`libpam.so.0`, que siempre está en el
//! sistema), así que para compilar Kaze no hace falta instalar nada más.
//! Se usa el servicio `kaze` si existe en /etc/pam.d (Kaze OS lo trae); si no, `login`.

use std::ffi::{CStr, CString, c_char, c_int, c_void};

const PAM_SUCCESS: c_int = 0;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;
const PAM_REFRESH_CRED: c_int = 0x0010;

#[repr(C)]
struct Mensaje {
    estilo: c_int,
    texto: *const c_char,
}

#[repr(C)]
struct Respuesta {
    texto: *mut c_char,
    codigo: c_int,
}

type FuncionConversacion =
    unsafe extern "C" fn(c_int, *mut *const Mensaje, *mut *mut Respuesta, *mut c_void) -> c_int;

#[repr(C)]
struct Conversacion {
    funcion: Option<FuncionConversacion>,
    datos: *mut c_void,
}

type PamStart = unsafe extern "C" fn(*const c_char, *const c_char, *const Conversacion, *mut *mut c_void) -> c_int;
type PamConFlags = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;

unsafe extern "C" {
    fn dlopen(nombre: *const c_char, modo: c_int) -> *mut c_void;
    fn dlsym(libreria: *mut c_void, simbolo: *const c_char) -> *mut c_void;
    fn calloc(cuantos: usize, tamano: usize) -> *mut c_void;
    fn strdup(texto: *const c_char) -> *mut c_char;
}

const RTLD_NOW: c_int = 2;

/// Por qué no se ha podido entrar.
#[derive(Debug, PartialEq)]
pub enum Fallo {
    /// La contraseña no es correcta
    Incorrecta,
    /// No se ha podido preguntar a PAM (no está la librería, servicio roto…)
    SinPam(String),
}

/// PAM le pregunta cosas al programa; a todo lo que sea "dime la contraseña" le
/// contestamos con la que ha escrito el usuario.
unsafe extern "C" fn conversar(
    cuantos: c_int,
    mensajes: *mut *const Mensaje,
    respuestas: *mut *mut Respuesta,
    datos: *mut c_void,
) -> c_int {
    unsafe {
        if cuantos <= 0 || mensajes.is_null() || respuestas.is_null() {
            return 19; // PAM_CONV_ERR
        }
        let lista = calloc(cuantos as usize, std::mem::size_of::<Respuesta>()) as *mut Respuesta;
        if lista.is_null() {
            return 5; // PAM_BUF_ERR
        }
        let clave = datos as *const c_char;
        for n in 0..cuantos as usize {
            // Linux-PAM pasa los mensajes como un array (no como array de punteros)
            let mensaje = &*(*mensajes).add(n);
            let respuesta = &mut *lista.add(n);
            if mensaje.estilo == PAM_PROMPT_ECHO_OFF || mensaje.estilo == PAM_PROMPT_ECHO_ON {
                respuesta.texto = strdup(clave);
            }
        }
        *respuestas = lista;
        PAM_SUCCESS
    }
}

/// El servicio de PAM a usar.
fn servicio() -> &'static str {
    if std::path::Path::new("/etc/pam.d/kaze").exists() || std::path::Path::new("/usr/lib/pam.d/kaze").exists() {
        "kaze"
    } else {
        "login"
    }
}

/// ¿Es esta la contraseña de `usuario`? Puede tardar (tras un fallo, PAM espera
/// unos segundos a propósito): llámalo fuera del hilo de la interfaz.
pub fn comprobar(usuario: &str, clave: &str) -> Result<(), Fallo> {
    unsafe {
        let libreria = dlopen(c"libpam.so.0".as_ptr(), RTLD_NOW);
        if libreria.is_null() {
            return Err(Fallo::SinPam("no se encuentra libpam.so.0".into()));
        }
        let simbolo = |nombre: &CStr| dlsym(libreria, nombre.as_ptr());
        let (inicio, autenticar, credenciales, fin) = (
            simbolo(c"pam_start"),
            simbolo(c"pam_authenticate"),
            simbolo(c"pam_setcred"),
            simbolo(c"pam_end"),
        );
        if inicio.is_null() || autenticar.is_null() || fin.is_null() {
            return Err(Fallo::SinPam("libpam no tiene lo que esperábamos".into()));
        }
        let inicio: PamStart = std::mem::transmute(inicio);
        let autenticar: PamConFlags = std::mem::transmute(autenticar);
        let fin: PamConFlags = std::mem::transmute(fin);

        let (Ok(servicio), Ok(usuario), Ok(clave)) = (CString::new(servicio()), CString::new(usuario), CString::new(clave))
        else {
            return Err(Fallo::Incorrecta);
        };
        let conversacion = Conversacion {
            funcion: Some(conversar),
            datos: clave.as_ptr() as *mut c_void,
        };
        let mut sesion: *mut c_void = std::ptr::null_mut();
        let codigo = inicio(servicio.as_ptr(), usuario.as_ptr(), &conversacion, &mut sesion);
        if codigo != PAM_SUCCESS || sesion.is_null() {
            return Err(Fallo::SinPam(format!("pam_start ha fallado ({codigo})")));
        }
        let codigo = autenticar(sesion, 0);
        if codigo == PAM_SUCCESS && !credenciales.is_null() {
            // Renueva las credenciales (Kerberos y compañía); si no hay, no pasa nada
            let credenciales: PamConFlags = std::mem::transmute(credenciales);
            credenciales(sesion, PAM_REFRESH_CRED);
        }
        fin(sesion, codigo);
        if codigo == PAM_SUCCESS { Ok(()) } else { Err(Fallo::Incorrecta) }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Con un usuario de prueba: KAZE_PRUEBA_PAM="usuario:contraseña" cargo test -- --ignored
    #[test]
    #[ignore]
    fn comprueba_de_verdad() {
        let datos = std::env::var("KAZE_PRUEBA_PAM").expect("KAZE_PRUEBA_PAM=usuario:contraseña");
        let (usuario, clave) = datos.split_once(':').unwrap();
        assert_eq!(comprobar(usuario, clave), Ok(()));
        assert_eq!(comprobar(usuario, "esta no es"), Err(Fallo::Incorrecta));
    }
}
