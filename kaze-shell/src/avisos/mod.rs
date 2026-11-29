//! Las notificaciones, como en Windows 11:
//!
//! - **Avisos emergentes** abajo a la derecha, encima de la barra: icono y nombre de
//!   la app, título, texto, imagen y botones. Se van solos a los pocos segundos
//!   (pasando el ratón por encima se quedan) y se guardan en el centro.
//! - **Centro de notificaciones**: clic en el reloj o Windows+N. Las notificaciones
//!   agrupadas por app (se borran una a una, por app o todas), "No molestar" y el
//!   calendario del mes debajo.
//! - Al lado del reloj, cuántas hay pendientes (o una campana tachada en No molestar).
//! - Las apps avisan por D-Bus (`servidor.rs`); Kaze también avisa por aquí (las
//!   capturas de pantalla, por ejemplo).

pub mod ajustes;
pub mod pagina;
mod servidor;

pub use servidor::icono_de_texto;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use gtk::{gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kaze_ui::iconos;

thread_local! {
    /// Las notificaciones de la shell (para Configuración)
    static PRINCIPALES: RefCell<Option<Avisos>> = const { RefCell::new(None) };
}

/// Las notificaciones de la shell, si ya se han creado.
pub fn principales() -> Option<Avisos> {
    PRINCIPALES.with(|p| p.borrow().clone())
}

/// Cuánto se queda un aviso en pantalla si la app no dice nada.
const DURACION: Duration = Duration::from_secs(6);
/// Tras sacar el ratón de encima, lo que tarda en irse.
const DURACION_TRAS_RATON: Duration = Duration::from_secs(3);
/// Avisos en pantalla a la vez (el más antiguo se va al centro).
const MAXIMO_EN_PANTALLA: usize = 3;
/// Lo que tardan las animaciones de entrar y salir (como en el CSS).
const ANIMACION: Duration = Duration::from_millis(240);

/// Un botón de una notificación.
#[derive(Clone, Debug)]
pub struct Accion {
    pub clave: String,
    pub texto: String,
}

/// De dónde viene una notificación.
#[derive(Clone)]
pub enum Origen {
    /// De una app, por D-Bus (a quien hay que contestar)
    Bus { remitente: Option<String> },
    /// Del propio Kaze: qué hacer al pulsarla o al pulsar un botón (clave)
    Kaze { al_pulsar: Rc<dyn Fn(&str)> },
}

/// Lo que dice una notificación.
#[derive(Clone)]
pub struct Datos {
    pub app: String,
    /// Para agrupar y para silenciar una app
    pub clave_app: String,
    pub icono: Option<gio::Icon>,
    /// Uno de nuestros iconos de línea (avisos del sistema: batería, USB…)
    pub icono_kaze: Option<String>,
    pub titulo: String,
    /// Con formato sencillo (negrita, cursiva, enlaces), ya limpio
    pub cuerpo: String,
    pub imagen: Option<gdk::Texture>,
    /// La imagen va en grande, a todo lo ancho (las capturas de pantalla)
    pub imagen_grande: bool,
    pub acciones: Vec<Accion>,
    /// Pulsar la notificación hace algo (abrir el chat, la captura…)
    pub por_defecto: bool,
    /// 0 baja, 1 normal, 2 urgente (no se va sola y sale aunque haya No molestar)
    pub urgencia: u8,
    /// Milisegundos en pantalla: -1 lo normal, 0 hasta que la quites
    pub caduca: i32,
    /// No se guarda en el centro
    pub transitorio: bool,
    /// No se borra al pulsar un botón
    pub residente: bool,
    pub origen: Origen,
}

/// Quien quiere saber cuántas notificaciones hay y si hay No molestar.
type AlCambiar = Rc<dyn Fn(usize, bool)>;

struct Aviso {
    id: u32,
    datos: Datos,
    hora: glib::DateTime,
}

/// Un aviso en pantalla.
struct Emergente {
    id: u32,
    revelador: gtk::Revealer,
    temporizador: Option<glib::SourceId>,
}

#[derive(Clone)]
pub struct Avisos {
    i: Rc<Interior>,
}

struct Interior {
    lista: RefCell<Vec<Rc<Aviso>>>,
    siguiente: Cell<u32>,
    conexion: RefCell<Option<gio::DBusConnection>>,
    bloqueada: Cell<bool>,

    ventana_emergentes: gtk::ApplicationWindow,
    caja_emergentes: gtk::Box,
    emergentes: RefCell<Vec<Emergente>>,

    ventana_centro: gtk::ApplicationWindow,
    paneles: gtk::Box,
    lista_centro: gtk::Box,
    vacio: gtk::Box,
    borrar_todo: gtk::Button,
    no_molestar: gtk::Button,
    fecha: gtk::Label,

    al_cambiar: RefCell<Vec<AlCambiar>>,
}

impl Avisos {
    pub fn nuevos(app: &gtk::Application) -> Self {
        // Los avisos emergentes: abajo a la derecha, sin quitarle el teclado a nadie
        let ventana_emergentes = gtk::ApplicationWindow::new(app);
        ventana_emergentes.add_css_class("avisos-ventana");
        ventana_emergentes.init_layer_shell();
        ventana_emergentes.set_layer(Layer::Overlay);
        ventana_emergentes.set_namespace(Some("kaze-avisos"));
        ventana_emergentes.set_anchor(Edge::Bottom, true);
        ventana_emergentes.set_anchor(Edge::Right, true);
        ventana_emergentes.set_keyboard_mode(KeyboardMode::None);
        let caja_emergentes = gtk::Box::new(gtk::Orientation::Vertical, 0);
        caja_emergentes.add_css_class("avisos-emergentes");
        ventana_emergentes.set_child(Some(&caja_emergentes));

        // El centro de notificaciones
        let ventana_centro = gtk::ApplicationWindow::new(app);
        ventana_centro.add_css_class("centro-ventana");
        ventana_centro.init_layer_shell();
        ventana_centro.set_layer(Layer::Overlay);
        ventana_centro.set_namespace(Some("kaze-avisos-centro"));
        ventana_centro.set_anchor(Edge::Bottom, true);
        ventana_centro.set_anchor(Edge::Right, true);
        ventana_centro.set_keyboard_mode(KeyboardMode::Exclusive);

        let paneles = gtk::Box::new(gtk::Orientation::Vertical, 12);
        paneles.add_css_class("avisos-paneles");

        let bloque = gtk::Box::new(gtk::Orientation::Vertical, 0);
        bloque.add_css_class("avisos-bloque");
        let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        cabecera.add_css_class("avisos-cabecera");
        let titulo = gtk::Label::new(Some("Notificaciones"));
        titulo.add_css_class("avisos-titulo");
        titulo.set_hexpand(true);
        titulo.set_xalign(0.0);
        let no_molestar = iconos::boton("campana", "No molestar");
        no_molestar.add_css_class("avisos-no-molestar");
        let borrar_todo = gtk::Button::with_label("Borrar todo");
        borrar_todo.add_css_class("avisos-borrar-todo");
        cabecera.append(&titulo);
        cabecera.append(&no_molestar);
        cabecera.append(&borrar_todo);
        bloque.append(&cabecera);

        let lista_centro = gtk::Box::new(gtk::Orientation::Vertical, 8);
        lista_centro.add_css_class("avisos-lista");
        let desplazable = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(520)
            .child(&lista_centro)
            .build();
        bloque.append(&desplazable);
        let vacio = gtk::Box::new(gtk::Orientation::Vertical, 10);
        vacio.add_css_class("avisos-vacio");
        let campana = iconos::imagen("campana", 32);
        vacio.append(&campana);
        vacio.append(&gtk::Label::new(Some("No hay notificaciones nuevas")));
        bloque.append(&vacio);
        paneles.append(&bloque);

        // Debajo, la fecha y el calendario (como en Windows 11)
        let calendario = gtk::Box::new(gtk::Orientation::Vertical, 0);
        calendario.add_css_class("avisos-bloque");
        calendario.add_css_class("avisos-calendario");
        let fecha = gtk::Label::new(None);
        fecha.add_css_class("avisos-fecha");
        fecha.set_xalign(0.0);
        calendario.append(&fecha);
        let mes = crate::widgets::calendario();
        mes.set_halign(gtk::Align::Center);
        calendario.append(&mes);
        paneles.append(&calendario);
        ventana_centro.set_child(Some(&paneles));

        let avisos = Avisos {
            i: Rc::new(Interior {
                lista: RefCell::new(Vec::new()),
                siguiente: Cell::new(1),
                conexion: RefCell::new(None),
                bloqueada: Cell::new(false),
                ventana_emergentes,
                caja_emergentes,
                emergentes: RefCell::new(Vec::new()),
                ventana_centro,
                paneles,
                lista_centro,
                vacio,
                borrar_todo,
                no_molestar,
                fecha,
                al_cambiar: RefCell::new(Vec::new()),
            }),
        };
        avisos.conectar();
        servidor::iniciar(&avisos);
        PRINCIPALES.with(|p| p.replace(Some(avisos.clone())));
        avisos
    }

    fn conectar(&self) {
        let yo = self.clone();
        self.i.borrar_todo.connect_clicked(move |_| {
            let ids: Vec<u32> = yo.i.lista.borrow().iter().map(|a| a.id).collect();
            for id in ids {
                yo.cerrar(id, 2);
            }
        });
        self.i.no_molestar.connect_clicked(|_| ajustes::cambiar(|a| a.no_molestar = !a.no_molestar));
        let yo = self.clone();
        ajustes::al_cambiar(move |_| {
            yo.pintar_no_molestar();
            yo.avisar();
        });
        self.pintar_no_molestar();
    }

    fn poner_conexion(&self, conexion: gio::DBusConnection) {
        self.i.conexion.replace(Some(conexion));
    }

    // ───────────── Llegan y se van ─────────────

    /// Una notificación nueva (o que sustituye a otra). Devuelve su número.
    pub fn publicar(&self, datos: Datos, reemplaza: u32) -> u32 {
        let existe = reemplaza != 0 && self.i.lista.borrow().iter().any(|a| a.id == reemplaza)
            || self.i.emergentes.borrow().iter().any(|e| e.id == reemplaza && reemplaza != 0);
        let id = if existe {
            reemplaza
        } else {
            let id = self.i.siguiente.get();
            self.i.siguiente.set(id.wrapping_add(1).max(1));
            id
        };
        // Las apps silenciadas en Configuración no avisan
        if !ajustes::app_puede_avisar(&datos.clave_app, &datos.app) {
            return id;
        }
        let aviso = Rc::new(Aviso {
            id,
            datos,
            hora: glib::DateTime::now_local().unwrap_or_else(|_| glib::DateTime::now_utc().unwrap()),
        });
        {
            let mut lista = self.i.lista.borrow_mut();
            match lista.iter().position(|a| a.id == id) {
                Some(n) => lista[n] = aviso.clone(),
                None if !aviso.datos.transitorio => lista.push(aviso.clone()),
                None => {}
            }
        }
        let ajustes = ajustes::actuales();
        let molesta = !ajustes.no_molestar || aviso.datos.urgencia >= 2;
        if molesta && !self.i.bloqueada.get() {
            self.mostrar_emergente(&aviso);
        } else if aviso.datos.transitorio {
            // No se va a ver: ya está cerrada
            self.cerrar(id, 1);
        }
        self.pintar_centro();
        self.avisar();
        id
    }

    /// Una notificación de Kaze. `al_pulsar` recibe "default" (la notificación) o la
    /// clave del botón pulsado.
    pub fn publicar_kaze(
        &self,
        titulo: &str,
        cuerpo: &str,
        imagen: Option<gdk::Texture>,
        acciones: &[(&str, &str)],
        al_pulsar: impl Fn(&str) + 'static,
    ) -> u32 {
        let datos = Datos {
            app: "Kaze".into(),
            clave_app: "os.kaze".into(),
            icono: None,
            icono_kaze: None,
            titulo: titulo.into(),
            cuerpo: glib::markup_escape_text(cuerpo).to_string(),
            imagen_grande: imagen.is_some(),
            imagen,
            acciones: acciones.iter().map(|(c, t)| Accion { clave: c.to_string(), texto: t.to_string() }).collect(),
            por_defecto: true,
            urgencia: 1,
            caduca: -1,
            transitorio: false,
            residente: false,
            origen: Origen::Kaze { al_pulsar: Rc::new(al_pulsar) },
        };
        self.publicar(datos, 0)
    }

    /// Un aviso del propio sistema (batería, un USB…), con uno de nuestros iconos.
    /// `urgente`: no se va solo y sale aunque esté No molestar.
    #[allow(clippy::too_many_arguments)]
    pub fn publicar_sistema(
        &self,
        app: &str,
        icono: &str,
        titulo: &str,
        cuerpo: &str,
        urgente: bool,
        acciones: &[(&str, &str)],
        al_pulsar: impl Fn(&str) + 'static,
    ) -> u32 {
        let datos = Datos {
            app: app.into(),
            clave_app: format!("os.kaze.{}", crate::apps::normalizar(app).replace(' ', "-")),
            icono: None,
            icono_kaze: Some(icono.into()),
            titulo: titulo.into(),
            cuerpo: glib::markup_escape_text(cuerpo).to_string(),
            imagen: None,
            imagen_grande: false,
            acciones: acciones.iter().map(|(c, t)| Accion { clave: c.to_string(), texto: t.to_string() }).collect(),
            por_defecto: true,
            urgencia: if urgente { 2 } else { 1 },
            caduca: if urgente { 0 } else { -1 },
            transitorio: false,
            residente: false,
            origen: Origen::Kaze { al_pulsar: Rc::new(al_pulsar) },
        };
        self.publicar(datos, 0)
    }

    /// Quita una notificación. Razón: 1 caducada, 2 la has quitado tú, 3 la app.
    pub fn cerrar(&self, id: u32, razon: u32) {
        self.quitar_emergente(id);
        let aviso = {
            let mut lista = self.i.lista.borrow_mut();
            lista.iter().position(|a| a.id == id).map(|n| lista.remove(n))
        };
        if let Some(aviso) = &aviso
            && let Origen::Bus { remitente } = &aviso.datos.origen
            && let Some(conexion) = self.i.conexion.borrow().as_ref()
        {
            servidor::emitir(conexion, remitente.as_deref(), "NotificationClosed", (id, razon).to_variant());
        }
        self.pintar_centro();
        self.avisar();
    }

    /// Se ha pulsado la notificación ("default") o uno de sus botones.
    fn invocar(&self, aviso: &Rc<Aviso>, clave: &str) {
        match &aviso.datos.origen {
            Origen::Bus { remitente } => {
                if let Some(conexion) = self.i.conexion.borrow().as_ref() {
                    servidor::emitir(conexion, remitente.as_deref(), "ActionInvoked", (aviso.id, clave).to_variant());
                }
            }
            Origen::Kaze { al_pulsar } => al_pulsar(clave),
        }
        self.cerrar_centro();
        if aviso.datos.residente {
            self.quitar_emergente(aviso.id);
        } else {
            self.cerrar(aviso.id, 2);
        }
    }

    /// Cuántas notificaciones hay en el centro.
    pub fn cuantas(&self) -> usize {
        self.i.lista.borrow().len()
    }

    /// Para la barra: cada vez que cambie cuántas hay o el No molestar.
    pub fn al_cambiar(&self, funcion: impl Fn(usize, bool) + 'static) {
        let funcion = Rc::new(funcion);
        funcion(self.cuantas(), ajustes::actuales().no_molestar);
        self.i.al_cambiar.borrow_mut().push(funcion);
    }

    fn avisar(&self) {
        let (cuantas, no_molestar) = (self.cuantas(), ajustes::actuales().no_molestar);
        let avisos: Vec<AlCambiar> = self.i.al_cambiar.borrow().clone();
        for aviso in avisos {
            aviso(cuantas, no_molestar);
        }
    }

    /// Con la pantalla bloqueada no salen avisos (se guardan en el centro).
    pub fn poner_bloqueada(&self, bloqueada: bool) {
        self.i.bloqueada.set(bloqueada);
        if bloqueada {
            self.cerrar_centro();
            let ids: Vec<u32> = self.i.emergentes.borrow().iter().map(|e| e.id).collect();
            for id in ids {
                self.quitar_emergente(id);
            }
        }
    }

    // ───────────── Avisos emergentes ─────────────

    fn mostrar_emergente(&self, aviso: &Rc<Aviso>) {
        // Si ya estaba en pantalla (una que se actualiza), se cambia en su sitio
        let ya = self.i.emergentes.borrow().iter().position(|e| e.id == aviso.id);
        let tarjeta = self.tarjeta(aviso, false);
        if let Some(n) = ya {
            let revelador = self.i.emergentes.borrow()[n].revelador.clone();
            revelador.set_child(Some(&tarjeta));
            tarjeta.add_css_class("visible");
            self.programar_salida(aviso, None);
            return;
        }
        // Como mucho tres a la vez: el más antiguo se va al centro
        let sobran: Vec<u32> = {
            let emergentes = self.i.emergentes.borrow();
            let total = emergentes.len();
            emergentes.iter().take((total + 1).saturating_sub(MAXIMO_EN_PANTALLA)).map(|e| e.id).collect()
        };
        for id in sobran {
            self.quitar_emergente(id);
        }
        let revelador = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideUp)
            .transition_duration(ANIMACION.as_millis() as u32)
            .child(&tarjeta)
            .build();
        self.i.caja_emergentes.append(&revelador);
        self.i.emergentes.borrow_mut().push(Emergente { id: aviso.id, revelador: revelador.clone(), temporizador: None });
        self.i.ventana_emergentes.present();
        glib::timeout_add_local_once(Duration::from_millis(16), move || {
            revelador.set_reveal_child(true);
            tarjeta.add_css_class("visible");
        });
        self.programar_salida(aviso, None);

        // Con el ratón encima no se va
        let movimiento = gtk::EventControllerMotion::new();
        let (yo, id) = (self.clone(), aviso.id);
        movimiento.connect_enter(move |_, _, _| yo.parar_salida(id));
        let (yo, debil) = (self.clone(), Rc::downgrade(aviso));
        movimiento.connect_leave(move |_| {
            if let Some(aviso) = debil.upgrade() {
                yo.programar_salida(&aviso, Some(DURACION_TRAS_RATON));
            }
        });
        if let Some(revelador) = self.i.emergentes.borrow().last().map(|e| e.revelador.clone()) {
            revelador.add_controller(movimiento);
        }
    }

    /// Cuándo se va un aviso de la pantalla.
    fn programar_salida(&self, aviso: &Rc<Aviso>, despues: Option<Duration>) {
        self.parar_salida(aviso.id);
        let datos = &aviso.datos;
        let duracion = match (despues, datos.caduca) {
            _ if datos.urgencia >= 2 => return,
            (_, 0) => return,
            (Some(despues), _) => despues,
            (None, n) if n > 0 => Duration::from_millis(n.max(2500) as u64),
            (None, _) => DURACION,
        };
        let (yo, id, transitorio) = (self.clone(), aviso.id, datos.transitorio);
        let fuente = glib::timeout_add_local_once(duracion, move || {
            if let Some(e) = yo.i.emergentes.borrow_mut().iter_mut().find(|e| e.id == id) {
                e.temporizador = None;
            }
            if transitorio {
                yo.cerrar(id, 1);
            } else {
                yo.quitar_emergente(id);
            }
        });
        if let Some(e) = self.i.emergentes.borrow_mut().iter_mut().find(|e| e.id == aviso.id) {
            e.temporizador = Some(fuente);
        }
    }

    fn parar_salida(&self, id: u32) {
        let fuente = self.i.emergentes.borrow_mut().iter_mut().find(|e| e.id == id).and_then(|e| e.temporizador.take());
        if let Some(fuente) = fuente {
            fuente.remove();
        }
    }

    /// Quita un aviso de la pantalla (sigue en el centro si no era transitorio).
    fn quitar_emergente(&self, id: u32) {
        let emergente = {
            let mut emergentes = self.i.emergentes.borrow_mut();
            emergentes.iter().position(|e| e.id == id).map(|n| emergentes.remove(n))
        };
        let Some(mut emergente) = emergente else { return };
        if let Some(fuente) = emergente.temporizador.take() {
            fuente.remove();
        }
        let revelador = emergente.revelador;
        if let Some(tarjeta) = revelador.child() {
            tarjeta.remove_css_class("visible");
        }
        revelador.set_reveal_child(false);
        let (caja, ventana, yo) = (self.i.caja_emergentes.clone(), self.i.ventana_emergentes.clone(), self.clone());
        glib::timeout_add_local_once(ANIMACION + Duration::from_millis(40), move || {
            caja.remove(&revelador);
            if yo.i.emergentes.borrow().is_empty() {
                ventana.set_visible(false);
            }
        });
    }

    // ───────────── Una tarjeta ─────────────

    fn tarjeta(&self, aviso: &Rc<Aviso>, en_centro: bool) -> gtk::Box {
        let datos = &aviso.datos;
        let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 0);
        tarjeta.add_css_class("aviso");
        tarjeta.add_css_class(if en_centro { "aviso-en-centro" } else { "aviso-emergente" });
        if datos.urgencia >= 2 {
            tarjeta.add_css_class("urgente");
        }

        // Cabecera: icono y nombre de la app, la hora y la X
        if !en_centro {
            let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            cabecera.add_css_class("aviso-cabecera");
            cabecera.append(&icono_app(datos, 16));
            let app = gtk::Label::new(Some(&datos.app));
            app.add_css_class("aviso-app");
            app.set_hexpand(true);
            app.set_xalign(0.0);
            app.set_ellipsize(gtk::pango::EllipsizeMode::End);
            cabecera.append(&app);
            cabecera.append(&self.boton_cerrar(aviso));
            tarjeta.append(&cabecera);
        }

        let cuerpo = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        cuerpo.add_css_class("aviso-cuerpo");
        if let (Some(imagen), false) = (&datos.imagen, datos.imagen_grande) {
            let marco = gtk::Overlay::new();
            marco.add_css_class("aviso-imagen");
            marco.set_overflow(gtk::Overflow::Hidden);
            marco.set_size_request(48, 48);
            marco.set_valign(gtk::Align::Start);
            marco.set_child(Some(&imagen_ajustada(imagen, 48, 48, gtk::ContentFit::Cover)));
            cuerpo.append(&marco);
        }
        let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
        textos.set_hexpand(true);
        let fila_titulo = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let titulo = gtk::Label::new(Some(&datos.titulo));
        titulo.add_css_class("aviso-titulo");
        titulo.set_xalign(0.0);
        titulo.set_hexpand(true);
        titulo.set_wrap(true);
        titulo.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        titulo.set_lines(2);
        titulo.set_ellipsize(gtk::pango::EllipsizeMode::End);
        titulo.set_max_width_chars(1);
        fila_titulo.append(&titulo);
        if en_centro {
            let hora = gtk::Label::new(Some(&texto_hora(&aviso.hora)));
            hora.add_css_class("aviso-hora");
            hora.set_valign(gtk::Align::Start);
            fila_titulo.append(&hora);
            fila_titulo.append(&self.boton_cerrar(aviso));
        }
        textos.append(&fila_titulo);
        if !datos.cuerpo.trim().is_empty() {
            let texto = gtk::Label::new(None);
            texto.set_markup(&datos.cuerpo);
            texto.add_css_class("aviso-texto");
            texto.set_xalign(0.0);
            texto.set_wrap(true);
            texto.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            texto.set_lines(if en_centro { 3 } else { 4 });
            texto.set_ellipsize(gtk::pango::EllipsizeMode::End);
            texto.set_max_width_chars(1);
            textos.append(&texto);
        }
        cuerpo.append(&textos);
        tarjeta.append(&cuerpo);

        // La imagen en grande (capturas)
        if let (Some(imagen), true) = (&datos.imagen, datos.imagen_grande) {
            let marco = gtk::Overlay::new();
            marco.add_css_class("aviso-imagen-grande");
            marco.set_overflow(gtk::Overflow::Hidden);
            let alto = if en_centro { 120 } else { 170 };
            marco.set_size_request(-1, alto);
            marco.set_child(Some(&imagen_ajustada(imagen, -1, alto, gtk::ContentFit::Contain)));
            tarjeta.append(&marco);
        }

        if !datos.acciones.is_empty() {
            let botones = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            botones.add_css_class("aviso-acciones");
            botones.set_homogeneous(true);
            for accion in &datos.acciones {
                let boton = gtk::Button::with_label(&accion.texto);
                boton.add_css_class("aviso-accion");
                let (yo, debil, clave) = (self.clone(), Rc::downgrade(aviso), accion.clave.clone());
                boton.connect_clicked(move |_| {
                    if let Some(aviso) = debil.upgrade() {
                        yo.invocar(&aviso, &clave);
                    }
                });
                botones.append(&boton);
            }
            tarjeta.append(&botones);
        }

        // Pulsar la notificación: lo que diga la app (abrir el chat…); si no hace nada,
        // en pantalla se aparta al centro
        let clic = gtk::GestureClick::new();
        let (yo, debil) = (self.clone(), Rc::downgrade(aviso));
        clic.connect_released(move |gesto, _, _, _| {
            gesto.set_state(gtk::EventSequenceState::Claimed);
            let Some(aviso) = debil.upgrade() else { return };
            if aviso.datos.por_defecto {
                yo.invocar(&aviso, "default");
            } else if !en_centro {
                yo.quitar_emergente(aviso.id);
            }
        });
        tarjeta.add_controller(clic);
        if datos.por_defecto {
            tarjeta.set_cursor_from_name(Some("pointer"));
        }
        tarjeta
    }

    fn boton_cerrar(&self, aviso: &Rc<Aviso>) -> gtk::Button {
        let boton = gtk::Button::builder().child(&iconos::envuelto("cerrar", 10)).tooltip_text("Quitar").build();
        boton.add_css_class("aviso-cerrar");
        boton.set_valign(gtk::Align::Start);
        let (yo, id) = (self.clone(), aviso.id);
        boton.connect_clicked(move |_| yo.cerrar(id, 2));
        boton
    }

    // ───────────── El centro de notificaciones ─────────────

    pub fn alternar_centro(&self) {
        if self.i.ventana_centro.is_visible() && self.i.paneles.has_css_class("abierto") {
            self.cerrar_centro();
        } else {
            self.abrir_centro();
        }
    }

    fn abrir_centro(&self) {
        if self.i.bloqueada.get() {
            return;
        }
        // Las que estaban en pantalla pasan al centro
        let ids: Vec<u32> = self.i.emergentes.borrow().iter().map(|e| e.id).collect();
        for id in ids {
            self.quitar_emergente(id);
        }
        if let Ok(ahora) = glib::DateTime::now_local() {
            let fecha = crate::widgets::fecha_larga(ahora.year(), ahora.month() as u32, ahora.day_of_month() as u32);
            let mut letras = fecha.chars();
            self.i.fecha.set_label(&letras.next().map(|c| c.to_uppercase().chain(letras).collect::<String>()).unwrap_or_default());
        }
        self.pintar_centro();
        self.i.ventana_centro.present();
        let paneles = self.i.paneles.clone();
        glib::timeout_add_local_once(Duration::from_millis(16), move || paneles.add_css_class("abierto"));
    }

    pub fn cerrar_centro(&self) {
        if !self.i.paneles.has_css_class("abierto") {
            return;
        }
        self.i.paneles.remove_css_class("abierto");
        let (ventana, paneles) = (self.i.ventana_centro.clone(), self.i.paneles.clone());
        glib::timeout_add_local_once(Duration::from_millis(180), move || {
            if !paneles.has_css_class("abierto") {
                ventana.set_visible(false);
            }
        });
    }

    /// Rehace la lista del centro: agrupadas por app, la más reciente arriba.
    fn pintar_centro(&self) {
        let caja = &self.i.lista_centro;
        while let Some(hijo) = caja.first_child() {
            caja.remove(&hijo);
        }
        let lista: Vec<Rc<Aviso>> = self.i.lista.borrow().iter().rev().cloned().collect();
        self.i.vacio.set_visible(lista.is_empty());
        self.i.borrar_todo.set_visible(!lista.is_empty());
        // Las apps en el orden de su última notificación
        let mut apps: Vec<String> = Vec::new();
        for aviso in &lista {
            if !apps.contains(&aviso.datos.clave_app) {
                apps.push(aviso.datos.clave_app.clone());
            }
        }
        for clave in apps {
            let de_la_app: Vec<&Rc<Aviso>> = lista.iter().filter(|a| a.datos.clave_app == clave).collect();
            let Some(primero) = de_la_app.first() else { continue };
            let grupo = gtk::Box::new(gtk::Orientation::Vertical, 6);
            grupo.add_css_class("avisos-grupo");
            let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            cabecera.add_css_class("avisos-grupo-cabecera");
            cabecera.append(&icono_app(&primero.datos, 16));
            let nombre = gtk::Label::new(Some(&primero.datos.app));
            nombre.add_css_class("avisos-grupo-nombre");
            nombre.set_hexpand(true);
            nombre.set_xalign(0.0);
            cabecera.append(&nombre);
            let borrar = iconos::boton("cerrar", "Borrar las de esta app");
            borrar.add_css_class("aviso-cerrar");
            let (yo, ids) = (self.clone(), de_la_app.iter().map(|a| a.id).collect::<Vec<_>>());
            borrar.connect_clicked(move |_| {
                for id in &ids {
                    yo.cerrar(*id, 2);
                }
            });
            cabecera.append(&borrar);
            grupo.append(&cabecera);
            for aviso in de_la_app {
                grupo.append(&self.tarjeta(aviso, true));
            }
            caja.append(&grupo);
        }
    }

    fn pintar_no_molestar(&self) {
        let activo = ajustes::actuales().no_molestar;
        self.i.no_molestar.set_child(Some(&iconos::envuelto(if activo { "campana_no" } else { "campana" }, 16)));
        self.i.no_molestar.set_tooltip_text(Some(if activo { "No molestar: activado" } else { "No molestar" }));
        if activo {
            self.i.no_molestar.add_css_class("activo");
        } else {
            self.i.no_molestar.remove_css_class("activo");
        }
    }

    /// El reloj de la barra, que abre el centro, con cuántas notificaciones hay al lado.
    pub fn boton_reloj(&self, reloj: &gtk::Box) -> gtk::Button {
        let caja = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        caja.append(reloj);
        let insignia = gtk::Label::new(None);
        insignia.add_css_class("avisos-insignia");
        insignia.set_valign(gtk::Align::Center);
        let silencio = iconos::imagen("campana_no", 14);
        silencio.set_valign(gtk::Align::Center);
        caja.append(&insignia);
        caja.append(&silencio);
        let boton = gtk::Button::builder().child(&caja).build();
        boton.add_css_class("reloj-boton");
        let yo = self.clone();
        boton.connect_clicked(move |_| yo.alternar_centro());
        self.al_cambiar(move |cuantas, no_molestar| {
            insignia.set_label(&if cuantas > 9 { "9+".to_string() } else { cuantas.to_string() });
            insignia.set_visible(cuantas > 0 && !no_molestar);
            silencio.set_visible(no_molestar);
        });
        boton
    }
}

/// Una imagen que se ajusta al hueco (recortada para llenarlo), sin que su tamaño
/// real (una captura de 1920 píxeles) estire la notificación.
fn imagen_ajustada(imagen: &gdk::Texture, ancho: i32, alto: i32, ajuste: gtk::ContentFit) -> gtk::Widget {
    let foto = gtk::Picture::for_paintable(imagen);
    foto.set_content_fit(ajuste);
    foto.set_can_shrink(true);
    // Dentro de un desplazable sin barras: así no pide su tamaño natural
    let hueco = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::External)
        .propagate_natural_width(false)
        .propagate_natural_height(false)
        .child(&foto)
        .build();
    hueco.set_size_request(ancho, alto);
    hueco.set_can_target(false);
    hueco.upcast()
}

/// El icono de la app (o una campana si no tiene).
fn icono_app(datos: &Datos, tamano: i32) -> gtk::Widget {
    if let Some(nombre) = &datos.icono_kaze {
        return iconos::imagen(nombre, tamano).upcast();
    }
    match &datos.icono {
        Some(icono) => {
            let imagen = gtk::Image::from_gicon(icono);
            imagen.set_pixel_size(tamano);
            imagen.upcast()
        }
        None if datos.clave_app == "os.kaze" => {
            let imagen = iconos::imagen_app("configuracion", tamano);
            imagen.upcast()
        }
        None => iconos::imagen("campana", tamano).upcast(),
    }
}

/// "Ahora", "hace 5 min", "14:30" o "28/11 14:30".
fn texto_hora(hora: &glib::DateTime) -> String {
    let Ok(ahora) = glib::DateTime::now_local() else { return String::new() };
    let minutos = ahora.difference(hora).as_minutes();
    if minutos < 1 {
        "Ahora".into()
    } else if minutos < 60 {
        format!("hace {minutos} min")
    } else if ahora.ymd() == hora.ymd() {
        hora.format("%H:%M").map(|t| t.to_string()).unwrap_or_default()
    } else {
        hora.format("%d/%m %H:%M").map(|t| t.to_string()).unwrap_or_default()
    }
}
