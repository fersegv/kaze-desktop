//! La Bienvenida de Kaze: lo primero que ves al encender un Kaze OS recién instalado
//! (como la configuración inicial de Windows). A pantalla completa, sobre tu fondo
//! difuminado: idioma, región y hora, teclado, red, tu cuenta, privacidad, tema,
//! color y fondo, y apps.
//!
//! Tiene dos modos:
//! - **Configuración** (`KAZE_BIENVENIDA=1`): el primer arranque. Kaze OS entra solo
//!   con una cuenta temporal (`kaze-bienvenida`) y la shell no enseña nada más.
//!   Al terminar crea tu cuenta, pone idioma, teclado, hora y nombre del equipo, y
//!   `kaze-bienvenida-fin.service` se lleva tus ajustes a tu cuenta y vuelve a la
//!   pantalla de inicio de sesión.
//! - **Prueba**: desde Configuración (o `kaze-shell --bienvenida`), en tu sesión de
//!   siempre. Cambia tu apariencia y tu privacidad, e instala apps solo para ti; no
//!   toca tu cuenta ni el sistema.

pub(crate) mod datos;
pub(crate) mod sistema;
pub(crate) mod textos;

// Ojo: nunca cambiar un interruptor o una lista con `eleccion` prestada (su aviso
// de cambio vuelve a pedirla). Primero se lee el valor y luego se pone.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

use gtk::{gdk, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kaze_ipc::{AlineacionBarra, Fondo, Orden, Tema};

use crate::{ipc::Canal, widgets::ajustes::Id as Widget};
use textos::{T, t, tf};

/// Una página de un paso con sus piezas, una debajo de otra.
macro_rules! pagina {
    ($($pieza:expr),* $(,)?) => {{
        let pagina = gtk::Box::new(gtk::Orientation::Vertical, 10);
        pagina.add_css_class("bienvenida-pagina");
        $( pagina.append($pieza); )*
        pagina.upcast::<gtk::Widget>()
    }};
}

const LOGO: &[u8] = include_bytes!("../../recursos/logo.png");

thread_local! {
    /// Al volver a montar la Bienvenida en otro idioma, enseñar el idioma elegido en la lista
    static ENFOCAR_IDIOMA: Cell<bool> = const { Cell::new(false) };
}

/// Los iconos de Kaze a 128 px, para el lado izquierdo de cada paso.
const ILUSTRACIONES: &[(&str, &[u8])] = &[
    ("bolsa", include_bytes!("../../recursos/bienvenida/bolsa.png")),
    ("cohete", include_bytes!("../../recursos/bienvenida/cohete.png")),
    ("disco", include_bytes!("../../recursos/bienvenida/disco.png")),
    ("escudo", include_bytes!("../../recursos/bienvenida/escudo.png")),
    ("globo", include_bytes!("../../recursos/bienvenida/globo.png")),
    ("info", include_bytes!("../../recursos/bienvenida/info.png")),
    ("lista", include_bytes!("../../recursos/bienvenida/lista.png")),
    ("marca", include_bytes!("../../recursos/bienvenida/marca.png")),
    ("persona", include_bytes!("../../recursos/bienvenida/persona.png")),
    ("personalizar", include_bytes!("../../recursos/bienvenida/personalizar.png")),
    ("teclado", include_bytes!("../../recursos/bienvenida/teclado.png")),
    ("ubicacion", include_bytes!("../../recursos/bienvenida/ubicacion.png")),
    ("widgets", include_bytes!("../../recursos/bienvenida/widgets.png")),
    ("wifi_4", include_bytes!("../../recursos/bienvenida/wifi_4.png")),
];

pub(crate) fn ilustracion(nombre: &str) -> Option<gdk::Texture> {
    let (_, bytes) = ILUSTRACIONES.iter().find(|(n, _)| *n == nombre)?;
    gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes)).ok()
}

/// ¿Es el primer arranque (la sesión de la Bienvenida)?
pub fn en_configuracion() -> bool {
    std::env::var_os("KAZE_BIENVENIDA").is_some()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Modo {
    Configuracion,
    Prueba,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Paso {
    Idioma,
    Region,
    Teclado,
    Red,
    Cuenta,
    Privacidad,
    Personaliza,
    Escritorio,
    Apps,
    Resumen,
}

const PASOS: [Paso; 10] = [
    Paso::Idioma,
    Paso::Region,
    Paso::Teclado,
    Paso::Red,
    Paso::Cuenta,
    Paso::Privacidad,
    Paso::Personaliza,
    Paso::Escritorio,
    Paso::Apps,
    Paso::Resumen,
];

impl Paso {
    /// Su nombre corto (en "Paso 3 de 10 · Teclado").
    fn nombre(self) -> &'static str {
        t(match self {
            Paso::Idioma => T::NIdioma,
            Paso::Region => T::NRegion,
            Paso::Teclado => T::NTeclado,
            Paso::Red => T::NRed,
            Paso::Cuenta => T::NCuenta,
            Paso::Privacidad => T::NPrivacidad,
            Paso::Personaliza => T::NPersonaliza,
            Paso::Escritorio => T::NEscritorio,
            Paso::Apps => T::NApps,
            Paso::Resumen => T::NListo,
        })
    }

    fn icono(self) -> &'static str {
        match self {
            Paso::Idioma => "globo",
            Paso::Region => "ubicacion",
            Paso::Teclado => "teclado",
            Paso::Red => "wifi_4",
            Paso::Cuenta => "persona",
            Paso::Privacidad => "escudo",
            Paso::Personaliza => "personalizar",
            Paso::Escritorio => "widgets",
            Paso::Apps => "bolsa",
            Paso::Resumen => "lista",
        }
    }

    fn titulo(self) -> &'static str {
        t(match self {
            Paso::Idioma => T::TIdioma,
            Paso::Region => T::TRegion,
            Paso::Teclado => T::TTeclado,
            Paso::Red => T::TRed,
            Paso::Cuenta => T::TCuenta,
            Paso::Privacidad => T::TPrivacidad,
            Paso::Personaliza => T::TPersonaliza,
            Paso::Escritorio => T::TEscritorio,
            Paso::Apps => T::TApps,
            Paso::Resumen => T::TResumen,
        })
    }

    fn texto(self, modo: Modo) -> &'static str {
        t(match (self, modo) {
            (Paso::Idioma, _) => T::XIdioma,
            (Paso::Region, _) => T::XRegion,
            (Paso::Teclado, _) => T::XTeclado,
            (Paso::Red, _) => T::XRed,
            (Paso::Cuenta, Modo::Configuracion) => T::XCuenta,
            (Paso::Cuenta, Modo::Prueba) => T::XCuentaPrueba,
            (Paso::Privacidad, _) => T::XPrivacidad,
            (Paso::Personaliza, _) => T::XPersonaliza,
            (Paso::Escritorio, _) => T::XEscritorio,
            (Paso::Apps, _) => T::XApps,
            (Paso::Resumen, _) => T::XResumen,
        })
    }

    fn clave(self) -> &'static str {
        match self {
            Paso::Idioma => "idioma",
            Paso::Region => "region",
            Paso::Teclado => "teclado",
            Paso::Red => "red",
            Paso::Cuenta => "cuenta",
            Paso::Privacidad => "privacidad",
            Paso::Personaliza => "personaliza",
            Paso::Escritorio => "escritorio",
            Paso::Apps => "apps",
            Paso::Resumen => "resumen",
        }
    }
}

/// Todo lo elegido.
struct Eleccion {
    idioma: &'static str,
    pais: &'static str,
    zona: String,
    hora_automatica: bool,
    teclado: &'static str,
    /// Lo que se ha elegido a mano no se cambia solo al cambiar de idioma
    pais_tocado: bool,
    teclado_tocado: bool,
    nombre: String,
    usuario: String,
    clave: String,
    repetida: String,
    equipo: String,
    usuario_tocado: bool,
    equipo_tocado: bool,
    ubicacion: bool,
    avisos_bloqueo: bool,
    bloquear: bool,
    apps: Vec<&'static str>,
    /// Los widgets del escritorio
    widgets: Vec<Widget>,
    /// Cómo está la red (para el resumen)
    red: String,
}

impl Eleccion {
    fn nueva(modo: Modo) -> Self {
        let (idioma_actual, zona_actual, teclado_actual) = datos::actuales();
        let idioma = idioma_actual.as_deref().and_then(datos::idioma).unwrap_or(&datos::IDIOMAS[0]);
        let pais = zona_actual
            .as_deref()
            .and_then(|zona| datos::PAISES.iter().find(|p| p.zona == zona))
            .map(|p| p.codigo)
            .unwrap_or(idioma.pais);
        let zona = zona_actual
            .filter(|z| !z.starts_with("Etc/") && z != "UTC")
            .or_else(|| datos::pais(pais).map(|p| p.zona.to_string()))
            .unwrap_or_else(|| "Europe/Madrid".into());
        let teclado = teclado_actual
            .as_deref()
            .and_then(datos::teclado)
            .map(|t| t.clave)
            .unwrap_or(idioma.teclado);
        let prueba = modo == Modo::Prueba;
        Eleccion {
            idioma: idioma.codigo,
            pais,
            zona,
            hora_automatica: true,
            teclado,
            pais_tocado: false,
            teclado_tocado: false,
            nombre: String::new(),
            usuario: String::new(),
            clave: String::new(),
            repetida: String::new(),
            equipo: String::new(),
            usuario_tocado: false,
            equipo_tocado: false,
            ubicacion: sistema::leer_privacidad().ubicacion,
            avisos_bloqueo: crate::avisos::ajustes::actuales().en_bloqueo,
            // En tu sesión, lo que ya tengas; en un equipo nuevo, mejor que se bloquee
            bloquear: !prueba || crate::bloqueo::leer_ajustes().minutos.is_some(),
            apps: Vec::new(),
            widgets: crate::widgets::ajustes::actuales().activos,
            red: t(T::RedSin).into(),
        }
    }

    /// Lo que falta o está mal en la cuenta.
    fn problema_cuenta(&self) -> Option<&'static str> {
        if self.nombre.trim().is_empty() {
            return Some(t(T::ErrNombre));
        }
        if let Some(problema) = datos::problema_usuario(&self.usuario, datos::usuario_existe) {
            return Some(problema);
        }
        if self.clave.is_empty() {
            return Some(t(T::ErrClave));
        }
        if self.clave != self.repetida {
            return Some(t(T::ErrClaves));
        }
        None
    }

    fn equipo_final(&self) -> String {
        if self.equipo.trim().is_empty() {
            let nombre = self.nombre.split_whitespace().next().unwrap_or("Kaze");
            tf(T::PcDe, &[nombre])
        } else {
            self.equipo.trim().to_string()
        }
    }

    /// Los formatos (fecha, moneda…) de tu país, si el sistema los tiene y no son
    /// los de tu idioma: español de España viviendo en México → es_MX.
    fn formatos(&self) -> Option<String> {
        let lengua = self.idioma.split('_').next()?;
        let candidato = format!("{lengua}_{}", self.pais);
        if candidato == self.idioma {
            return None;
        }
        datos::idiomas_instalados()
            .filter(|lista| lista.iter().any(|l| l.contains('_')))?
            .contains(&candidato)
            .then_some(candidato)
    }
}

#[derive(Clone)]
pub struct Bienvenida {
    i: Rc<Interior>,
}

struct Interior {
    app: gtk::Application,
    canal: Canal,
    modo: Modo,
    avisos: Option<crate::avisos::Avisos>,
    eleccion: RefCell<Eleccion>,
    partes: RefCell<Option<Partes>>,
    paso: Cell<usize>,
    /// Lo que hay que repintar al entrar en cada paso
    al_mostrar: RefCell<Vec<(Paso, Repintar)>>,
    /// El teclado del sistema, para dejarlo como estaba al salir del modo prueba
    teclado_original: &'static str,
    /// No se ha podido crear la cuenta (el botón del final vuelve a ella)
    fallo: Cell<bool>,
}

type Repintar = Box<dyn Fn()>;

/// Las piezas que van cambiando.
struct Partes {
    ventana: gtk::ApplicationWindow,
    fondo: gtk::Picture,
    color: gtk::DrawingArea,
    color_fondo: Rc<Cell<(f64, f64, f64)>>,
    general: gtk::Stack,
    pila: gtk::Stack,
    dibujo: gtk::Image,
    titulo: gtk::Label,
    texto: gtk::Label,
    progreso: Vec<gtk::Box>,
    progreso_texto: gtk::Label,
    siguiente: gtk::Button,
    aviso: gtk::Label,
    fin: Fin,
}

/// La pantalla de "preparándolo todo".
struct Fin {
    dibujo: gtk::Image,
    girando: gtk::Spinner,
    titulo: gtk::Label,
    texto: gtk::Label,
    tareas: gtk::Box,
    boton: gtk::Button,
}

impl Bienvenida {
    pub fn nueva(app: &gtk::Application, canal: Canal, modo: Modo, avisos: Option<crate::avisos::Avisos>) -> Self {
        let eleccion = Eleccion::nueva(modo);
        let teclado_original = eleccion.teclado;
        // La Bienvenida empieza en el idioma que ya tenga el sistema
        textos::poner(textos::Lengua::de_idioma(eleccion.idioma));
        Bienvenida {
            i: Rc::new(Interior {
                app: app.clone(),
                canal,
                modo,
                avisos,
                eleccion: RefCell::new(eleccion),
                partes: RefCell::new(None),
                paso: Cell::new(0),
                al_mostrar: RefCell::new(Vec::new()),
                teclado_original,
                fallo: Cell::new(false),
            }),
        }
    }

    pub fn abierta(&self) -> bool {
        self.i.partes.borrow().is_some()
    }

    /// Enseña la Bienvenida desde el principio ("Hola").
    pub fn abrir(&self) {
        if self.i.partes.borrow().is_none() {
            let partes = self.construir(None);
            self.i.partes.replace(Some(partes));
            self.pintar_fondo(None);
        }
        let partes = self.i.partes.borrow();
        let Some(partes) = partes.as_ref() else { return };
        partes.general.set_visible_child_name("hola");
        partes.ventana.present();
    }

    /// Cierra el modo prueba (en el de configuración no se puede cerrar).
    fn cerrar(&self) {
        if self.i.modo != Modo::Prueba {
            return;
        }
        // El teclado vuelve a ser el del sistema
        let (distribucion, variante) = datos::partes_teclado(self.i.teclado_original);
        self.i.canal.enviar(&Orden::CambiarTeclado {
            distribucion: distribucion.into(),
            variante: variante.into(),
        });
        if let Some(partes) = self.i.partes.take() {
            partes.ventana.destroy();
        }
        self.i.al_mostrar.borrow_mut().clear();
    }

    /// Vuelve a montar todo en otro idioma (se queda lo elegido).
    fn reconstruir(&self) {
        let Some(ventana) = self.i.partes.borrow().as_ref().map(|p| p.ventana.clone()) else { return };
        self.i.al_mostrar.borrow_mut().clear();
        let partes = self.construir(Some(ventana));
        partes.general.set_transition_type(gtk::StackTransitionType::None);
        partes.general.set_visible_child_name("pasos");
        partes.general.set_transition_type(gtk::StackTransitionType::Crossfade);
        self.i.partes.replace(Some(partes));
        self.pintar_fondo(None);
    }

    // ───────────── La ventana ─────────────

    /// Monta la Bienvenida (en una ventana nueva, o en la de antes al cambiar de idioma).
    fn construir(&self, anterior: Option<gtk::ApplicationWindow>) -> Partes {
        let nueva = anterior.is_none();
        let ventana = anterior.unwrap_or_else(|| {
            let ventana = gtk::ApplicationWindow::new(&self.i.app);
            ventana.add_css_class("bienvenida");
            ventana.init_layer_shell();
            ventana.set_layer(Layer::Overlay);
            ventana.set_namespace(Some("kaze-bienvenida"));
            for borde in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
                ventana.set_anchor(borde, true);
            }
            ventana.set_exclusive_zone(-1);
            ventana.set_keyboard_mode(KeyboardMode::Exclusive);
            ventana
        });

        // Detrás: tu fondo difuminado (o tu color), con un velo encima
        let color_fondo = Rc::new(Cell::new((0.07, 0.07, 0.08)));
        let color = gtk::DrawingArea::new();
        let para_pintar = color_fondo.clone();
        color.set_draw_func(move |_, cairo, ancho, alto| {
            let (r, g, b) = para_pintar.get();
            cairo.set_source_rgb(r, g, b);
            cairo.rectangle(0.0, 0.0, ancho as f64, alto as f64);
            let _ = cairo.fill();
        });
        let fondo = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Cover)
            .can_shrink(true)
            .build();
        fondo.add_css_class("bienvenida-difuminado");
        let velo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        velo.add_css_class(if self.i.modo == Modo::Configuracion { "instalador-velo" } else { "bienvenida-velo" });

        let raiz = gtk::Overlay::new();
        raiz.set_child(Some(&color));
        raiz.add_overlay(&fondo);
        raiz.add_overlay(&velo);

        // La tarjeta del centro, con sus tres caras: hola, los pasos y el final
        let general = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(350)
            .build();
        // Tamaño fijo (como en Windows): lo de dentro se adapta, no la agranda
        let marco = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::External)
            .propagate_natural_width(false)
            .propagate_natural_height(false)
            .child(&general)
            .build();
        // En pantallas pequeñas (o con mucha escala), lo que quepa
        let (ancho, alto) = gdk::Display::default()
            .and_then(|pantalla| pantalla.monitors().item(0))
            .and_then(|monitor| monitor.downcast::<gdk::Monitor>().ok())
            .map(|monitor| (monitor.geometry().width(), monitor.geometry().height()))
            .unwrap_or((1920, 1080));
        marco.set_size_request(1000.min(ancho - 40).max(640), 620.min(alto - 40).max(480));
        let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 0);
        tarjeta.add_css_class("bienvenida-tarjeta");
        if self.i.modo == Modo::Configuracion {
            tarjeta.add_css_class("instalador-tarjeta");
        }
        tarjeta.set_halign(gtk::Align::Center);
        tarjeta.set_valign(gtk::Align::Center);
        tarjeta.set_overflow(gtk::Overflow::Hidden);
        tarjeta.append(&marco);
        raiz.add_overlay(&tarjeta);

        // En modo prueba: una etiqueta y una X para salir
        if self.i.modo == Modo::Prueba {
            let esquina = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            esquina.add_css_class("icono-blanco");
            esquina.set_halign(gtk::Align::End);
            esquina.set_valign(gtk::Align::Start);
            esquina.set_margin_top(18);
            esquina.set_margin_end(18);
            let etiqueta = gtk::Label::new(Some(t(T::ModoPrueba)));
            etiqueta.add_css_class("bienvenida-prueba");
            let salir = kaze_ui::iconos::boton("cerrar", t(T::Salir));
            salir.add_css_class("bienvenida-salir");
            let yo = self.clone();
            salir.connect_clicked(move |_| yo.cerrar());
            esquina.append(&etiqueta);
            esquina.append(&salir);
            raiz.add_overlay(&esquina);
        }
        // Esc también sale (en el modo prueba; la ventana es la misma al cambiar de idioma)
        if nueva && self.i.modo == Modo::Prueba {
            let teclas = gtk::EventControllerKey::new();
            let yo = self.clone();
            teclas.connect_key_pressed(move |_, tecla, _, _| {
                if tecla == gdk::Key::Escape {
                    yo.cerrar();
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
            ventana.add_controller(teclas);
        }

        general.add_named(&self.cara_hola(), Some("hola"));

        // Los pasos: a la izquierda el dibujo y la explicación; a la derecha lo que se elige
        let dibujo = gtk::Image::builder().pixel_size(72).build();
        dibujo.add_css_class("bienvenida-dibujo");
        let circulo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        circulo.add_css_class("bienvenida-circulo");
        circulo.set_halign(gtk::Align::Start);
        circulo.set_size_request(132, 132);
        dibujo.set_halign(gtk::Align::Center);
        dibujo.set_valign(gtk::Align::Center);
        dibujo.set_vexpand(true);
        circulo.append(&dibujo);
        let titulo = gtk::Label::new(None);
        titulo.add_css_class("bienvenida-titulo");
        titulo.set_xalign(0.0);
        titulo.set_wrap(true);
        let texto = gtk::Label::new(None);
        texto.add_css_class("bienvenida-texto");
        texto.set_xalign(0.0);
        texto.set_wrap(true);
        let lado = gtk::Box::new(gtk::Orientation::Vertical, 18);
        lado.add_css_class("bienvenida-lado");
        lado.set_size_request(340, -1);
        lado.set_valign(gtk::Align::Center);
        lado.append(&circulo);
        lado.append(&titulo);
        lado.append(&texto);

        let fila_progreso = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        fila_progreso.set_homogeneous(true);
        fila_progreso.add_css_class("bienvenida-progreso");
        let mut progreso = Vec::new();
        for _ in PASOS {
            let raya = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            raya.add_css_class("bienvenida-raya");
            fila_progreso.append(&raya);
            progreso.push(raya);
        }
        // "Paso 3 de 10 · Teclado"
        let progreso_texto = gtk::Label::new(None);
        progreso_texto.add_css_class("bienvenida-paso");
        progreso_texto.set_xalign(0.0);

        let pila = gtk::Stack::builder()
            .transition_duration(260)
            .vexpand(true)
            .hhomogeneous(true)
            .vhomogeneous(true)
            .build();
        for paso in PASOS {
            let pagina = match paso {
                Paso::Idioma => self.paso_idioma(),
                Paso::Region => self.paso_region(),
                Paso::Teclado => self.paso_teclado(),
                Paso::Red => self.paso_red(),
                Paso::Cuenta => self.paso_cuenta(),
                Paso::Privacidad => self.paso_privacidad(),
                Paso::Personaliza => self.paso_personaliza(),
                Paso::Apps => self.paso_apps(),
                Paso::Escritorio => self.paso_escritorio(),
                Paso::Resumen => self.paso_resumen(),
            };
            pila.add_named(&pagina, Some(paso.clave()));
        }

        let aviso = gtk::Label::new(None);
        aviso.add_css_class("bienvenida-aviso");
        aviso.set_hexpand(true);
        aviso.set_xalign(0.0);
        aviso.set_wrap(true);
        let atras = gtk::Button::with_label(t(T::Atras));
        atras.add_css_class("boton-secundario");
        atras.add_css_class("bienvenida-boton");
        let siguiente = gtk::Button::with_label(t(T::Siguiente));
        siguiente.add_css_class("boton-principal");
        siguiente.add_css_class("bienvenida-boton");
        let yo = self.clone();
        atras.connect_clicked(move |_| yo.mover(-1));
        let yo = self.clone();
        siguiente.connect_clicked(move |_| yo.mover(1));
        let abajo = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        abajo.add_css_class("bienvenida-abajo");
        abajo.append(&aviso);
        abajo.append(&atras);
        abajo.append(&siguiente);

        let derecha = gtk::Box::new(gtk::Orientation::Vertical, 0);
        derecha.add_css_class("bienvenida-derecha");
        derecha.set_hexpand(true);
        derecha.append(&fila_progreso);
        derecha.append(&progreso_texto);
        derecha.append(&pila);
        derecha.append(&abajo);

        let pasos = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        pasos.append(&lado);
        pasos.append(&derecha);
        general.add_named(&pasos, Some("pasos"));

        let fin = self.cara_fin();
        general.add_named(&fin.0, Some("fin"));

        ventana.set_child(Some(&raiz));
        ventana.set_default_widget(Some(&siguiente));
        Partes {
            ventana,
            fondo,
            color,
            color_fondo,
            general,
            pila,
            dibujo,
            titulo,
            texto,
            progreso,
            progreso_texto,
            siguiente,
            aviso,
            fin: fin.1,
        }
    }

    /// Tu fondo difuminado detrás de todo. Con `fondo`, uno recién elegido.
    fn pintar_fondo(&self, fondo: Option<&Fondo>) {
        let partes = self.i.partes.borrow();
        let Some(partes) = partes.as_ref() else { return };
        // En el primer arranque todavía no hay escritorio: el fondo de la instalación
        if self.i.modo == Modo::Configuracion {
            partes.fondo.set_paintable(crate::instalador::fondo().as_ref());
            partes.fondo.set_visible(true);
            return;
        }
        let textura = match fondo {
            Some(fondo) => crate::bloqueo::difuminar(fondo),
            None => crate::bloqueo::fondo_difuminado(),
        };
        partes.fondo.set_paintable(textura.as_ref());
        partes.fondo.set_visible(textura.is_some());
        let elegido = fondo.cloned().unwrap_or_else(fondo_guardado);
        if let Fondo::Color { rojo, verde, azul } = elegido {
            partes.color_fondo.set((rojo as f64 / 255.0, verde as f64 / 255.0, azul as f64 / 255.0));
        } else {
            partes.color_fondo.set((0.07, 0.07, 0.08));
        }
        partes.color.queue_draw();
    }

    // ───────────── Hola ─────────────

    fn cara_hola(&self) -> gtk::Widget {
        let caja = gtk::Box::new(gtk::Orientation::Vertical, 0);
        caja.add_css_class("bienvenida-hola");
        caja.set_valign(gtk::Align::Center);
        caja.set_halign(gtk::Align::Center);
        caja.set_vexpand(true);

        let logo = gtk::Image::builder().pixel_size(84).halign(gtk::Align::Center).build();
        if let Ok(textura) = gdk::Texture::from_bytes(&glib::Bytes::from_static(LOGO)) {
            logo.set_paintable(Some(&textura));
        }
        logo.add_css_class("bienvenida-logo");
        logo.add_css_class("logo-kaze");
        caja.append(&logo);

        // "Hola" en muchos idiomas, uno detrás de otro
        let saludos = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::SlideUp)
            .transition_duration(700)
            .build();
        saludos.add_css_class("bienvenida-saludos");
        for (indice, saludo) in datos::SALUDOS.iter().enumerate() {
            let etiqueta = gtk::Label::new(Some(saludo));
            etiqueta.add_css_class("bienvenida-saludo");
            saludos.add_named(&etiqueta, Some(&indice.to_string()));
        }
        caja.append(&saludos);
        let siguiente = Cell::new(1usize);
        let debil = saludos.downgrade();
        glib::timeout_add_local(Duration::from_millis(2200), move || {
            let Some(saludos) = debil.upgrade() else { return glib::ControlFlow::Break };
            let indice = siguiente.get();
            saludos.set_visible_child_name(&indice.to_string());
            siguiente.set((indice + 1) % datos::SALUDOS.len());
            glib::ControlFlow::Continue
        });

        let titulo = gtk::Label::new(Some(t(T::Bienvenida)));
        titulo.add_css_class("bienvenida-subtitulo");
        caja.append(&titulo);
        let texto = gtk::Label::new(Some(match self.i.modo {
            Modo::Configuracion => t(T::HolaTexto),
            Modo::Prueba => t(T::HolaPrueba),
        }));
        texto.add_css_class("bienvenida-texto");
        texto.set_wrap(true);
        texto.set_justify(gtk::Justification::Center);
        texto.set_max_width_chars(48);
        caja.append(&texto);

        let empezar = gtk::Button::with_label(t(T::Empezar));
        empezar.add_css_class("boton-principal");
        empezar.add_css_class("bienvenida-empezar");
        empezar.set_halign(gtk::Align::Center);
        let yo = self.clone();
        empezar.connect_clicked(move |_| {
            if let Some(partes) = yo.i.partes.borrow().as_ref() {
                partes.general.set_visible_child_name("pasos");
            }
            yo.ir(0, true);
        });
        caja.append(&empezar);
        caja.upcast()
    }

    // ───────────── Moverse entre pasos ─────────────

    fn mover(&self, cuanto: i32) {
        let actual = self.i.paso.get() as i32;
        if cuanto > 0 {
            // ¿Se puede seguir?
            if let Some(problema) = self.problema(PASOS[actual as usize]) {
                if let Some(partes) = self.i.partes.borrow().as_ref() {
                    partes.aviso.set_text(problema);
                }
                return;
            }
            if actual as usize == PASOS.len() - 1 {
                self.terminar();
                return;
            }
        }
        if actual + cuanto < 0 {
            // Desde el primer paso, "Atrás" vuelve al Hola
            if let Some(partes) = self.i.partes.borrow().as_ref() {
                partes.general.set_visible_child_name("hola");
            }
            return;
        }
        self.ir((actual + cuanto) as usize, cuanto > 0);
    }

    /// Lo que impide pasar del paso (solo la cuenta, y solo de verdad en el primer arranque).
    fn problema(&self, paso: Paso) -> Option<&'static str> {
        if paso == Paso::Cuenta && self.i.modo == Modo::Configuracion {
            return self.i.eleccion.borrow().problema_cuenta();
        }
        None
    }

    fn ir(&self, indice: usize, adelante: bool) {
        let indice = indice.min(PASOS.len() - 1);
        self.i.paso.set(indice);
        let paso = PASOS[indice];
        // Primero lo que se repinta (puede tocar la elección)
        for (cual, repintar) in self.i.al_mostrar.borrow().iter() {
            if *cual == paso {
                repintar();
            }
        }
        let partes = self.i.partes.borrow();
        let Some(partes) = partes.as_ref() else { return };
        partes.pila.set_transition_type(if adelante {
            gtk::StackTransitionType::SlideLeft
        } else {
            gtk::StackTransitionType::SlideRight
        });
        partes.pila.set_visible_child_name(paso.clave());
        partes.dibujo.set_paintable(ilustracion(paso.icono()).as_ref());
        partes.titulo.set_text(paso.titulo());
        partes.texto.set_text(paso.texto(self.i.modo));
        partes.aviso.set_text("");
        for (numero, caja) in partes.progreso.iter().enumerate() {
            caja.remove_css_class("hecho");
            caja.remove_css_class("actual");
            if numero < indice {
                caja.add_css_class("hecho");
            } else if numero == indice {
                caja.add_css_class("actual");
            }
        }
        partes.progreso_texto.set_text(&tf(
            T::PasoDe,
            &[&(indice + 1).to_string(), &PASOS.len().to_string(), paso.nombre()],
        ));
        partes.siguiente.set_label(t(if paso == Paso::Resumen { T::Terminar } else { T::Siguiente }));
        self.pintar_botones();
    }

    /// "Siguiente" se apaga si falta algo (en la cuenta).
    fn pintar_botones(&self) {
        let partes = self.i.partes.borrow();
        let Some(partes) = partes.as_ref() else { return };
        let paso = PASOS[self.i.paso.get()];
        partes.siguiente.set_sensitive(self.problema(paso).is_none());
        if self.problema(paso).is_none() {
            partes.aviso.set_text("");
        }
    }

    fn al_mostrar(&self, paso: Paso, repintar: impl Fn() + 'static) {
        self.i.al_mostrar.borrow_mut().push((paso, Box::new(repintar)));
    }

    // ───────────── Idioma ─────────────

    fn paso_idioma(&self) -> gtk::Widget {
        let lista = lista();
        let instalados = datos::idiomas_instalados().filter(|l| l.iter().any(|i| i.contains('_')));
        let mut filas = Vec::new();
        for idioma in datos::IDIOMAS {
            // Si el sistema no lo trae, no se ofrece (saldría en inglés)
            if let Some(instalados) = &instalados
                && !instalados.iter().any(|i| i == idioma.codigo)
                && idioma.codigo != "es_ES"
            {
                continue;
            }
            let (fila, marca) = fila_eleccion(idioma.nombre, "");
            lista.append(&fila);
            filas.push((idioma.codigo, fila, marca));
        }
        let filas = Rc::new(filas);
        let marcar = {
            let (filas, yo) = (filas.clone(), self.clone());
            move || {
                let elegido = yo.i.eleccion.borrow().idioma;
                for (codigo, fila, marca) in filas.iter() {
                    marca.set_visible(*codigo == elegido);
                    if *codigo == elegido {
                        // Recién cambiado el idioma: que la lista siga donde estaba
                        if ENFOCAR_IDIOMA.with(|e| e.replace(false)) {
                            let fila = fila.clone();
                            glib::idle_add_local_once(move || {
                                fila.grab_focus();
                            });
                        }
                        fila.add_css_class("elegida");
                    } else {
                        fila.remove_css_class("elegida");
                    }
                }
            }
        };
        let yo = self.clone();
        let para_marcar = marcar.clone();
        let para_filas = filas.clone();
        lista.connect_row_activated(move |_, fila| {
            let Some((codigo, _, _)) = para_filas.iter().find(|(_, f, _)| f == fila) else { return };
            let Some(idioma) = datos::idioma(codigo) else { return };
            {
                let mut eleccion = yo.i.eleccion.borrow_mut();
                eleccion.idioma = idioma.codigo;
                // Se proponen el país y el teclado del idioma (si no se han tocado)
                if !eleccion.pais_tocado {
                    eleccion.pais = idioma.pais;
                    if let Some(pais) = datos::pais(idioma.pais) {
                        eleccion.zona = pais.zona.into();
                    }
                }
                if !eleccion.teclado_tocado {
                    eleccion.teclado = idioma.teclado;
                }
            }
            para_marcar();
            // La Bienvenida cambia a ese idioma al momento (fuera de esta señal: se
            // vuelve a montar todo, también esta lista)
            let lengua = textos::Lengua::de_idioma(idioma.codigo);
            if lengua != textos::actual() {
                let yo = yo.clone();
                glib::idle_add_local_once(move || {
                    textos::poner(lengua);
                    ENFOCAR_IDIOMA.with(|e| e.set(true));
                    yo.reconstruir();
                    yo.ir(0, true);
                });
            }
        });
        self.al_mostrar(Paso::Idioma, marcar);
        pagina!(&desplazable(&lista))
    }

    // ───────────── Región y hora ─────────────

    fn paso_region(&self) -> gtk::Widget {
        let buscar = gtk::SearchEntry::builder().placeholder_text(t(T::BuscarPais)).build();
        buscar.add_css_class("bienvenida-buscar");
        let lista = lista();
        let mut filas = Vec::new();
        for pais in datos::PAISES {
            let (fila, marca) = fila_eleccion(textos::pais(pais.codigo), "");
            lista.append(&fila);
            filas.push((pais.codigo, fila, marca));
        }
        let filas = Rc::new(filas);
        let texto_buscado = Rc::new(RefCell::new(String::new()));
        {
            let (filas, texto) = (filas.clone(), texto_buscado.clone());
            lista.set_filter_func(move |fila| {
                let buscado = texto.borrow();
                filas
                    .iter()
                    .find(|(_, f, _)| f == fila)
                    .and_then(|(codigo, _, _)| datos::pais(codigo))
                    .is_none_or(|pais| kaze_ui::formato::contiene(textos::pais(pais.codigo), &buscado))
            });
        }
        let para_filtrar = lista.clone();
        buscar.connect_search_changed(move |entrada| {
            texto_buscado.replace(entrada.text().to_string());
            para_filtrar.invalidate_filter();
        });
        let desplazable = desplazable(&lista);
        desplazable.set_min_content_height(180);

        // Zona horaria (si el país tiene varias) y hora automática
        let zonas = gtk::StringList::new(&[]);
        let desplegable = gtk::DropDown::builder().model(&zonas).build();
        desplegable.add_css_class("bienvenida-desplegable");
        let ids_zonas: Rc<RefCell<Vec<String>>> = Rc::default();
        let fila_zona = fila_tarjeta("reloj", t(T::ZonaHoraria), "", &desplegable);
        let automatica = gtk::Switch::builder().valign(gtk::Align::Center).build();
        let fila_auto = fila_tarjeta("actualizar", t(T::HoraAuto), t(T::HoraAutoDetalle), &automatica);
        let ahora = gtk::Label::new(None);
        ahora.add_css_class("bienvenida-ahora");
        ahora.set_xalign(0.0);

        let pintando = Rc::new(Cell::new(false));
        let pintar_zonas = {
            let (yo, zonas, desplegable, ids, pintando) =
                (self.clone(), zonas.clone(), desplegable.clone(), ids_zonas.clone(), pintando.clone());
            move || {
                pintando.set(true);
                let (pais, zona) = {
                    let e = yo.i.eleccion.borrow();
                    (e.pais, e.zona.clone())
                };
                let lista = datos::zonas_de(pais);
                zonas.splice(0, zonas.n_items(), &[]);
                for z in &lista {
                    zonas.append(&format!("{} {}", desfase(&z.id), z.nombre));
                }
                let posicion = lista.iter().position(|z| z.id == zona).unwrap_or(0);
                desplegable.set_selected(posicion as u32);
                desplegable.set_sensitive(lista.len() > 1);
                if let Some(z) = lista.get(posicion) {
                    yo.i.eleccion.borrow_mut().zona = z.id.clone();
                }
                ids.replace(lista.into_iter().map(|z| z.id).collect());
                pintando.set(false);
            }
        };
        let pintar_hora = {
            let (yo, ahora) = (self.clone(), ahora.clone());
            move || {
                let zona = yo.i.eleccion.borrow().zona.clone();
                ahora.set_text(&hora_en(&zona));
            }
        };
        {
            let (yo, ids, pintando, pintar_hora) = (self.clone(), ids_zonas.clone(), pintando.clone(), pintar_hora.clone());
            desplegable.connect_selected_notify(move |d| {
                if pintando.get() {
                    return;
                }
                if let Some(id) = ids.borrow().get(d.selected() as usize) {
                    yo.i.eleccion.borrow_mut().zona = id.clone();
                }
                pintar_hora();
            });
        }
        {
            let yo = self.clone();
            automatica.connect_active_notify(move |s| yo.i.eleccion.borrow_mut().hora_automatica = s.is_active());
        }
        // La hora se mueve
        {
            let (debil, pintar_hora) = (ahora.downgrade(), pintar_hora.clone());
            glib::timeout_add_seconds_local(5, move || {
                if debil.upgrade().is_none() {
                    return glib::ControlFlow::Break;
                }
                pintar_hora();
                glib::ControlFlow::Continue
            });
        }

        let marcar = {
            let (filas, yo) = (filas.clone(), self.clone());
            move || {
                let elegido = yo.i.eleccion.borrow().pais;
                for (codigo, fila, marca) in filas.iter() {
                    marca.set_visible(*codigo == elegido);
                    if *codigo == elegido {
                        fila.add_css_class("elegida");
                    } else {
                        fila.remove_css_class("elegida");
                    }
                }
            }
        };
        {
            let (yo, filas, marcar, pintar_zonas, pintar_hora) =
                (self.clone(), filas.clone(), marcar.clone(), pintar_zonas.clone(), pintar_hora.clone());
            lista.connect_row_activated(move |_, fila| {
                let Some((codigo, _, _)) = filas.iter().find(|(_, f, _)| f == fila) else { return };
                let Some(pais) = datos::pais(codigo) else { return };
                {
                    let mut eleccion = yo.i.eleccion.borrow_mut();
                    eleccion.pais = pais.codigo;
                    eleccion.zona = pais.zona.into();
                    eleccion.pais_tocado = true;
                }
                marcar();
                pintar_zonas();
                pintar_hora();
            });
        }
        {
            let (yo, automatica, lista_para_ver, filas) = (self.clone(), automatica.clone(), lista.clone(), filas.clone());
            self.al_mostrar(Paso::Region, move || {
                marcar();
                pintar_zonas();
                pintar_hora();
                let activa = yo.i.eleccion.borrow().hora_automatica;
                automatica.set_active(activa);
                // Que se vea el país elegido
                let elegido = yo.i.eleccion.borrow().pais;
                if let Some((_, fila, _)) = filas.iter().find(|(c, _, _)| *c == elegido) {
                    let (fila, lista) = (fila.clone(), lista_para_ver.clone());
                    glib::idle_add_local_once(move || {
                        lista.select_row(Some(&fila));
                        fila.grab_focus();
                        lista.unselect_all();
                    });
                }
            });
        }
        let _ = &fila_auto;
        pagina!(&buscar, &desplazable, &fila_zona, &fila_auto, &ahora)
    }

    // ───────────── Teclado ─────────────

    fn paso_teclado(&self) -> gtk::Widget {
        let lista = lista();
        let mut filas = Vec::new();
        for teclado in datos::TECLADOS {
            let (fila, marca) = fila_eleccion(textos::teclado(teclado.clave), teclado.pista);
            lista.append(&fila);
            filas.push((teclado.clave, fila, marca));
        }
        let filas = Rc::new(filas);
        let prueba = gtk::Entry::builder()
            .placeholder_text(t(T::TecladoPrueba))
            .build();
        prueba.add_css_class("bienvenida-campo");
        let marcar = {
            let (filas, yo) = (filas.clone(), self.clone());
            move || {
                let elegido = yo.i.eleccion.borrow().teclado;
                for (clave, fila, marca) in filas.iter() {
                    marca.set_visible(*clave == elegido);
                    if *clave == elegido {
                        fila.add_css_class("elegida");
                    } else {
                        fila.remove_css_class("elegida");
                    }
                }
            }
        };
        {
            let (yo, filas, marcar, prueba) = (self.clone(), filas.clone(), marcar.clone(), prueba.clone());
            lista.connect_row_activated(move |_, fila| {
                let Some((clave, _, _)) = filas.iter().find(|(_, f, _)| f == fila) else { return };
                {
                    let mut eleccion = yo.i.eleccion.borrow_mut();
                    eleccion.teclado = clave;
                    eleccion.teclado_tocado = true;
                }
                yo.poner_teclado();
                marcar();
                // Directo a probarlo
                prueba.grab_focus();
            });
        }
        {
            let yo = self.clone();
            self.al_mostrar(Paso::Teclado, move || {
                marcar();
                yo.poner_teclado();
            });
        }
        let nota = nota(t(T::TecladoNota));
        pagina!(&desplazable(&lista), &prueba, &nota)
    }

    /// El teclado elegido, ya mismo (sin tocar el del sistema).
    fn poner_teclado(&self) {
        let clave = self.i.eleccion.borrow().teclado;
        let (distribucion, variante) = datos::partes_teclado(clave);
        self.i.canal.enviar(&Orden::CambiarTeclado {
            distribucion: distribucion.into(),
            variante: variante.into(),
        });
    }

    // ───────────── Red ─────────────

    fn paso_red(&self) -> gtk::Widget {
        use crate::centro::servicios;

        let estado_icono = kaze_ui::iconos::imagen("red_no", 24);
        let estado_titulo = gtk::Label::new(Some(t(T::RedMirando)));
        estado_titulo.set_xalign(0.0);
        let estado_detalle = nota("");
        let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
        textos.set_hexpand(true);
        textos.append(&estado_titulo);
        textos.append(&estado_detalle);
        let actualizar = kaze_ui::iconos::boton("actualizar", t(T::RedBuscar));
        actualizar.add_css_class("bienvenida-icono-boton");
        let estado = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        estado.add_css_class("ajustes-tarjeta");
        estado.add_css_class("bienvenida-estado-red");
        estado.append(&estado_icono);
        estado.append(&textos);
        estado.append(&actualizar);

        let redes = lista();
        let desplazable = desplazable(&redes);
        let titulo_redes = subtitulo(t(T::RedWifis));

        // Para conectarse: contraseña debajo de la lista
        let nombre_red = gtk::Label::new(None);
        nombre_red.set_xalign(0.0);
        let clave = gtk::PasswordEntry::builder()
            .show_peek_icon(true)
            .placeholder_text(t(T::RedClave))
            .activates_default(false)
            .hexpand(true)
            .build();
        clave.add_css_class("bienvenida-campo");
        let conectar = gtk::Button::with_label(t(T::RedConectar));
        conectar.add_css_class("boton-principal");
        let fila_clave = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        fila_clave.append(&clave);
        fila_clave.append(&conectar);
        let error = gtk::Label::new(None);
        error.add_css_class("bienvenida-aviso");
        error.set_xalign(0.0);
        error.set_wrap(true);
        let caja_clave = gtk::Box::new(gtk::Orientation::Vertical, 8);
        caja_clave.add_css_class("ajustes-tarjeta");
        caja_clave.append(&nombre_red);
        caja_clave.append(&fila_clave);
        caja_clave.append(&error);
        let revelar = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideDown)
            .child(&caja_clave)
            .build();

        let elegida: Rc<RefCell<Option<servicios::RedWifi>>> = Rc::default();
        let lista_redes: Rc<RefCell<Vec<servicios::RedWifi>>> = Rc::default();

        // Pinta cómo está la red y la lista de wifis
        let pintar: Rc<dyn Fn(bool)> = {
            let (yo, estado_icono, estado_titulo, estado_detalle, redes, titulo_redes, desplazable, lista_redes) = (
                self.clone(),
                estado_icono.clone(),
                estado_titulo.clone(),
                estado_detalle.clone(),
                redes.clone(),
                titulo_redes.clone(),
                desplazable.clone(),
                lista_redes.clone(),
            );
            Rc::new(move |buscar: bool| {
                let (yo, estado_icono, estado_titulo, estado_detalle, redes, titulo_redes, desplazable, lista_redes) = (
                    yo.clone(),
                    estado_icono.clone(),
                    estado_titulo.clone(),
                    estado_detalle.clone(),
                    redes.clone(),
                    titulo_redes.clone(),
                    desplazable.clone(),
                    lista_redes.clone(),
                );
                glib::spawn_future_local(async move {
                    let red = servicios::leer_red().await;
                    kaze_ui::iconos::poner(&estado_icono, &red.icono());
                    let (titulo, detalle) = match (&red.wifi, red.cable) {
                        (Some(nombre), _) => (tf(T::RedConectadoA, &[nombre]), t(T::RedPerfecto).to_string()),
                        (None, true) => (t(T::RedCable).into(), t(T::RedPerfecto).into()),
                        _ if !red.disponible => {
                            (t(T::RedNoSeVe).into(), t(T::RedLuego).into())
                        }
                        _ if red.hay_wifi() => (t(T::RedSin).into(), t(T::RedElige).into()),
                        _ => (t(T::RedSin).into(), t(T::RedSinNada).into()),
                    };
                    estado_titulo.set_text(&titulo);
                    estado_detalle.set_text(&detalle);
                    yo.i.eleccion.borrow_mut().red = titulo;
                    titulo_redes.set_visible(red.hay_wifi());
                    desplazable.set_visible(red.hay_wifi());
                    if !red.hay_wifi() {
                        return;
                    }
                    if !red.wifi_encendido {
                        let _ = servicios::encender_wifi(true).await;
                    }
                    let lista = servicios::redes_wifi(buscar).await;
                    while let Some(fila) = redes.first_child() {
                        redes.remove(&fila);
                    }
                    for wifi in &lista {
                        let caja = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                        caja.append(&kaze_ui::iconos::imagen(&format!("wifi_{}", servicios::nivel_senal(wifi.senal)), 20));
                        let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
                        textos.set_hexpand(true);
                        let nombre = gtk::Label::new(Some(&wifi.nombre));
                        nombre.set_xalign(0.0);
                        textos.append(&nombre);
                        let detalle = match (wifi.conectada, wifi.segura) {
                            (true, _) => t(T::WifiConectada),
                            (false, true) => t(T::WifiProtegida),
                            (false, false) => t(T::WifiAbierta),
                        };
                        textos.append(&nota(detalle));
                        caja.append(&textos);
                        if wifi.segura {
                            caja.append(&kaze_ui::iconos::imagen("candado", 16));
                        }
                        let fila = gtk::ListBoxRow::builder().child(&caja).build();
                        if wifi.conectada {
                            fila.add_css_class("elegida");
                        }
                        redes.append(&fila);
                    }
                    lista_redes.replace(lista);
                });
            })
        };

        {
            let pintar = pintar.clone();
            actualizar.connect_clicked(move |_| pintar(true));
        }
        // Conectar a la red elegida
        let probar: Rc<dyn Fn(Option<String>)> = {
            let (elegida, error, conectar, pintar, revelar, clave) =
                (elegida.clone(), error.clone(), conectar.clone(), pintar.clone(), revelar.clone(), clave.clone());
            Rc::new(move |contrasena: Option<String>| {
                let Some(wifi) = elegida.borrow().clone() else { return };
                let (error, conectar, pintar, revelar, clave) =
                    (error.clone(), conectar.clone(), pintar.clone(), revelar.clone(), clave.clone());
                error.set_text(t(T::RedConectando));
                conectar.set_sensitive(false);
                glib::spawn_future_local(async move {
                    let resultado = servicios::conectar_wifi(&wifi.nombre, contrasena.as_deref(), wifi.conocida).await;
                    conectar.set_sensitive(true);
                    match resultado {
                        Ok(_) => {
                            error.set_text("");
                            clave.set_text("");
                            revelar.set_reveal_child(false);
                        }
                        Err(fallo) if servicios::falta_contrasena(&fallo) => {
                            revelar.set_reveal_child(true);
                            error.set_text(if contrasena.is_some() { t(T::RedClaveMal) } else { "" });
                            clave.grab_focus();
                        }
                        Err(_) => error.set_text(t(T::RedFallo)),
                    }
                    pintar(false);
                });
            })
        };
        {
            let (elegida, lista_redes, revelar, nombre_red, probar, clave, error) = (
                elegida.clone(),
                lista_redes.clone(),
                revelar.clone(),
                nombre_red.clone(),
                probar.clone(),
                clave.clone(),
                error.clone(),
            );
            redes.connect_row_activated(move |_, fila| {
                let Some(wifi) = lista_redes.borrow().get(fila.index().max(0) as usize).cloned() else { return };
                if wifi.conectada {
                    return;
                }
                elegida.replace(Some(wifi.clone()));
                nombre_red.set_text(&tf(T::RedConectarA, &[&wifi.nombre]));
                error.set_text("");
                if wifi.segura && !wifi.conocida {
                    revelar.set_reveal_child(true);
                    clave.grab_focus();
                } else {
                    revelar.set_reveal_child(false);
                    probar(None);
                }
            });
        }
        {
            let (para_boton, clave_c) = (probar.clone(), clave.clone());
            conectar.connect_clicked(move |_| para_boton(Some(clave_c.text().to_string())));
            clave.connect_activate(move |entrada| probar(Some(entrada.text().to_string())));
        }
        self.al_mostrar(Paso::Red, move || pintar(false));
        pagina!(&estado, &titulo_redes, &desplazable, &revelar)
    }

    // ───────────── Cuenta ─────────────

    fn paso_cuenta(&self) -> gtk::Widget {
        let pagina = gtk::Box::new(gtk::Orientation::Vertical, 10);
        pagina.add_css_class("bienvenida-pagina");
        if self.i.modo == Modo::Prueba {
            let aviso = gtk::Label::new(Some(t(T::CuentaCinta)));
            aviso.add_css_class("bienvenida-cinta");
            aviso.set_xalign(0.0);
            pagina.append(&aviso);
        }

        // Tu inicial en un círculo, que va cambiando según escribes
        let circulo = gtk::DrawingArea::new();
        circulo.set_content_width(64);
        circulo.set_content_height(64);
        circulo.set_draw_func(move |_, cairo, ancho, alto| {
            let (ancho, alto) = (ancho as f64, alto as f64);
            let (r, g, b) = kaze_ui::tema::apariencia_actual().acento.rgb(kaze_ui::tema::actual());
            cairo.arc(ancho / 2.0, alto / 2.0, ancho.min(alto) / 2.0, 0.0, std::f64::consts::TAU);
            cairo.set_source_rgb(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
            let _ = cairo.fill();
        });
        let inicial = gtk::Label::new(None);
        inicial.add_css_class("bienvenida-inicial");
        let avatar = gtk::Overlay::new();
        avatar.set_child(Some(&circulo));
        avatar.add_overlay(&inicial);
        avatar.set_valign(gtk::Align::Center);

        let nombre = campo(t(T::TuNombre), t(T::EjNombre));
        let usuario = campo(t(T::Usuario), t(T::EjUsuario));
        let clave = gtk::PasswordEntry::builder().show_peek_icon(true).placeholder_text(t(T::Clave)).build();
        clave.add_css_class("bienvenida-campo");
        let repetida = gtk::PasswordEntry::builder()
            .show_peek_icon(true)
            .placeholder_text(t(T::Repite))
            .activates_default(true)
            .build();
        repetida.add_css_class("bienvenida-campo");
        let equipo = campo(t(T::Equipo), &tf(T::PcDe, &["…"]));

        let fuerza = gtk::LevelBar::builder().min_value(0.0).max_value(3.0).mode(gtk::LevelBarMode::Discrete).build();
        fuerza.add_css_class("bienvenida-fuerza");
        fuerza.set_hexpand(true);
        let fuerza_texto = nota("");
        fuerza_texto.set_width_chars(10);
        let fila_fuerza = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        fila_fuerza.append(&fuerza);
        fila_fuerza.append(&fuerza_texto);

        let nota_usuario = nota(t(T::NotaUsuario));
        let nota_equipo = nota("");

        let arriba = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        let columna = gtk::Box::new(gtk::Orientation::Vertical, 6);
        columna.set_hexpand(true);
        columna.append(&etiqueta(t(T::TuNombre)));
        columna.append(&nombre);
        arriba.append(&avatar);
        arriba.append(&columna);

        let rejilla = gtk::Grid::builder().column_spacing(14).row_spacing(6).build();
        rejilla.attach(&etiqueta(t(T::Usuario)), 0, 0, 1, 1);
        rejilla.attach(&usuario, 0, 1, 1, 1);
        rejilla.attach(&nota_usuario, 0, 2, 1, 1);
        rejilla.attach(&etiqueta(t(T::Equipo)), 1, 0, 1, 1);
        rejilla.attach(&equipo, 1, 1, 1, 1);
        rejilla.attach(&nota_equipo, 1, 2, 1, 1);
        rejilla.attach(&etiqueta(t(T::Clave)), 0, 3, 1, 1);
        rejilla.attach(&clave, 0, 4, 1, 1);
        rejilla.attach(&fila_fuerza, 0, 5, 1, 1);
        rejilla.attach(&etiqueta(t(T::Repite)), 1, 3, 1, 1);
        rejilla.attach(&repetida, 1, 4, 1, 1);
        for hijo in [&usuario, &equipo] {
            hijo.set_hexpand(true);
        }
        rejilla.set_column_homogeneous(true);
        pagina.append(&arriba);
        pagina.append(&rejilla);
        let recuerda = nota(t(T::Apuntala));
        recuerda.set_margin_top(4);
        pagina.append(&recuerda);

        // Escribiendo por código no cuenta como "tocado a mano"
        let por_codigo = Rc::new(Cell::new(false));
        let pintar = {
            let (yo, inicial, avatar, nota_equipo, fuerza, fuerza_texto) =
                (self.clone(), inicial.clone(), avatar.clone(), nota_equipo.clone(), fuerza.clone(), fuerza_texto.clone());
            move || {
                let e = yo.i.eleccion.borrow();
                inicial.set_text(&e.nombre.trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default());
                avatar.queue_draw();
                nota_equipo.set_text(&tf(T::NotaEquipo, &[&datos::nombre_red(&e.equipo_final())]));
                let (nivel, texto) = datos::fuerza_clave(&e.clave);
                fuerza.set_value(nivel as f64);
                fuerza_texto.set_text(texto);
                drop(e);
                yo.pintar_botones();
                // El problema se dice cuando ya se ha empezado a rellenar
                let e = yo.i.eleccion.borrow();
                if let Some(partes) = yo.i.partes.borrow().as_ref() {
                    let empezado = !e.nombre.is_empty() || !e.clave.is_empty();
                    let problema = if empezado { e.problema_cuenta() } else { None };
                    partes.aviso.set_text(problema.unwrap_or(""));
                }
            }
        };
        {
            let (yo, usuario, equipo, pintar, por_codigo) = (self.clone(), usuario.clone(), equipo.clone(), pintar.clone(), por_codigo.clone());
            nombre.connect_changed(move |entrada| {
                let texto = entrada.text().to_string();
                let (nuevo_usuario, nuevo_equipo) = {
                    let mut e = yo.i.eleccion.borrow_mut();
                    e.nombre = texto.clone();
                    let u = (!e.usuario_tocado).then(|| datos::usuario_desde_nombre(&texto));
                    let q = (!e.equipo_tocado).then(|| {
                        let primero = texto.split_whitespace().next().unwrap_or("");
                        if primero.is_empty() { String::new() } else { tf(T::PcDe, &[primero]) }
                    });
                    (u, q)
                };
                por_codigo.set(true);
                if let Some(u) = nuevo_usuario {
                    usuario.set_text(&u);
                }
                if let Some(q) = nuevo_equipo {
                    equipo.set_text(&q);
                }
                por_codigo.set(false);
                pintar();
            });
        }
        {
            let (yo, pintar, por_codigo) = (self.clone(), pintar.clone(), por_codigo.clone());
            usuario.connect_changed(move |entrada| {
                {
                    let mut e = yo.i.eleccion.borrow_mut();
                    e.usuario = entrada.text().to_string();
                    if !por_codigo.get() {
                        e.usuario_tocado = !e.usuario.is_empty();
                    }
                }
                pintar();
            });
        }
        {
            let (yo, pintar, por_codigo) = (self.clone(), pintar.clone(), por_codigo.clone());
            equipo.connect_changed(move |entrada| {
                {
                    let mut e = yo.i.eleccion.borrow_mut();
                    e.equipo = entrada.text().to_string();
                    if !por_codigo.get() {
                        e.equipo_tocado = !e.equipo.is_empty();
                    }
                }
                pintar();
            });
        }
        {
            let (yo, pintar) = (self.clone(), pintar.clone());
            clave.connect_changed(move |entrada| {
                yo.i.eleccion.borrow_mut().clave = entrada.text().to_string();
                pintar();
            });
        }
        {
            let (yo, pintar) = (self.clone(), pintar.clone());
            repetida.connect_changed(move |entrada| {
                yo.i.eleccion.borrow_mut().repetida = entrada.text().to_string();
                pintar();
            });
        }
        {
            let (yo, nombre, pintar, por_codigo) = (self.clone(), nombre.clone(), pintar.clone(), por_codigo.clone());
            let (usuario, equipo, clave, repetida) = (usuario.clone(), equipo.clone(), clave.clone(), repetida.clone());
            self.al_mostrar(Paso::Cuenta, move || {
                // Lo ya escrito (al volver a montar en otro idioma, los campos salen vacíos)
                let (n, u, q, c, r) = {
                    let e = yo.i.eleccion.borrow();
                    (e.nombre.clone(), e.usuario.clone(), e.equipo.clone(), e.clave.clone(), e.repetida.clone())
                };
                por_codigo.set(true);
                for (campo, texto) in [(nombre.upcast_ref::<gtk::Editable>(), &n), (usuario.upcast_ref(), &u), (equipo.upcast_ref(), &q)] {
                    if campo.text() != texto.as_str() {
                        campo.set_text(texto);
                    }
                }
                for (campo, texto) in [(&clave, &c), (&repetida, &r)] {
                    if campo.text() != texto.as_str() {
                        campo.set_text(texto);
                    }
                }
                por_codigo.set(false);
                pintar();
                let nombre = nombre.clone();
                glib::idle_add_local_once(move || {
                    nombre.grab_focus();
                });
            });
        }
        pagina.upcast()
    }

    // ───────────── Privacidad ─────────────

    fn paso_privacidad(&self) -> gtk::Widget {
        let ubicacion = gtk::Switch::builder().valign(gtk::Align::Center).build();
        let avisos = gtk::Switch::builder().valign(gtk::Align::Center).build();
        let bloquear = gtk::Switch::builder().valign(gtk::Align::Center).build();
        let fila_ubicacion = fila_tarjeta(
            "ubicacion",
            t(T::PrivUbicacion),
            t(T::PrivUbicacionTexto),
            &ubicacion,
        );
        let fila_avisos = fila_tarjeta(
            "campana",
            t(T::PrivAvisos),
            t(T::PrivAvisosTexto),
            &avisos,
        );
        let fila_bloquear = fila_tarjeta(
            "candado",
            t(T::PrivBloquear),
            t(T::PrivBloquearTexto),
            &bloquear,
        );
        let escudo = kaze_ui::iconos::imagen("escudo", 20);
        let compromiso = gtk::Label::new(Some(
            t(T::PrivCompromiso),
        ));
        compromiso.set_wrap(true);
        compromiso.set_xalign(0.0);
        compromiso.set_hexpand(true);
        let fila_compromiso = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        fila_compromiso.add_css_class("bienvenida-compromiso");
        fila_compromiso.append(&escudo);
        fila_compromiso.append(&compromiso);

        {
            let yo = self.clone();
            ubicacion.connect_active_notify(move |s| yo.i.eleccion.borrow_mut().ubicacion = s.is_active());
            let yo = self.clone();
            avisos.connect_active_notify(move |s| yo.i.eleccion.borrow_mut().avisos_bloqueo = s.is_active());
            let yo = self.clone();
            bloquear.connect_active_notify(move |s| yo.i.eleccion.borrow_mut().bloquear = s.is_active());
        }
        {
            let yo = self.clone();
            self.al_mostrar(Paso::Privacidad, move || {
                let (u, a, b) = {
                    let e = yo.i.eleccion.borrow();
                    (e.ubicacion, e.avisos_bloqueo, e.bloquear)
                };
                ubicacion.set_active(u);
                avisos.set_active(a);
                bloquear.set_active(b);
            });
        }
        pagina!(&fila_ubicacion, &fila_avisos, &fila_bloquear, &fila_compromiso)
    }

    // ───────────── Personaliza ─────────────

    fn paso_personaliza(&self) -> gtk::Widget {
        // Claro u oscuro
        let fila_temas = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let mut temas = Vec::new();
        for (tema, nombre) in [(Tema::Oscuro, t(T::Oscuro)), (Tema::Claro, t(T::Claro))] {
            let foto = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).can_shrink(true).build();
            if let Some(mini) = crate::personalizar::mini_kaze(tema) {
                foto.set_paintable(Some(&mini));
            }
            let hueco = gtk::Box::new(gtk::Orientation::Vertical, 0);
            hueco.set_size_request(168, 84);
            let marco = gtk::Overlay::new();
            marco.add_css_class("ficha-marco");
            marco.set_overflow(gtk::Overflow::Hidden);
            marco.set_child(Some(&hueco));
            marco.add_overlay(&foto);
            let caja = gtk::Box::new(gtk::Orientation::Vertical, 6);
            caja.append(&marco);
            caja.append(&etiqueta(nombre));
            let boton = gtk::Button::builder().child(&caja).build();
            boton.add_css_class("tema-tarjeta");
            let yo = self.clone();
            boton.connect_clicked(move |_| {
                kaze_ui::tema::guardar(tema);
                // El fondo de Kaze también cambia (y el difuminado de detrás)
                yo.pintar_fondo(None);
            });
            fila_temas.append(&boton);
            temas.push((tema, boton));
        }

        // Fondos: el de Kaze, algunos del sistema y unos colores
        let fichas = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .max_children_per_line(6)
            .min_children_per_line(4)
            .column_spacing(8)
            .row_spacing(8)
            .homogeneous(true)
            .build();
        let mut fondos: Vec<(Fondo, gtk::Button)> = Vec::new();
        let mut opciones: Vec<(Fondo, Option<PathBuf>)> = vec![(Fondo::Kaze, None)];
        for (_, ruta) in crate::personalizar::fondos_del_sistema().into_iter().take(5) {
            opciones.push((Fondo::Imagen { ruta: ruta.to_string_lossy().to_string() }, Some(ruta)));
        }
        for (fondo, ruta) in opciones {
            let foto = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).can_shrink(true).build();
            match &ruta {
                None => {
                    if let Some(mini) = crate::personalizar::mini_kaze(kaze_ui::tema::actual()) {
                        foto.set_paintable(Some(&mini));
                    }
                    // El de Kaze cambia con el tema
                    let foto = foto.downgrade();
                    kaze_ui::tema::al_cambiar(move |tema| {
                        if let (Some(foto), Some(mini)) = (foto.upgrade(), crate::personalizar::mini_kaze(tema)) {
                            foto.set_paintable(Some(&mini));
                        }
                    });
                }
                Some(ruta) => {
                    let debil = foto.downgrade();
                    kaze_ui::miniaturas::pedir(ruta.clone(), 192, 108, move |textura| {
                        if let Some(foto) = debil.upgrade() {
                            foto.set_paintable(Some(&textura));
                        }
                    });
                }
            }
            fondos.push((fondo, ficha(&foto)));
        }
        for &(nombre, rojo, verde, azul) in crate::personalizar::COLORES.iter().take(4) {
            let muestra = gtk::DrawingArea::new();
            let (r, g, b) = (rojo as f64 / 255.0, verde as f64 / 255.0, azul as f64 / 255.0);
            muestra.set_draw_func(move |_, cairo, ancho, alto| {
                cairo.set_source_rgb(r, g, b);
                cairo.rectangle(0.0, 0.0, ancho as f64, alto as f64);
                let _ = cairo.fill();
            });
            let boton = ficha(&muestra);
            boton.set_tooltip_text(Some(nombre));
            fondos.push((Fondo::Color { rojo, verde, azul }, boton));
        }
        let fondos = Rc::new(fondos);
        let marcar_fondo = {
            let fondos = fondos.clone();
            move |elegido: &Fondo| {
                for (fondo, boton) in fondos.iter() {
                    if fondo == elegido {
                        boton.add_css_class("elegido");
                    } else {
                        boton.remove_css_class("elegido");
                    }
                }
            }
        };
        for (fondo, boton) in fondos.iter() {
            let (yo, fondo, marcar_fondo) = (self.clone(), fondo.clone(), marcar_fondo.clone());
            boton.connect_clicked(move |_| {
                yo.i.canal.enviar(&Orden::CambiarFondo { fondo: fondo.clone() });
                marcar_fondo(&fondo);
                yo.pintar_fondo(Some(&fondo));
            });
            fichas.insert(boton, -1);
        }

        // La barra de tareas: centrada o a la izquierda
        let centrada = gtk::Button::with_label(t(T::Centrada));
        let izquierda = gtk::Button::with_label(t(T::Izquierda));
        centrada.add_css_class("ajustes-opcion");
        izquierda.add_css_class("ajustes-opcion");
        let botones_barra = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        botones_barra.add_css_class("ajustes-opciones");
        botones_barra.set_valign(gtk::Align::Center);
        botones_barra.append(&centrada);
        botones_barra.append(&izquierda);
        for (boton, alineacion) in [(&centrada, AlineacionBarra::Centro), (&izquierda, AlineacionBarra::Izquierda)] {
            boton.connect_clicked(move |_| kaze_ui::tema::cambiar(|a| a.barra.alineacion = alineacion));
        }
        let fila_barra = fila_tarjeta("barra_tareas", t(T::Barra), t(T::BarraTexto), &botones_barra);

        let marcar = {
            let (temas, centrada, izquierda) = (temas.clone(), centrada.clone(), izquierda.clone());
            move || {
                let apariencia = kaze_ui::tema::apariencia_actual();
                for (tema, boton) in &temas {
                    if *tema == apariencia.tema {
                        boton.add_css_class("elegido");
                    } else {
                        boton.remove_css_class("elegido");
                    }
                }
                let en_centro = apariencia.barra.alineacion == AlineacionBarra::Centro;
                for (boton, activo) in [(&centrada, en_centro), (&izquierda, !en_centro)] {
                    if activo {
                        boton.add_css_class("elegida");
                    } else {
                        boton.remove_css_class("elegida");
                    }
                }
            }
        };
        marcar();
        {
            let marcar = marcar.clone();
            kaze_ui::tema::al_cambiar_apariencia(move |_| marcar());
        }
        self.al_mostrar(Paso::Personaliza, move || {
            marcar();
            marcar_fondo(&fondo_guardado());
        });

        let pagina = gtk::Box::new(gtk::Orientation::Vertical, 8);
        pagina.add_css_class("bienvenida-pagina");
        pagina.append(&subtitulo(t(T::Modo)));
        pagina.append(&fila_temas);
        pagina.append(&subtitulo(t(T::ColorEnfasis)));
        pagina.append(&crate::personalizar::fila_acentos());
        pagina.append(&subtitulo(t(T::Fondo)));
        pagina.append(&fichas);
        pagina.append(&fila_barra);
        desplazable(&pagina).upcast()
    }

    // ───────────── Escritorio (widgets) ─────────────

    fn paso_escritorio(&self) -> gtk::Widget {
        let rejilla = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .max_children_per_line(2)
            .min_children_per_line(2)
            .column_spacing(8)
            .row_spacing(8)
            .homogeneous(true)
            .valign(gtk::Align::Start)
            .build();
        let mut fichas = Vec::new();
        for widget in Widget::TODOS {
            let (nombre, detalle) = nombre_widget(widget);
            let (boton, marca) = ficha_widget(widget, nombre, detalle);
            let yo = self.clone();
            let (marca_c, boton_c) = (marca.clone(), boton.clone());
            boton.connect_clicked(move |_| {
                let elegido = {
                    let mut e = yo.i.eleccion.borrow_mut();
                    if let Some(posicion) = e.widgets.iter().position(|w| *w == widget) {
                        e.widgets.remove(posicion);
                    } else {
                        e.widgets.push(widget);
                    }
                    e.widgets.contains(&widget)
                };
                marca_c.set_visible(elegido);
                if elegido {
                    boton_c.add_css_class("elegida");
                } else {
                    boton_c.remove_css_class("elegida");
                }
            });
            rejilla.insert(&boton, -1);
            fichas.push((widget, boton, marca));
        }
        let yo = self.clone();
        self.al_mostrar(Paso::Escritorio, move || {
            let elegidos = yo.i.eleccion.borrow().widgets.clone();
            for (widget, boton, marca) in &fichas {
                let elegido = elegidos.contains(widget);
                marca.set_visible(elegido);
                if elegido {
                    boton.add_css_class("elegida");
                } else {
                    boton.remove_css_class("elegida");
                }
            }
        });
        let nota = nota(t(T::WidgetsNota));
        pagina!(&desplazable(&rejilla), &nota)
    }

    // ───────────── Apps ─────────────

    fn paso_apps(&self) -> gtk::Widget {
        let rejilla = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .max_children_per_line(3)
            .min_children_per_line(3)
            .column_spacing(8)
            .row_spacing(8)
            .homogeneous(true)
            .build();
        let mut fichas = Vec::new();
        for app in datos::APPS {
            let (boton, marca, estado) = ficha_app(app);
            let yo = self.clone();
            let marca_c = marca.clone();
            let boton_c = boton.clone();
            boton.connect_clicked(move |_| {
                let mut e = yo.i.eleccion.borrow_mut();
                if let Some(posicion) = e.apps.iter().position(|a| *a == app.id) {
                    e.apps.remove(posicion);
                } else {
                    e.apps.push(app.id);
                }
                let elegida = e.apps.contains(&app.id);
                marca_c.set_visible(elegida);
                if elegida {
                    boton_c.add_css_class("elegida");
                } else {
                    boton_c.remove_css_class("elegida");
                }
            });
            rejilla.insert(&boton, -1);
            fichas.push((app, boton, estado, marca));
        }
        // Las que ya están no se pueden elegir
        let yo = self.clone();
        self.al_mostrar(Paso::Apps, move || {
            let elegidas = yo.i.eleccion.borrow().apps.clone();
            for (app, boton, estado, marca) in &fichas {
                // Las elegidas (también al volver a montar en otro idioma)
                let elegida = elegidas.contains(&app.id);
                marca.set_visible(elegida);
                if elegida {
                    boton.add_css_class("elegida");
                } else {
                    boton.remove_css_class("elegida");
                }
                let instalada = datos::app_instalada(app.id);
                if instalada || app.incluida {
                    boton.set_sensitive(false);
                    estado.set_text(if instalada { t(T::YaInstalada) } else { t(T::VieneConKaze) });
                    estado.set_visible(true);
                }
            }
        });
        let explicacion = nota(match self.i.modo {
            Modo::Configuracion => t(T::AppsConfig),
            Modo::Prueba => t(T::AppsPrueba),
        });
        pagina!(&explicacion, &desplazable(&rejilla))
    }

    // ───────────── Resumen ─────────────

    fn paso_resumen(&self) -> gtk::Widget {
        let caja = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let yo = self.clone();
        let para_rellenar = caja.clone();
        self.al_mostrar(Paso::Resumen, move || {
            while let Some(hijo) = para_rellenar.first_child() {
                para_rellenar.remove(&hijo);
            }
            let e = yo.i.eleccion.borrow();
            let idioma = datos::idioma(e.idioma).map(|i| i.nombre).unwrap_or(e.idioma);
            let pais = textos::pais(e.pais);
            let teclado = textos::teclado(e.teclado);
            let cuenta = match yo.i.modo {
                Modo::Prueba => t(T::NoSeCrea).to_string(),
                Modo::Configuracion => format!("{} ({})", e.nombre.trim(), e.usuario),
            };
            let apariencia = kaze_ui::tema::apariencia_actual();
            let tema = match apariencia.tema {
                Tema::Oscuro => t(T::Oscuro),
                Tema::Claro => t(T::Claro),
            };
            let apps = match e.apps.len() {
                0 => t(T::NingunaMas).to_string(),
                n => tf(T::NParaInstalar, &[&n.to_string()]),
            };
            let widgets = if e.widgets.is_empty() {
                t(T::NingunWidget).to_string()
            } else {
                e.widgets.iter().map(|w| nombre_widget(*w).0).collect::<Vec<_>>().join(", ")
            };
            let privacidad = t(if e.ubicacion { T::UbicacionSi } else { T::UbicacionNo }).to_string();
            let filas: [(&str, &str, String, Paso); 10] = [
                ("globo", t(T::NIdioma), idioma.to_string(), Paso::Idioma),
                ("ubicacion", t(T::RRegion), format!("{pais} · {}", datos::nombre_zona(&e.zona)), Paso::Region),
                ("teclado", t(T::NTeclado), teclado.to_string(), Paso::Teclado),
                ("wifi_4", t(T::NRed), e.red.clone(), Paso::Red),
                ("persona", t(T::RCuenta), cuenta, Paso::Cuenta),
                ("pantalla", t(T::Equipo), e.equipo_final(), Paso::Cuenta),
                ("escudo", t(T::NPrivacidad), privacidad, Paso::Privacidad),
                ("tema", t(T::RApariencia), format!("{tema} · {}", textos::acento(apariencia.acento)), Paso::Personaliza),
                ("widgets", t(T::RWidgets), widgets, Paso::Escritorio),
                ("bolsa", t(T::NApps), apps, Paso::Apps),
            ];
            drop(e);
            for (icono, nombre, valor, paso) in filas {
                let fila = gtk::Box::new(gtk::Orientation::Horizontal, 14);
                fila.add_css_class("bienvenida-resumen-fila");
                fila.append(&kaze_ui::iconos::imagen(icono, 18));
                let titulo = etiqueta(nombre);
                titulo.set_width_chars(16);
                fila.append(&titulo);
                let dato = gtk::Label::new(Some(&valor));
                dato.add_css_class("bienvenida-dato");
                dato.set_xalign(0.0);
                dato.set_hexpand(true);
                dato.set_ellipsize(gtk::pango::EllipsizeMode::End);
                fila.append(&dato);
                let cambiar = gtk::Button::with_label(t(T::Cambiar));
                cambiar.add_css_class("bienvenida-enlace");
                let yo = yo.clone();
                cambiar.connect_clicked(move |_| {
                    if let Some(indice) = PASOS.iter().position(|p| *p == paso) {
                        yo.ir(indice, false);
                    }
                });
                fila.append(&cambiar);
                para_rellenar.append(&fila);
            }
        });
        pagina!(&desplazable(&caja))
    }

    // ───────────── Terminar ─────────────

    fn cara_fin(&self) -> (gtk::Widget, Fin) {
        let caja = gtk::Box::new(gtk::Orientation::Vertical, 14);
        caja.add_css_class("bienvenida-fin");
        caja.set_valign(gtk::Align::Center);
        caja.set_halign(gtk::Align::Center);
        caja.set_vexpand(true);
        caja.set_size_request(520, -1);
        let girando = gtk::Spinner::new();
        girando.set_size_request(56, 56);
        girando.set_halign(gtk::Align::Center);
        let dibujo = gtk::Image::builder().pixel_size(72).build();
        dibujo.add_css_class("bienvenida-dibujo");
        let circulo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        circulo.add_css_class("bienvenida-circulo");
        circulo.set_halign(gtk::Align::Center);
        circulo.set_size_request(132, 132);
        dibujo.set_vexpand(true);
        circulo.append(&dibujo);
        let titulo = gtk::Label::new(Some(t(T::Preparando)));
        titulo.add_css_class("bienvenida-titulo");
        titulo.set_wrap(true);
        titulo.set_justify(gtk::Justification::Center);
        let texto = gtk::Label::new(Some(t(T::PreparandoTexto)));
        texto.add_css_class("bienvenida-texto");
        texto.set_wrap(true);
        texto.set_justify(gtk::Justification::Center);
        let tareas = gtk::Box::new(gtk::Orientation::Vertical, 6);
        tareas.add_css_class("bienvenida-tareas");
        let boton = gtk::Button::with_label(t(T::EmpezarKaze));
        boton.add_css_class("boton-principal");
        boton.add_css_class("bienvenida-empezar");
        boton.set_halign(gtk::Align::Center);
        boton.set_visible(false);
        let yo = self.clone();
        boton.connect_clicked(move |boton| yo.salir(boton));
        caja.append(&girando);
        caja.append(&circulo);
        caja.append(&titulo);
        caja.append(&texto);
        caja.append(&tareas);
        caja.append(&boton);
        (caja.upcast(), Fin { dibujo, girando, titulo, texto, tareas, boton })
    }

    /// Aplica todo lo elegido, enseñando cada cosa según se hace.
    fn terminar(&self) {
        {
            let partes = self.i.partes.borrow();
            let Some(partes) = partes.as_ref() else { return };
            let fin = &partes.fin;
            while let Some(hijo) = fin.tareas.first_child() {
                fin.tareas.remove(&hijo);
            }
            fin.girando.set_visible(true);
            fin.girando.start();
            fin.dibujo.parent().inspect(|c| c.set_visible(false));
            fin.titulo.set_text(t(T::Preparando));
            fin.texto.set_text(t(T::PreparandoTexto));
            fin.boton.set_visible(false);
            partes.general.set_visible_child_name("fin");
        }
        let yo = self.clone();
        glib::spawn_future_local(async move {
            let correcto = match yo.i.modo {
                Modo::Configuracion => yo.aplicar_sistema().await,
                Modo::Prueba => yo.aplicar_prueba(),
            };
            yo.pintar_final(correcto);
        });
    }

    /// Primer arranque: tu cuenta y los ajustes del sistema. `false` si no se ha
    /// podido crear la cuenta (sin ella no se puede seguir).
    async fn aplicar_sistema(&self) -> bool {
        let (usuario, nombre, clave, idioma, formatos, teclado, zona, automatica, equipo, apps) = {
            let e = self.i.eleccion.borrow();
            (
                e.usuario.clone(),
                e.nombre.trim().to_string(),
                e.clave.clone(),
                e.idioma,
                e.formatos(),
                e.teclado,
                e.zona.clone(),
                e.hora_automatica,
                e.equipo_final(),
                e.apps.clone(),
            )
        };
        let tarea = self.tarea(t(T::TareaCuenta));
        if let Err(error) = sistema::crear_cuenta(&usuario, &nombre, &clave, idioma).await {
            tarea.fallida(&error);
            return false;
        }
        tarea.hecha();
        // Para que tu llavero de contraseñas se abra solo la primera vez que entras
        sistema::guardar_llave(&clave);
        // La contraseña ya no hace falta aquí
        {
            let mut e = self.i.eleccion.borrow_mut();
            e.clave.clear();
            e.repetida.clear();
        }

        let tarea = self.tarea(t(T::TareaIdioma));
        tarea.terminar(sistema::poner_idioma(idioma, formatos.as_deref()).await);
        let tarea = self.tarea(t(T::TareaTeclado));
        let (distribucion, variante) = datos::partes_teclado(teclado);
        tarea.terminar(sistema::poner_teclado(distribucion, variante).await);
        let tarea = self.tarea(t(T::TareaHora));
        tarea.terminar(sistema::poner_hora(&zona, automatica).await);
        let tarea = self.tarea(t(T::TareaEquipo));
        tarea.terminar(sistema::poner_equipo(&equipo, &datos::nombre_red(&equipo)).await);
        let tarea = self.tarea(t(T::TareaPreferencias));
        self.aplicar_preferencias();
        tarea.terminar(sistema::guardar_fin(&usuario, &apps).map_err(|e| e.to_string()));
        true
    }

    /// Modo prueba: solo lo tuyo (privacidad, avisos, bloqueo) y las apps.
    fn aplicar_prueba(&self) -> bool {
        let tarea = self.tarea(t(T::TareaPreferencias));
        self.aplicar_preferencias();
        tarea.hecha();
        let apps: Vec<String> = self.i.eleccion.borrow().apps.iter().map(|a| a.to_string()).collect();
        if !apps.is_empty() {
            let tarea = self.tarea(&tf(T::TareaApps, &[&cuantas_apps(apps.len())]));
            tarea.hecha_con(t(T::TeAvisaremos));
            let avisos = self.i.avisos.clone();
            glib::spawn_future_local(async move {
                let total = apps.len();
                let fallidas = sistema::instalar_apps_tuyas(apps).await;
                if let Some(avisos) = avisos {
                    let (titulo, cuerpo) = if fallidas.is_empty() {
                        (t(T::AppsListas).to_string(), tf(T::AppsListasTexto, &[&cuantas_apps(total)]))
                    } else {
                        (t(T::AppsMal).to_string(), tf(T::AppsMalTexto, &[&fallidas.join(", ")]))
                    };
                    avisos.publicar_sistema("Bienvenida de Kaze", "bolsa", &titulo, &cuerpo, false, &[], |_| {});
                }
            });
        }
        let nota = nota(t(T::NotaPrueba));
        nota.set_justify(gtk::Justification::Center);
        nota.set_margin_top(6);
        if let Some(partes) = self.i.partes.borrow().as_ref() {
            partes.fin.tareas.append(&nota);
        }
        true
    }

    /// Privacidad, notificaciones y bloqueo: en tus ajustes de Kaze (en el primer
    /// arranque, los de la Bienvenida, que luego pasan a tu cuenta).
    fn aplicar_preferencias(&self) {
        let (ubicacion, avisos_bloqueo, bloquear, widgets) = {
            let e = self.i.eleccion.borrow();
            (e.ubicacion, e.avisos_bloqueo, e.bloquear, e.widgets.clone())
        };
        // Los widgets, en el orden de siempre (se colocan solos)
        crate::widgets::ajustes::cambiar(|a| {
            a.activos = Widget::TODOS.into_iter().filter(|w| widgets.contains(w)).collect();
        });
        sistema::guardar_privacidad(&sistema::Privacidad { ubicacion });
        crate::avisos::ajustes::cambiar(|a| a.en_bloqueo = avisos_bloqueo);
        let minutos = if bloquear { Some(5) } else { None };
        let mut ajustes = crate::bloqueo::leer_ajustes();
        if ajustes.minutos.is_some() != bloquear {
            ajustes.minutos = minutos;
            crate::bloqueo::guardar_ajustes(&ajustes);
            if self.i.modo == Modo::Prueba {
                self.i.canal.enviar(&Orden::AjustesBloqueo { minutos });
            }
        }
    }

    fn pintar_final(&self, correcto: bool) {
        let partes = self.i.partes.borrow();
        let Some(partes) = partes.as_ref() else { return };
        let fin = &partes.fin;
        fin.girando.stop();
        fin.girando.set_visible(false);
        fin.dibujo.parent().inspect(|c| c.set_visible(true));
        let nombre = self.i.eleccion.borrow().nombre.split_whitespace().next().unwrap_or("").to_string();
        self.i.fallo.set(!correcto);
        if !correcto {
            fin.dibujo.set_paintable(ilustracion("persona").as_ref());
            fin.titulo.set_text(t(T::ErrCuentaTitulo));
            fin.texto.set_text(t(T::ErrCuentaTexto));
            fin.boton.set_label(t(T::VolverCuenta));
        } else if self.i.modo == Modo::Configuracion {
            fin.dibujo.set_paintable(ilustracion("cohete").as_ref());
            fin.titulo.set_text(&if nombre.is_empty() { t(T::TodoListo).to_string() } else { tf(T::TodoListoNombre, &[&nombre]) });
            fin.texto.set_text(
                t(T::TodoListoTexto),
            );
            fin.boton.set_label(t(T::EmpezarKaze));
        } else {
            fin.dibujo.set_paintable(ilustracion("marca").as_ref());
            fin.titulo.set_text(t(T::AsiDeFacil));
            fin.texto.set_text(t(T::AsiTexto));
            fin.boton.set_label(t(T::Cerrar));
        }
        fin.boton.set_sensitive(true);
        fin.boton.set_visible(true);
        fin.boton.grab_focus();
    }

    /// El botón del final: entrar (primer arranque), cerrar (prueba) o volver a la cuenta.
    fn salir(&self, boton: &gtk::Button) {
        if self.i.fallo.get() {
            if let Some(partes) = self.i.partes.borrow().as_ref() {
                partes.general.set_visible_child_name("pasos");
            }
            if let Some(indice) = PASOS.iter().position(|p| *p == Paso::Cuenta) {
                self.ir(indice, false);
            }
            return;
        }
        match self.i.modo {
            Modo::Prueba => self.cerrar(),
            Modo::Configuracion => {
                boton.set_sensitive(false);
                boton.set_label(t(T::UnMomento));
                let (yo, boton) = (self.clone(), boton.clone());
                glib::spawn_future_local(async move {
                    // Al terminar, esta sesión se cierra y sale la pantalla de inicio de sesión
                    if let Err(error) = sistema::terminar().await {
                        boton.set_sensitive(true);
                        boton.set_label(t(T::EmpezarKaze));
                        if let Some(partes) = yo.i.partes.borrow().as_ref() {
                            partes.fin.texto.set_text(&tf(T::NoTerminar, &[&error]));
                        }
                    }
                });
            }
        }
    }

    fn tarea(&self, texto: &str) -> Tarea {
        let tarea = Tarea::nueva(texto);
        if let Some(partes) = self.i.partes.borrow().as_ref() {
            partes.fin.tareas.append(&tarea.fila);
        }
        tarea
    }
}

/// Una línea de la lista del final: girando, hecha o fallida.
struct Tarea {
    fila: gtk::Box,
    estado: gtk::Stack,
    detalle: gtk::Label,
}

impl Tarea {
    fn nueva(texto: &str) -> Self {
        let estado = gtk::Stack::new();
        estado.set_size_request(20, 20);
        let girando = gtk::Spinner::new();
        girando.start();
        estado.add_named(&girando, Some("girando"));
        estado.add_named(&kaze_ui::iconos::imagen("marca", 16), Some("hecha"));
        estado.add_named(&kaze_ui::iconos::imagen("cerrar", 16), Some("fallida"));
        let etiqueta = gtk::Label::new(Some(texto));
        etiqueta.set_xalign(0.0);
        let detalle = gtk::Label::new(None);
        detalle.add_css_class("ajustes-nota");
        detalle.set_xalign(1.0);
        detalle.set_hexpand(true);
        detalle.set_ellipsize(gtk::pango::EllipsizeMode::End);
        detalle.set_max_width_chars(36);
        let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        fila.add_css_class("bienvenida-tarea");
        fila.append(&estado);
        fila.append(&etiqueta);
        fila.append(&detalle);
        Tarea { fila, estado, detalle }
    }

    fn hecha(&self) {
        self.estado.set_visible_child_name("hecha");
        self.fila.add_css_class("hecha");
    }

    fn hecha_con(&self, detalle: &str) {
        self.hecha();
        self.detalle.set_text(detalle);
    }

    fn fallida(&self, error: &str) {
        self.estado.set_visible_child_name("fallida");
        self.fila.add_css_class("fallida");
        self.detalle.set_text(error);
        self.detalle.set_tooltip_text(Some(error));
    }

    fn terminar(&self, resultado: Result<(), String>) {
        match resultado {
            Ok(()) => self.hecha(),
            Err(error) => {
                eprintln!("Bienvenida: {error}");
                self.fallida(&error);
            }
        }
    }
}

// ───────────── Piezas ─────────────

fn fondo_guardado() -> Fondo {
    std::fs::read_to_string(kaze_ui::sistema::carpeta_config().join("fondo.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn cuantas_apps(cuantas: usize) -> String {
    if cuantas == 1 { t(T::UnaApp).into() } else { tf(T::CuantasApps, &[&cuantas.to_string()]) }
}

/// La fecha y hora de ahora en una zona horaria ("Europe/Madrid").
fn ahora_en(zona: &str) -> Option<glib::DateTime> {
    // (g_time_zone_new está "obsoleta" porque si no conoce la zona da UTC; las
    // nuestras salen del propio tzdata)
    #[allow(deprecated)]
    let zona = glib::TimeZone::new(Some(zona));
    glib::DateTime::now(&zona).ok()
}

/// "(UTC+01:00)" de una zona horaria, ahora mismo.
fn desfase(zona: &str) -> String {
    let Some(ahora) = ahora_en(zona) else {
        return String::new();
    };
    let minutos = ahora.utc_offset().as_minutes();
    let signo = if minutos < 0 { '-' } else { '+' };
    let minutos = minutos.abs();
    format!("(UTC{signo}{:02}:{:02})", minutos / 60, minutos % 60)
}

/// "Son las 14:32 · domingo, 29 de noviembre" en esa zona horaria.
fn hora_en(zona: &str) -> String {
    let Some(ahora) = ahora_en(zona) else {
        return String::new();
    };
    let dia = textos::dia((ahora.day_of_week().clamp(1, 7) - 1) as usize);
    let mes = textos::mes((ahora.month().clamp(1, 12) - 1) as usize);
    t(T::FechaHora)
        .replace("{h}", &format!("{:02}:{:02}", ahora.hour(), ahora.minute()))
        .replace("{d}", dia)
        .replace("{n}", &ahora.day_of_month().to_string())
        .replace("{m}", mes)
}

fn lista() -> gtk::ListBox {
    let lista = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .activate_on_single_click(true)
        .build();
    lista.add_css_class("bienvenida-lista");
    lista
}

/// Una fila con un nombre, un detalle y una marca si está elegida.
fn fila_eleccion(nombre: &str, detalle: &str) -> (gtk::ListBoxRow, gtk::Image) {
    let caja = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 1);
    textos.set_hexpand(true);
    textos.set_valign(gtk::Align::Center);
    let titulo = gtk::Label::new(Some(nombre));
    titulo.set_xalign(0.0);
    textos.append(&titulo);
    if !detalle.is_empty() {
        textos.append(&nota(detalle));
    }
    let marca = kaze_ui::iconos::imagen("marca", 16);
    marca.add_css_class("bienvenida-marca");
    marca.set_visible(false);
    caja.append(&textos);
    caja.append(&marca);
    (gtk::ListBoxRow::builder().child(&caja).build(), marca)
}

/// Una tarjeta con icono, título, explicación y algo a la derecha (interruptor, botones…).
fn fila_tarjeta(icono: &str, titulo: &str, detalle: &str, control: &impl IsA<gtk::Widget>) -> gtk::Box {
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    fila.add_css_class("ajustes-tarjeta");
    fila.append(&kaze_ui::iconos::imagen(icono, 20));
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_hexpand(true);
    textos.set_valign(gtk::Align::Center);
    textos.append(&etiqueta(titulo));
    if !detalle.is_empty() {
        textos.append(&nota(detalle));
    }
    fila.append(&textos);
    fila.append(control);
    fila
}

/// Una ficha de fondo de pantalla (foto o color), con su marco.
fn ficha(contenido: &impl IsA<gtk::Widget>) -> gtk::Button {
    let hueco = gtk::Box::new(gtk::Orientation::Vertical, 0);
    hueco.set_size_request(96, 54);
    let marco = gtk::Overlay::new();
    marco.add_css_class("ficha-marco");
    marco.set_overflow(gtk::Overflow::Hidden);
    marco.set_child(Some(&hueco));
    marco.add_overlay(contenido);
    let boton = gtk::Button::builder().child(&marco).build();
    boton.add_css_class("ficha");
    boton
}

/// Una ficha de app: un cuadrado de color con un icono nuestro, su nombre y qué hace.
fn ficha_app(app: &'static datos::App) -> (gtk::Button, gtk::Image, gtk::Label) {
    let (r, g, b) = app.color;
    let cuadrado = gtk::DrawingArea::new();
    cuadrado.set_content_width(40);
    cuadrado.set_content_height(40);
    cuadrado.set_draw_func(move |_, cairo, ancho, alto| {
        crate::personalizar::redondeado(cairo, ancho as f64, alto as f64, 10.0);
        cairo.set_source_rgb(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
        let _ = cairo.fill();
    });
    let icono = kaze_ui::iconos::imagen(app.icono, 22);
    icono.add_css_class("bienvenida-icono-app");
    icono.set_halign(gtk::Align::Center);
    icono.set_valign(gtk::Align::Center);
    let marco = gtk::Overlay::new();
    // El icono va blanco sobre su color, también en modo claro
    marco.add_css_class("icono-blanco");
    marco.set_child(Some(&cuadrado));
    marco.add_overlay(&icono);
    marco.set_valign(gtk::Align::Center);

    let nombre = etiqueta(app.nombre);
    nombre.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let detalle = nota(t(app.detalle));
    detalle.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let estado = gtk::Label::new(None);
    estado.add_css_class("bienvenida-insignia");
    estado.set_halign(gtk::Align::Start);
    estado.set_visible(false);
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 1);
    textos.set_hexpand(true);
    textos.set_valign(gtk::Align::Center);
    textos.append(&nombre);
    textos.append(&detalle);
    textos.append(&estado);
    let marca = kaze_ui::iconos::imagen("marca", 16);
    marca.add_css_class("bienvenida-marca");
    marca.set_valign(gtk::Align::Start);
    marca.set_visible(false);

    let caja = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    caja.append(&marco);
    caja.append(&textos);
    caja.append(&marca);
    let boton = gtk::Button::builder().child(&caja).build();
    boton.add_css_class("bienvenida-app");
    (boton, marca, estado)
}

/// El nombre y la explicación de un widget, en la lengua de ahora.
fn nombre_widget(widget: Widget) -> (&'static str, &'static str) {
    let (nombre, detalle) = match widget {
        Widget::Reloj => (T::WReloj, T::WRelojT),
        Widget::Tiempo => (T::WTiempo, T::WTiempoT),
        Widget::Musica => (T::WMusica, T::WMusicaT),
        Widget::Sistema => (T::WSistema, T::WSistemaT),
        Widget::Calendario => (T::WCalendario, T::WCalendarioT),
        Widget::Notas => (T::WNotas, T::WNotasT),
    };
    (t(nombre), t(detalle))
}

/// Una ficha de widget: su icono en un círculo del color de énfasis, nombre y qué hace.
fn ficha_widget(widget: Widget, nombre: &str, detalle: &str) -> (gtk::Button, gtk::Image) {
    let circulo = gtk::Box::new(gtk::Orientation::Vertical, 0);
    circulo.add_css_class("bienvenida-widget-icono");
    circulo.add_css_class("icono-blanco");
    circulo.set_valign(gtk::Align::Center);
    let icono = kaze_ui::iconos::imagen(widget.icono(), 22);
    icono.set_vexpand(true);
    circulo.append(&icono);
    let titulo = etiqueta(nombre);
    let explicacion = nota(detalle);
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_hexpand(true);
    textos.set_valign(gtk::Align::Center);
    textos.append(&titulo);
    textos.append(&explicacion);
    let marca = kaze_ui::iconos::imagen("marca", 16);
    marca.add_css_class("bienvenida-marca");
    marca.set_valign(gtk::Align::Start);
    marca.set_visible(false);
    let caja = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    caja.append(&circulo);
    caja.append(&textos);
    caja.append(&marca);
    let boton = gtk::Button::builder().child(&caja).build();
    boton.add_css_class("bienvenida-app");
    (boton, marca)
}

fn campo(_nombre: &str, ejemplo: &str) -> gtk::Entry {
    let entrada = gtk::Entry::builder().placeholder_text(ejemplo).build();
    entrada.add_css_class("bienvenida-campo");
    entrada
}

fn etiqueta(texto: &str) -> gtk::Label {
    let etiqueta = gtk::Label::new(Some(texto));
    etiqueta.set_xalign(0.0);
    etiqueta
}

fn subtitulo(texto: &str) -> gtk::Label {
    let etiqueta = gtk::Label::new(Some(texto));
    etiqueta.add_css_class("bienvenida-h2");
    etiqueta.set_xalign(0.0);
    etiqueta
}

fn nota(texto: &str) -> gtk::Label {
    let etiqueta = gtk::Label::new(Some(texto));
    etiqueta.add_css_class("ajustes-nota");
    etiqueta.set_xalign(0.0);
    etiqueta.set_wrap(true);
    etiqueta
}

fn desplazable(hijo: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(hijo)
        .vexpand(true)
        .propagate_natural_height(false)
        .build()
}

