//! Pedir permiso de administrador (el "agente de polkit"), como el aviso de Windows
//! "¿Quieres permitir que esta app haga cambios en el dispositivo?".
//!
//! Cuando una app necesita hacer algo del sistema (instalar un programa desde la
//! tienda, montar un disco interno, cambiar la hora, `pkexec`…), polkit le pregunta
//! al escritorio. Kaze oscurece la pantalla y enseña qué se pide, quién lo pide y
//! la contraseña. Si es correcta, polkit da el permiso.
//!
//! Solo atendemos a polkit de verdad (el que tiene el nombre en el bus del sistema):
//! nadie más puede abrir esta ventana para pedirte la contraseña.

mod polkit;

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    rc::Rc,
    time::Duration,
};

use gtk::{gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

const POLKIT: &str = "org.freedesktop.PolicyKit1";
const AUTORIDAD_RUTA: &str = "/org/freedesktop/PolicyKit1/Authority";
const AUTORIDAD: &str = "org.freedesktop.PolicyKit1.Authority";
const RUTA_AGENTE: &str = "/os/kaze/AgentePolkit";
const AGENTE: &str = "org.freedesktop.PolicyKit1.AuthenticationAgent";
const CANCELADO: &str = "org.freedesktop.PolicyKit1.Error.Cancelled";

const INTERFAZ: &str = r#"
<node>
  <interface name="org.freedesktop.PolicyKit1.AuthenticationAgent">
    <method name="BeginAuthentication">
      <arg type="s" name="action_id" direction="in"/>
      <arg type="s" name="message" direction="in"/>
      <arg type="s" name="icon_name" direction="in"/>
      <arg type="a{ss}" name="details" direction="in"/>
      <arg type="s" name="cookie" direction="in"/>
      <arg type="a(sa{sv})" name="identities" direction="in"/>
    </method>
    <method name="CancelAuthentication">
      <arg type="s" name="cookie" direction="in"/>
    </method>
  </interface>
</node>"#;

unsafe extern "C" {
    fn getuid() -> u32;
}

/// Un usuario que puede dar el permiso (tú, o un administrador).
#[derive(Clone, Debug, PartialEq)]
struct Usuario {
    uid: u32,
    nombre: String,
    /// El nombre completo, si lo hay
    completo: String,
}

/// Una petición de polkit esperando respuesta.
struct Peticion {
    cookie: String,
    mensaje: String,
    accion: String,
    detalles: HashMap<String, String>,
    usuarios: Vec<Usuario>,
    invocacion: gio::DBusMethodInvocation,
}

/// La que se está enseñando ahora.
struct Actual {
    peticion: Peticion,
    usuario: Usuario,
    sesion: Option<polkit::Sesion>,
    /// polkit ya ha preguntado la contraseña y espera la respuesta
    esperando: bool,
    /// Ya se ha mandado una contraseña (si sale mal, es que no era correcta)
    enviada: bool,
    /// Escrita antes de que polkit la pidiera: se manda en cuanto la pida
    pendiente: Option<String>,
}

#[derive(Clone)]
pub struct Permisos {
    i: Rc<Interior>,
}

struct Interior {
    ventana: gtk::ApplicationWindow,
    tarjeta: gtk::Box,
    mensaje: gtk::Label,
    quien: gtk::Label,
    avatar: gtk::Overlay,
    nombre: gtk::Label,
    usuarios: gtk::DropDown,
    clave: gtk::PasswordEntry,
    aviso: gtk::Label,
    mayusculas: gtk::Label,
    girando: gtk::Spinner,
    detalles: gtk::Label,
    autorizar: gtk::Button,
    cola: RefCell<VecDeque<Peticion>>,
    actual: RefCell<Option<Actual>>,
    /// El nombre único de polkit en el bus (solo aceptamos peticiones suyas)
    polkitd: RefCell<Option<String>>,
    /// Para no pintar el desplegable mientras lo rellenamos
    rellenando: Cell<bool>,
}

impl Permisos {
    /// Se registra en polkit como el agente de esta sesión. Si el sistema no tiene
    /// polkit, no hace nada.
    pub fn iniciar(app: &gtk::Application) -> Option<Permisos> {
        if !polkit::disponible() {
            return None;
        }
        let permisos = Permisos::nuevos(app);
        let yo = permisos.clone();
        glib::spawn_future_local(async move {
            match gio::bus_get_future(gio::BusType::System).await {
                Ok(conexion) => yo.conectar(conexion),
                Err(error) => eprintln!("Kaze Shell: sin bus del sistema, no se podrán pedir permisos: {error}"),
            }
        });
        Some(permisos)
    }

    fn nuevos(app: &gtk::Application) -> Self {
        let ventana = gtk::ApplicationWindow::new(app);
        ventana.add_css_class("permiso-ventana");
        ventana.init_layer_shell();
        ventana.set_layer(Layer::Overlay);
        ventana.set_namespace(Some("kaze-permiso"));
        for borde in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            ventana.set_anchor(borde, true);
        }
        ventana.set_exclusive_zone(-1);
        ventana.set_keyboard_mode(KeyboardMode::Exclusive);

        let velo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        velo.add_css_class("permiso-velo");

        let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 0);
        tarjeta.add_css_class("permiso-tarjeta");
        tarjeta.set_halign(gtk::Align::Center);
        tarjeta.set_valign(gtk::Align::Center);
        tarjeta.set_vexpand(true);
        tarjeta.set_size_request(440, -1);

        // Cabecera: el escudo y el título
        let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        let escudo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        escudo.add_css_class("permiso-escudo");
        escudo.set_valign(gtk::Align::Start);
        let icono = kaze_ui::iconos::imagen("escudo", 24);
        icono.set_vexpand(true);
        icono.set_valign(gtk::Align::Center);
        escudo.append(&icono);
        cabecera.append(&escudo);
        let textos = gtk::Box::new(gtk::Orientation::Vertical, 4);
        textos.set_hexpand(true);
        let titulo = gtk::Label::new(Some("Se necesita permiso"));
        titulo.add_css_class("permiso-titulo");
        titulo.set_xalign(0.0);
        let mensaje = gtk::Label::new(None);
        mensaje.add_css_class("permiso-mensaje");
        mensaje.set_xalign(0.0);
        mensaje.set_wrap(true);
        mensaje.set_max_width_chars(44);
        let quien = gtk::Label::new(None);
        quien.add_css_class("permiso-quien");
        quien.set_xalign(0.0);
        quien.set_wrap(true);
        quien.set_max_width_chars(44);
        textos.append(&titulo);
        textos.append(&mensaje);
        textos.append(&quien);
        cabecera.append(&textos);
        tarjeta.append(&cabecera);

        // Quién da el permiso
        let fila_usuario = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        fila_usuario.add_css_class("permiso-usuario");
        let avatar = gtk::Overlay::new();
        avatar.add_css_class("permiso-avatar");
        avatar.set_overflow(gtk::Overflow::Hidden);
        avatar.set_size_request(40, 40);
        avatar.set_valign(gtk::Align::Center);
        let nombre = gtk::Label::new(None);
        nombre.add_css_class("permiso-nombre");
        nombre.set_xalign(0.0);
        nombre.set_hexpand(true);
        nombre.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let usuarios = gtk::DropDown::from_strings(&[]);
        usuarios.add_css_class("permiso-usuarios");
        usuarios.set_hexpand(true);
        usuarios.set_visible(false);
        fila_usuario.append(&avatar);
        fila_usuario.append(&nombre);
        fila_usuario.append(&usuarios);
        tarjeta.append(&fila_usuario);

        let clave = gtk::PasswordEntry::builder()
            .placeholder_text("Contraseña")
            .show_peek_icon(true)
            .hexpand(true)
            .build();
        clave.add_css_class("kaze-entrada");
        clave.add_css_class("permiso-clave");
        tarjeta.append(&clave);

        let estado = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        estado.add_css_class("permiso-estado");
        let girando = gtk::Spinner::new();
        girando.set_visible(false);
        let aviso = gtk::Label::new(None);
        aviso.add_css_class("kaze-error");
        aviso.set_xalign(0.0);
        aviso.set_wrap(true);
        aviso.set_hexpand(true);
        let mayusculas = gtk::Label::new(Some("Bloq Mayús está activado"));
        mayusculas.add_css_class("permiso-mayusculas");
        mayusculas.set_visible(false);
        estado.append(&girando);
        estado.append(&aviso);
        estado.append(&mayusculas);
        tarjeta.append(&estado);

        // Detalles (qué acción es exactamente y qué programa)
        let detalles = gtk::Label::new(None);
        detalles.add_css_class("permiso-detalles");
        detalles.set_xalign(0.0);
        detalles.set_wrap(true);
        detalles.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        detalles.set_selectable(true);
        detalles.set_max_width_chars(52);
        let desplegable = gtk::Expander::new(Some("Detalles"));
        desplegable.add_css_class("permiso-desplegable");
        desplegable.set_child(Some(&detalles));
        tarjeta.append(&desplegable);

        let botones = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        botones.add_css_class("kaze-dialogo-botones");
        botones.set_halign(gtk::Align::End);
        let cancelar = gtk::Button::with_label("Cancelar");
        cancelar.add_css_class("boton-secundario");
        let autorizar = gtk::Button::with_label("Permitir");
        autorizar.add_css_class("boton-principal");
        botones.append(&cancelar);
        botones.append(&autorizar);
        tarjeta.append(&botones);

        velo.append(&tarjeta);
        ventana.set_child(Some(&velo));

        let permisos = Permisos {
            i: Rc::new(Interior {
                ventana,
                tarjeta,
                mensaje,
                quien,
                avatar,
                nombre,
                usuarios,
                clave,
                aviso,
                mayusculas,
                girando,
                detalles,
                autorizar,
                cola: RefCell::new(VecDeque::new()),
                actual: RefCell::new(None),
                polkitd: RefCell::new(None),
                rellenando: Cell::new(false),
            }),
        };

        let yo = permisos.clone();
        permisos.i.autorizar.connect_clicked(move |_| yo.autorizar());
        let yo = permisos.clone();
        permisos.i.clave.connect_activate(move |_| yo.autorizar());
        let yo = permisos.clone();
        cancelar.connect_clicked(move |_| yo.cancelar_por_usuario());
        let yo = permisos.clone();
        permisos.i.clave.connect_changed(move |_| {
            if yo.i.actual.borrow().as_ref().is_some_and(|a| !a.enviada) {
                yo.i.aviso.set_label("");
            }
        });
        let yo = permisos.clone();
        permisos.i.usuarios.connect_selected_notify(move |lista| {
            if !yo.i.rellenando.get() {
                yo.cambiar_usuario(lista.selected() as usize);
            }
        });
        let teclas = gtk::EventControllerKey::new();
        teclas.set_propagation_phase(gtk::PropagationPhase::Capture);
        let yo = permisos.clone();
        teclas.connect_key_pressed(move |_, tecla, _, _| {
            yo.mirar_mayusculas();
            if tecla == gdk::Key::Escape {
                yo.cancelar_por_usuario();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        permisos.i.ventana.add_controller(teclas);
        permisos
    }

    /// Ofrece el agente en el bus del sistema y se registra cada vez que polkit arranca.
    fn conectar(&self, conexion: gio::DBusConnection) {
        let Ok(nodo) = gio::DBusNodeInfo::for_xml(INTERFAZ) else { return };
        let Some(interfaz) = nodo.lookup_interface(AGENTE) else { return };
        let yo = self.clone();
        let registro = conexion
            .register_object(RUTA_AGENTE, &interfaz)
            .method_call(move |_, remitente, _, _, metodo, parametros, invocacion| {
                yo.atender(remitente, metodo, &parametros, invocacion);
            })
            .build();
        if let Err(error) = registro {
            eprintln!("Kaze Shell: no se pudo ofrecer el agente de permisos: {error}");
            return;
        }
        let (aparece, desaparece) = (self.clone(), self.clone());
        // Se vigila mientras viva la shell (no hace falta guardar el número)
        let _ = gio::bus_watch_name_on_connection(
            &conexion,
            POLKIT,
            gio::BusNameWatcherFlags::AUTO_START,
            move |conexion, _, dueno| {
                aparece.i.polkitd.replace(Some(dueno.to_string()));
                let conexion = conexion.clone();
                glib::spawn_future_local(registrar(conexion));
            },
            move |_, _| {
                desaparece.i.polkitd.replace(None);
                // Polkit se ha ido: lo que estuviera pidiendo ya no vale
                desaparece.cancelar_todo();
            },
        );
    }

    fn atender(&self, remitente: Option<&str>, metodo: &str, parametros: &glib::Variant, invocacion: gio::DBusMethodInvocation) {
        // Solo polkit puede pedirnos que preguntemos la contraseña
        let es_polkit = remitente.is_some() && self.i.polkitd.borrow().as_deref() == remitente;
        if !es_polkit {
            invocacion.return_dbus_error("org.freedesktop.DBus.Error.AccessDenied", "Solo polkit puede pedir permisos");
            return;
        }
        match metodo {
            "BeginAuthentication" => {
                type Parametros = (String, String, String, HashMap<String, String>, String, Vec<(String, HashMap<String, glib::Variant>)>);
                let Some((accion, mensaje, _icono, detalles, cookie, identidades)) = parametros.get::<Parametros>() else {
                    invocacion.return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "Parámetros no válidos");
                    return;
                };
                let usuarios = usuarios_de(&identidades);
                if usuarios.is_empty() {
                    invocacion.return_dbus_error("org.freedesktop.PolicyKit1.Error.Failed", "Nadie puede dar este permiso");
                    return;
                }
                self.i.cola.borrow_mut().push_back(Peticion {
                    cookie,
                    mensaje,
                    accion,
                    detalles,
                    usuarios,
                    invocacion,
                });
                if self.i.actual.borrow().is_none() {
                    self.siguiente();
                }
            }
            "CancelAuthentication" => {
                let cookie = parametros.get::<(String,)>().map(|(c,)| c).unwrap_or_default();
                self.cancelar_cookie(&cookie);
                invocacion.return_value(None);
            }
            _ => invocacion.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", "No existe ese método"),
        }
    }

    /// Enseña la siguiente petición de la cola (o esconde la ventana si no hay más).
    fn siguiente(&self) {
        let Some(peticion) = self.i.cola.borrow_mut().pop_front() else {
            self.esconder();
            return;
        };
        let mio = unsafe { getuid() };
        // Si tú puedes darlo, tú; si no, el primer administrador
        let usuario = peticion
            .usuarios
            .iter()
            .find(|u| u.uid == mio)
            .or_else(|| peticion.usuarios.first())
            .cloned()
            .unwrap();
        let i = &self.i;
        i.mensaje.set_label(&mensaje_bonito(&peticion.mensaje));
        let quien = quien_lo_pide(&peticion.detalles);
        i.quien.set_label(&quien.map(|q| format!("Lo pide: {q}")).unwrap_or_default());
        i.quien.set_visible(!i.quien.label().is_empty());
        i.detalles.set_label(&texto_detalles(&peticion.accion, &peticion.detalles));

        // Si hay varios que pueden darlo, se elige en un desplegable
        i.rellenando.set(true);
        let nombres: Vec<String> = peticion.usuarios.iter().map(Usuario::visible).collect();
        let nombres: Vec<&str> = nombres.iter().map(String::as_str).collect();
        i.usuarios.set_model(Some(&gtk::StringList::new(&nombres)));
        let indice = peticion.usuarios.iter().position(|u| *u == usuario).unwrap_or(0);
        i.usuarios.set_selected(indice as u32);
        i.rellenando.set(false);
        let varios = peticion.usuarios.len() > 1;
        i.usuarios.set_visible(varios);
        i.nombre.set_visible(!varios);

        i.actual.replace(Some(Actual {
            peticion,
            usuario: usuario.clone(),
            sesion: None,
            esperando: false,
            enviada: false,
            pendiente: None,
        }));
        self.pintar_usuario(&usuario);
        i.clave.set_text("");
        i.aviso.set_label("");
        self.ocupado(false);
        self.empezar_sesion();
        self.mostrar();
    }

    fn pintar_usuario(&self, usuario: &Usuario) {
        self.i.nombre.set_label(&usuario.visible());
        while let Some(hijo) = self.i.avatar.first_child() {
            if self.i.avatar.child().as_ref() == Some(&hijo) {
                self.i.avatar.set_child(gtk::Widget::NONE);
            } else {
                self.i.avatar.remove_overlay(&hijo);
            }
        }
        let inicial = usuario.visible().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        let letra = gtk::Label::new(Some(&inicial));
        letra.add_css_class("permiso-inicial");
        self.i.avatar.set_child(Some(&letra));
        let fotos = [
            std::path::PathBuf::from(format!("/var/lib/AccountsService/icons/{}", usuario.nombre)),
            std::path::PathBuf::from(format!("/home/{}/.face", usuario.nombre)),
        ];
        if let Some(textura) = fotos.iter().find_map(|ruta| gdk::Texture::from_filename(ruta).ok()) {
            let foto = gtk::Picture::for_paintable(&textura);
            foto.set_content_fit(gtk::ContentFit::Cover);
            self.i.avatar.add_overlay(&foto);
        }
    }

    fn cambiar_usuario(&self, indice: usize) {
        let usuario = {
            let mut actual = self.i.actual.borrow_mut();
            let Some(actual) = actual.as_mut() else { return };
            let Some(usuario) = actual.peticion.usuarios.get(indice).cloned() else { return };
            if usuario == actual.usuario {
                return;
            }
            if let Some(sesion) = actual.sesion.take() {
                sesion.cancelar();
            }
            actual.usuario = usuario.clone();
            usuario
        };
        self.pintar_usuario(&usuario);
        self.i.clave.set_text("");
        self.i.aviso.set_label("");
        self.empezar_sesion();
    }

    /// Le pide a polkit que empiece a comprobar (para el usuario elegido).
    fn empezar_sesion(&self) {
        let (uid, cookie) = {
            let actual = self.i.actual.borrow();
            let Some(actual) = actual.as_ref() else { return };
            (actual.usuario.uid, actual.peticion.cookie.clone())
        };
        let debil = Rc::downgrade(&self.i);
        let sesion = polkit::Sesion::empezar(uid, &cookie, move |paso| {
            if let Some(i) = debil.upgrade() {
                Permisos { i }.paso(paso);
            }
        });
        match sesion {
            Some(sesion) => {
                if let Some(actual) = self.i.actual.borrow_mut().as_mut() {
                    actual.sesion = Some(sesion);
                    actual.esperando = false;
                    actual.enviada = false;
                }
            }
            None => self.i.aviso.set_label("No se ha podido preguntar a polkit."),
        }
    }

    /// Lo que va contando polkit.
    fn paso(&self, paso: polkit::Paso) {
        match paso {
            polkit::Paso::Pregunta { texto, eco } => {
                let pendiente = {
                    let mut actual = self.i.actual.borrow_mut();
                    let Some(actual) = actual.as_mut() else { return };
                    actual.esperando = true;
                    actual.pendiente.take()
                };
                self.i.clave.set_show_peek_icon(!eco);
                self.i.clave.set_placeholder_text(Some(&pregunta_bonita(&texto)));
                match pendiente {
                    // Ya la habías escrito y pulsado Permitir: se manda ahora
                    Some(clave) => self.responder(clave),
                    None => {
                        self.ocupado(false);
                        self.i.clave.grab_focus();
                    }
                }
            }
            polkit::Paso::Error(texto) | polkit::Paso::Info(texto) => {
                if !texto.trim().is_empty() {
                    self.i.aviso.set_label(texto.trim());
                }
            }
            polkit::Paso::Terminado(concedido) => self.terminado(concedido),
        }
    }

    fn autorizar(&self) {
        let clave = self.i.clave.text().to_string();
        if clave.is_empty() {
            self.i.clave.grab_focus();
            return;
        }
        let esperando = {
            let mut actual = self.i.actual.borrow_mut();
            let Some(actual) = actual.as_mut() else { return };
            if !actual.esperando {
                actual.pendiente = Some(clave.clone());
            }
            actual.esperando
        };
        self.ocupado(true);
        if esperando {
            self.responder(clave);
        }
    }

    fn responder(&self, clave: String) {
        let actual = self.i.actual.borrow_mut().take();
        let Some(mut actual) = actual else { return };
        actual.esperando = false;
        actual.enviada = true;
        self.ocupado(true);
        if let Some(sesion) = &actual.sesion {
            sesion.responder(&clave);
        }
        self.i.actual.replace(Some(actual));
    }

    /// polkit ha terminado de comprobar.
    fn terminado(&self, concedido: bool) {
        if concedido {
            let actual = self.i.actual.borrow_mut().take();
            if let Some(actual) = actual {
                actual.peticion.invocacion.return_value(None);
            }
            self.i.clave.set_text("");
            self.siguiente();
            return;
        }
        // Mal: se dice, tiembla, y se vuelve a empezar para que lo intentes otra vez
        let enviada = self.i.actual.borrow().as_ref().is_some_and(|a| a.enviada);
        if let Some(actual) = self.i.actual.borrow_mut().as_mut() {
            actual.sesion = None;
        }
        if enviada {
            self.i.aviso.set_label("La contraseña no es correcta. Inténtalo de nuevo.");
            self.sacudir();
        }
        self.i.clave.set_text("");
        self.ocupado(false);
        let yo = self.clone();
        // Un respiro antes de volver a preguntar (polkit también lo hace)
        glib::timeout_add_local_once(Duration::from_millis(250), move || {
            if yo.i.actual.borrow().as_ref().is_some_and(|a| a.sesion.is_none()) {
                yo.empezar_sesion();
            }
        });
    }

    /// Has pulsado Cancelar (o Esc).
    fn cancelar_por_usuario(&self) {
        let actual = self.i.actual.borrow_mut().take();
        if let Some(actual) = actual {
            if let Some(sesion) = &actual.sesion {
                sesion.cancelar();
            }
            actual.peticion.invocacion.return_dbus_error(CANCELADO, "Cancelado");
        }
        self.siguiente();
    }

    /// polkit ya no necesita esta petición (la app se ha cerrado, ha caducado…).
    fn cancelar_cookie(&self, cookie: &str) {
        let es_la_actual = self.i.actual.borrow().as_ref().is_some_and(|a| a.peticion.cookie == cookie);
        if es_la_actual {
            self.cancelar_por_usuario();
            return;
        }
        let mut cola = self.i.cola.borrow_mut();
        if let Some(posicion) = cola.iter().position(|p| p.cookie == cookie)
            && let Some(peticion) = cola.remove(posicion)
        {
            peticion.invocacion.return_dbus_error(CANCELADO, "Cancelado");
        }
    }

    fn cancelar_todo(&self) {
        let pendientes: Vec<Peticion> = self.i.cola.borrow_mut().drain(..).collect();
        for peticion in pendientes {
            peticion.invocacion.return_dbus_error(CANCELADO, "Cancelado");
        }
        self.cancelar_por_usuario();
    }

    fn ocupado(&self, ocupado: bool) {
        self.i.girando.set_visible(ocupado);
        if ocupado {
            self.i.girando.start();
        } else {
            self.i.girando.stop();
        }
        self.i.clave.set_sensitive(!ocupado);
        self.i.autorizar.set_sensitive(!ocupado);
        self.i.usuarios.set_sensitive(!ocupado);
    }

    fn sacudir(&self) {
        let clave = self.i.clave.clone();
        clave.add_css_class("error");
        glib::timeout_add_local_once(Duration::from_millis(450), move || clave.remove_css_class("error"));
    }

    fn mirar_mayusculas(&self) {
        let activado = gdk::Display::default()
            .and_then(|d| d.default_seat())
            .and_then(|s| s.keyboard())
            .is_some_and(|teclado| teclado.is_caps_locked());
        self.i.mayusculas.set_visible(activado);
    }

    fn mostrar(&self) {
        if self.i.ventana.is_visible() {
            return;
        }
        self.i.ventana.present();
        self.i.clave.grab_focus();
        self.mirar_mayusculas();
        let (ventana, tarjeta) = (self.i.ventana.clone(), self.i.tarjeta.clone());
        glib::timeout_add_local_once(Duration::from_millis(16), move || {
            ventana.add_css_class("visible");
            tarjeta.add_css_class("abierto");
        });
    }

    fn esconder(&self) {
        self.i.ventana.remove_css_class("visible");
        self.i.tarjeta.remove_css_class("abierto");
        let yo = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(180), move || {
            if yo.i.actual.borrow().is_none() {
                yo.i.ventana.set_visible(false);
            }
        });
    }
}

impl Usuario {
    fn visible(&self) -> String {
        if self.completo.is_empty() { self.nombre.clone() } else { self.completo.clone() }
    }
}

/// Se registra en polkit como el agente de nuestra sesión (o, si no hay sesión de
/// logind, de nuestro propio proceso).
async fn registrar(conexion: gio::DBusConnection) {
    let idioma = std::env::var("LANG").ok().filter(|l| !l.is_empty() && l != "C" && l != "C.UTF-8").unwrap_or_else(|| "es_ES.UTF-8".into());
    let mut sujetos = Vec::new();
    if let Some(sesion) = id_sesion(&conexion).await {
        sujetos.push(("unix-session".to_string(), HashMap::from([("session-id".to_string(), sesion.to_variant())])));
    }
    sujetos.push(("unix-process".to_string(), sujeto_proceso()));
    let mut ultimo_error = String::new();
    for sujeto in sujetos {
        let tipo = sujeto.0.clone();
        let parametros = (sujeto, idioma.clone(), RUTA_AGENTE).to_variant();
        let respuesta = conexion
            .call_future(
                Some(POLKIT),
                AUTORIDAD_RUTA,
                AUTORIDAD,
                "RegisterAuthenticationAgent",
                Some(&parametros),
                None,
                gio::DBusCallFlags::NONE,
                5000,
            )
            .await;
        match respuesta {
            Ok(_) => {
                println!("Kaze Shell: agente de permisos registrado ({tipo})");
                return;
            }
            Err(error) => ultimo_error = error.to_string(),
        }
    }
    eprintln!("Kaze Shell: polkit no acepta el agente de permisos: {ultimo_error}");
}

/// El número de nuestra sesión en logind.
async fn id_sesion(conexion: &gio::DBusConnection) -> Option<String> {
    if let Ok(id) = std::env::var("XDG_SESSION_ID")
        && !id.is_empty()
    {
        return Some(id);
    }
    let respuesta = conexion
        .call_future(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "GetSessionByPID",
            Some(&(std::process::id(),).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            2000,
        )
        .await
        .ok()?;
    let ruta = respuesta.child_value(0);
    let ruta = ruta.str().map(str::to_string).or_else(|| ruta.get::<glib::variant::ObjectPath>().map(|r| r.as_str().to_string()))?;
    let id = conexion
        .call_future(
            Some("org.freedesktop.login1"),
            &ruta,
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&("org.freedesktop.login1.Session", "Id").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            2000,
        )
        .await
        .ok()?;
    id.child_value(0).as_variant()?.str().map(str::to_string)
}

/// Nuestro proceso, tal como lo describe polkit.
fn sujeto_proceso() -> HashMap<String, glib::Variant> {
    let inicio = std::fs::read_to_string("/proc/self/stat")
        .ok()
        .and_then(|texto| {
            let resto = texto.rsplit_once(')')?.1;
            resto.split_whitespace().nth(19)?.parse::<u64>().ok()
        })
        .unwrap_or(0);
    HashMap::from([
        ("pid".to_string(), std::process::id().to_variant()),
        ("start-time".to_string(), inicio.to_variant()),
        ("uid".to_string(), (unsafe { getuid() } as i32).to_variant()),
    ])
}

/// Los usuarios que pueden dar el permiso (polkit ya convierte grupos en usuarios).
fn usuarios_de(identidades: &[(String, HashMap<String, glib::Variant>)]) -> Vec<Usuario> {
    let cuentas = leer_cuentas();
    let mut usuarios: Vec<Usuario> = identidades
        .iter()
        .filter(|(tipo, _)| tipo == "unix-user")
        .filter_map(|(_, datos)| {
            let uid = datos.get("uid").and_then(|v| v.get::<u32>().or_else(|| v.get::<i32>().map(|n| n as u32)))?;
            let (nombre, completo) = cuentas
                .iter()
                .find(|(id, _, _)| *id == uid)
                .map(|(_, n, c)| (n.clone(), c.clone()))
                .unwrap_or_else(|| (format!("usuario {uid}"), String::new()));
            Some(Usuario { uid, nombre, completo })
        })
        .collect();
    usuarios.dedup_by_key(|u| u.uid);
    usuarios
}

/// Las cuentas del sistema: (uid, nombre, nombre completo).
fn leer_cuentas() -> Vec<(u32, String, String)> {
    let texto = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    texto.lines().filter_map(cuenta_de_linea).collect()
}

fn cuenta_de_linea(linea: &str) -> Option<(u32, String, String)> {
    let campos: Vec<&str> = linea.split(':').collect();
    if campos.len() < 5 {
        return None;
    }
    let uid = campos[2].parse().ok()?;
    let completo = campos[4].split(',').next().unwrap_or("").trim().to_string();
    let completo = if campos[0] == "root" && completo.is_empty() { "Administrador (root)".into() } else { completo };
    Some((uid, campos[0].to_string(), completo))
}

/// El mensaje de polkit, con su punto final.
fn mensaje_bonito(mensaje: &str) -> String {
    let mensaje = mensaje.trim();
    if mensaje.is_empty() {
        return "Una app quiere hacer cambios en el sistema.".into();
    }
    if mensaje.ends_with(['.', '!', '?']) { mensaje.to_string() } else { format!("{mensaje}.") }
}

/// Lo que polkit pregunta, en castellano si es lo de siempre.
fn pregunta_bonita(texto: &str) -> String {
    let limpio = texto.trim().trim_end_matches(':').trim();
    let minusculas = limpio.to_lowercase();
    if limpio.is_empty() || minusculas.starts_with("password") || minusculas.starts_with("contraseña") {
        "Contraseña".into()
    } else {
        limpio.to_string()
    }
}

/// Qué programa lo pide (por el proceso que cuenta polkit).
fn quien_lo_pide(detalles: &HashMap<String, String>) -> Option<String> {
    if let Some(programa) = detalles.get("program").filter(|p| !p.is_empty()) {
        return Some(programa.rsplit('/').next().unwrap_or(programa).to_string());
    }
    let pid = detalles.get("polkit.subject-pid").or_else(|| detalles.get("polkit.caller-pid"))?;
    let nombre = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    let nombre = nombre.trim();
    (!nombre.is_empty()).then(|| nombre.to_string())
}

fn texto_detalles(accion: &str, detalles: &HashMap<String, String>) -> String {
    let mut lineas = vec![format!("Acción: {accion}")];
    if let Some(comando) = detalles.get("command_line").filter(|c| !c.is_empty()) {
        lineas.push(format!("Comando: {comando}"));
    } else if let Some(programa) = detalles.get("program").filter(|p| !p.is_empty()) {
        lineas.push(format!("Programa: {programa}"));
    }
    if let Some(pid) = detalles.get("polkit.subject-pid") {
        lineas.push(format!("Proceso: {pid}"));
    }
    lineas.join("\n")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cuentas_y_textos() {
        assert_eq!(
            cuenta_de_linea("fer:x:1000:1000:Ferran Garcia,,,:/home/fer:/bin/bash"),
            Some((1000, "fer".into(), "Ferran Garcia".into()))
        );
        assert_eq!(cuenta_de_linea("root:x:0:0::/root:/bin/bash").unwrap().2, "Administrador (root)");
        assert_eq!(pregunta_bonita("Password: "), "Contraseña");
        assert_eq!(pregunta_bonita("Verification code:"), "Verification code");
        assert_eq!(mensaje_bonito("Se requiere autenticación"), "Se requiere autenticación.");
        let detalles = HashMap::from([("program".to_string(), "/usr/bin/flatpak".to_string())]);
        assert_eq!(quien_lo_pide(&detalles).as_deref(), Some("flatpak"));
    }
}
