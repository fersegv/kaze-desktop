//! Hablar con polkit para comprobar la contraseña de una petición de permiso.
//!
//! Quien comprueba de verdad es un programa de polkit con permisos de administrador
//! (`polkit-agent-helper-1`); la librería `libpolkit-agent-1` lo arranca y nos va
//! contando qué pregunta ("Contraseña:") y si ha salido bien. La cargamos al usarla
//! (siempre está en el sistema), así que para compilar Kaze no hace falta nada más.

use std::{
    ffi::{CString, c_char, c_int, c_void},
    sync::OnceLock,
};

use gtk::glib::{self, gobject_ffi::GObject, prelude::*, translate::FromGlibPtrFull};

unsafe extern "C" {
    fn dlopen(nombre: *const c_char, modo: c_int) -> *mut c_void;
    fn dlsym(libreria: *mut c_void, simbolo: *const c_char) -> *mut c_void;
}

const RTLD_NOW: c_int = 2;
const RTLD_GLOBAL: c_int = 0x100;

type NuevoUsuario = unsafe extern "C" fn(c_int) -> *mut GObject;
type NuevaSesion = unsafe extern "C" fn(*mut GObject, *const c_char) -> *mut GObject;
type Iniciar = unsafe extern "C" fn(*mut GObject);
type Responder = unsafe extern "C" fn(*mut GObject, *const c_char);

struct Funciones {
    nuevo_usuario: NuevoUsuario,
    nueva_sesion: NuevaSesion,
    iniciar: Iniciar,
    responder: Responder,
    cancelar: Iniciar,
}

// Son punteros a funciones de una librería que no se descarga nunca
unsafe impl Send for Funciones {}
unsafe impl Sync for Funciones {}

fn funciones() -> Option<&'static Funciones> {
    static FUNCIONES: OnceLock<Option<Funciones>> = OnceLock::new();
    FUNCIONES
        .get_or_init(|| unsafe {
            let libreria = dlopen(c"libpolkit-agent-1.so.0".as_ptr(), RTLD_NOW | RTLD_GLOBAL);
            if libreria.is_null() {
                eprintln!("Kaze Shell: no está libpolkit-agent-1; no se podrán pedir permisos");
                return None;
            }
            let buscar = |nombre: &std::ffi::CStr| {
                let f = dlsym(libreria, nombre.as_ptr());
                (!f.is_null()).then_some(f)
            };
            Some(Funciones {
                nuevo_usuario: std::mem::transmute::<*mut c_void, NuevoUsuario>(buscar(c"polkit_unix_user_new")?),
                nueva_sesion: std::mem::transmute::<*mut c_void, NuevaSesion>(buscar(c"polkit_agent_session_new")?),
                iniciar: std::mem::transmute::<*mut c_void, Iniciar>(buscar(c"polkit_agent_session_initiate")?),
                responder: std::mem::transmute::<*mut c_void, Responder>(buscar(c"polkit_agent_session_response")?),
                cancelar: std::mem::transmute::<*mut c_void, Iniciar>(buscar(c"polkit_agent_session_cancel")?),
            })
        })
        .as_ref()
}

/// ¿Se pueden comprobar contraseñas con polkit en este sistema?
pub fn disponible() -> bool {
    funciones().is_some()
}

/// Lo que va contando polkit mientras comprueba.
pub enum Paso {
    /// Pide algo (casi siempre la contraseña). `eco`: si se puede ver lo que se escribe
    Pregunta { texto: String, eco: bool },
    /// Un mensaje de error (por ejemplo, la cuenta está bloqueada)
    Error(String),
    /// Un mensaje informativo
    Info(String),
    /// Ha terminado: ¿ha dado permiso?
    Terminado(bool),
}

/// Una comprobación de contraseña para una petición (una "cookie" de polkit).
pub struct Sesion {
    objeto: glib::Object,
}

impl Sesion {
    /// Empieza a comprobar como el usuario `uid`. `al_pasar` se llama con cada paso.
    pub fn empezar(uid: u32, cookie: &str, al_pasar: impl Fn(Paso) + 'static) -> Option<Sesion> {
        let f = funciones()?;
        let cookie = CString::new(cookie).ok()?;
        let objeto = unsafe {
            let usuario = (f.nuevo_usuario)(uid as c_int);
            if usuario.is_null() {
                return None;
            }
            let usuario = glib::Object::from_glib_full(usuario);
            let sesion = (f.nueva_sesion)(usuario.as_ptr(), cookie.as_ptr());
            if sesion.is_null() {
                return None;
            }
            glib::Object::from_glib_full(sesion)
        };

        let al_pasar = std::rc::Rc::new(al_pasar);
        let aviso = al_pasar.clone();
        objeto.connect_local("request", false, move |valores| {
            let texto = valores.get(1).and_then(|v| v.get::<String>().ok()).unwrap_or_default();
            let eco = valores.get(2).and_then(|v| v.get::<bool>().ok()).unwrap_or(false);
            aviso(Paso::Pregunta { texto, eco });
            None
        });
        let aviso = al_pasar.clone();
        objeto.connect_local("show-error", false, move |valores| {
            let texto = valores.get(1).and_then(|v| v.get::<String>().ok()).unwrap_or_default();
            aviso(Paso::Error(texto));
            None
        });
        let aviso = al_pasar.clone();
        objeto.connect_local("show-info", false, move |valores| {
            let texto = valores.get(1).and_then(|v| v.get::<String>().ok()).unwrap_or_default();
            aviso(Paso::Info(texto));
            None
        });
        objeto.connect_local("completed", false, move |valores| {
            let concedido = valores.get(1).and_then(|v| v.get::<bool>().ok()).unwrap_or(false);
            al_pasar(Paso::Terminado(concedido));
            None
        });
        unsafe { (f.iniciar)(objeto.as_ptr()) };
        Some(Sesion { objeto })
    }

    /// Contesta a la pregunta (la contraseña).
    pub fn responder(&self, texto: &str) {
        let (Some(f), Ok(texto)) = (funciones(), CString::new(texto)) else { return };
        unsafe { (f.responder)(self.objeto.as_ptr(), texto.as_ptr()) };
    }

    pub fn cancelar(&self) {
        if let Some(f) = funciones() {
            unsafe { (f.cancelar)(self.objeto.as_ptr()) };
        }
    }
}
