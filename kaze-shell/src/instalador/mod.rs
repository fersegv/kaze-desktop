//! El instalador de Kaze OS.
//!
//! Al arrancar desde el USB de Kaze OS (la ISO "en vivo") no se entra en el
//! escritorio: solo sale el instalador, a pantalla completa, como al instalar
//! Windows. Tiene el mismo aspecto que la Bienvenida y cuatro pasos:
//!
//! 1. **Antes de empezar**: comprueba Internet (y deja conectarse a un wifi desde
//!    aquí mismo), la corriente, la memoria, el arranque y que haya un disco.
//! 2. **Dónde**: eliges el disco, viendo qué hay en cada uno.
//! 3. **Último vistazo**: qué se va a borrar y qué va a pasar; hay que marcar
//!    "Entiendo que se borrará todo".
//! 4. **Instalando**: por dónde va y cuánto queda. Al acabar: reiniciar, y te
//!    recibe la Bienvenida para crear tu cuenta.
//!
//! El trabajo de verdad lo hace `/usr/libexec/kaze-instalar` como administrador
//! (ver ese archivo). Fuera de Kaze en vivo (`kaze-shell --instalar`, o con
//! `KAZE_INSTALAR_SIMULAR=1`) funciona en **modo demostración**: se ve todo igual,
//! pero no toca ningún disco.
//!
//! OJO (como en la Bienvenida): nunca cambiar un widget con `e` prestado; las
//! señales vuelven a entrar aquí.

pub mod discos;
pub mod progreso;
mod red;

use std::{
    cell::RefCell,
    ffi::OsStr,
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::{gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kaze_ipc::Orden;

use crate::{bienvenida::ilustracion, centro::servicios::ejecutar_con_tiempo, ipc::Canal};
use discos::Disco;
use progreso::{FASES, Fase, Linea};

const AYUDANTE: &str = "/usr/libexec/kaze-instalar";
const REGISTRO: &str = "/tmp/kaze-instalar.log";
/// Lo que suele pesar la descarga, hasta que `bootc` dice lo que pesa de verdad.
const DESCARGA_HABITUAL: u64 = 5_000_000_000;
/// El fondo de la instalación y de la Bienvenida del primer arranque.
const FONDO: &[u8] = include_bytes!("../../recursos/fondo-instalacion.jpg");

/// El fondo que se ve detrás mientras se instala y se configura Kaze OS.
pub fn fondo() -> Option<gdk::Texture> {
    gdk::Texture::from_bytes(&glib::Bytes::from_static(FONDO)).ok()
}

/// Lo que se cuenta de Kaze mientras se instala: (icono, título, texto).
const DIAPOSITIVAS: &[(&str, &str, &str)] = &[
    (
        "actualizar",
        "Actualizaciones que no rompen nada",
        "Kaze OS se actualiza entero, de una pieza. Si una versión no te convence, vuelves a la anterior al arrancar.",
    ),
    (
        "escudo",
        "Un sistema que no se estropea",
        "Los archivos del sistema son de solo lectura: ni un programa ni un despiste pueden romper Kaze.",
    ),
    (
        "bolsa",
        "Tus aplicaciones, cada una en su caja",
        "Las apps se instalan aparte del sistema. Ponerlas y quitarlas no deja restos ni lo vuelve lento.",
    ),
    (
        "cohete",
        "Un escritorio hecho desde cero",
        "La barra, el menú, las ventanas, el explorador… todo lo que ves en Kaze está escrito a mano, pensando en que sea rápido.",
    ),
    (
        "widgets",
        "Widgets en el escritorio",
        "El reloj, el calendario, tus notas… Pon en el escritorio lo que quieras tener a la vista.",
    ),
    (
        "configuracion",
        "Todo a un clic",
        "Wi-Fi, volumen, brillo y modo oscuro están en el centro de control, en la esquina de la barra.",
    ),
    (
        "persona",
        "Al terminar, la Bienvenida",
        "Cuando reinicies, Kaze te preguntará tu idioma, tu teclado y tu nombre para crear tu cuenta. Un par de minutos y listo.",
    ),
];

/// ¿Kaze OS va dentro de este USB? Entonces se instala sin Internet.
fn va_en_el_usb() -> bool {
    std::env::var_os("KAZE_INSTALAR_USB").is_some() || std::path::Path::new("/usr/share/kaze/imagen/index.json").exists()
}

/// ¿Modo demostración? (no se toca ningún disco)
fn demostracion() -> bool {
    std::env::var_os("KAZE_INSTALAR_SIMULAR").is_some() || !crate::vivo::en_vivo()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Paso {
    Comprobar,
    /// Conectarse a un wifi (se entra desde "Antes de empezar")
    Red,
    Disco,
    Confirmar,
    Instalando,
    Hecho,
    Fallo,
}

impl Paso {
    fn clave(self) -> &'static str {
        match self {
            Paso::Comprobar => "comprobar",
            Paso::Red => "red",
            Paso::Disco => "disco",
            Paso::Confirmar => "confirmar",
            Paso::Instalando => "instalando",
            Paso::Hecho | Paso::Fallo => "fin",
        }
    }

    /// (dibujo, título, texto) del lado izquierdo
    fn lado(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Paso::Comprobar => (
                "escudo",
                "Antes de empezar",
                "Comprobamos que este equipo está listo para Kaze OS. Todavía no se toca nada.",
            ),
            Paso::Red => (
                "wifi_4",
                "Conéctate a Internet",
                "Elige tu wifi o enchufa un cable de red. El equipo recordará la red cuando Kaze OS esté instalado.",
            ),
            Paso::Disco => (
                "disco",
                "¿Dónde lo instalamos?",
                "Kaze OS usará el disco entero. Elige con calma: lo que haya en él se borrará.",
            ),
            Paso::Confirmar => (
                "lista",
                "Último vistazo",
                "Repasa lo que va a pasar. A partir de aquí ya no hay vuelta atrás.",
            ),
            Paso::Instalando => (
                "cohete",
                "Instalando Kaze OS",
                "No apagues el equipo ni quites el USB. Tarda un rato: puedes dejarlo solo.",
            ),
            Paso::Hecho => ("marca", "Kaze OS está instalado", "Ya solo queda reiniciar. Gracias por instalar Kaze."),
            Paso::Fallo => (
                "info",
                "No se ha podido instalar",
                "No te preocupes: puedes volver a intentarlo las veces que haga falta.",
            ),
        }
    }

    fn numero(self) -> usize {
        match self {
            Paso::Comprobar | Paso::Red => 0,
            Paso::Disco => 1,
            Paso::Confirmar => 2,
            _ => 3,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Nota {
    Bien,
    Aviso,
    Mal,
}

struct Comprobacion {
    icono: &'static str,
    titulo: &'static str,
    detalle: String,
    nota: Nota,
    /// Sin esto no se puede instalar
    imprescindible: bool,
}

struct Estado {
    paso: Paso,
    discos: Vec<Disco>,
    elegido: Option<usize>,
    comprobando: bool,
    /// Alguna comprobación imprescindible ha fallado
    bloqueado: bool,
    // Durante la instalación
    fase: Fase,
    inicio: Instant,
    inicio_fase: Instant,
    /// Kaze OS se copia del propio USB (no se descarga)
    usb: bool,
    /// Bytes escritos en el disco al empezar a copiar
    red_inicio: u64,
    red_antes: (u64, Instant),
    velocidad: f64,
    descarga: u64,
    /// Avance exacto que da la simulación (0–100)
    exacto: Option<u8>,
    mostrado: f64,
    registro: String,
    error: Option<String>,
    terminado: bool,
    duracion: u64,
    diapositiva: usize,
}

#[derive(Clone)]
struct Partes {
    ventana: gtk::ApplicationWindow,
    pila: gtk::Stack,
    dibujo: gtk::Image,
    titulo: gtk::Label,
    texto: gtk::Label,
    cabecera: gtk::Box,
    rayas: Vec<gtk::Box>,
    paso: gtk::Label,
    cerrar: gtk::Button,
    apagar: gtk::Button,
    reiniciar: gtk::Button,
    atras: gtk::Button,
    siguiente: gtk::Button,
    comprobaciones: gtk::Box,
    lista: gtk::ListBox,
    resumen: gtk::Box,
    casilla: gtk::CheckButton,
    fases: Vec<(gtk::Box, gtk::Stack, gtk::Label)>,
    barra: gtk::ProgressBar,
    detalle: gtk::Label,
    porcentaje: gtk::Label,
    diapositivas: gtk::Stack,
    registro: gtk::TextBuffer,
    marco_registro: gtk::ScrolledWindow,
    fin: gtk::Box,
    /// Pone al día la página del wifi
    mirar_red: Rc<dyn Fn()>,
}

struct Interior {
    app: gtk::Application,
    canal: Canal,
    /// Kaze OS en vivo: no hay escritorio detrás, solo el instalador
    solo: bool,
    partes: RefCell<Option<Partes>>,
    e: RefCell<Estado>,
}

#[derive(Clone)]
pub struct Instalador {
    i: Rc<Interior>,
}

impl Instalador {
    pub fn nuevo(app: &gtk::Application, canal: Canal, solo: bool) -> Self {
        let ahora = Instant::now();
        let e = Estado {
            paso: Paso::Comprobar,
            discos: Vec::new(),
            elegido: None,
            comprobando: false,
            bloqueado: true,
            fase: Fase::Preparar,
            inicio: ahora,
            inicio_fase: ahora,
            usb: va_en_el_usb(),
            red_inicio: 0,
            red_antes: (0, ahora),
            velocidad: 0.0,
            descarga: 0,
            exacto: None,
            mostrado: 0.0,
            registro: String::new(),
            error: None,
            terminado: false,
            duracion: 0,
            diapositiva: 0,
        };
        Instalador {
            i: Rc::new(Interior { app: app.clone(), canal, solo, partes: RefCell::new(None), e: RefCell::new(e) }),
        }
    }

    /// Enseña el instalador (si estaba escondido, sigue por donde iba).
    pub fn abrir(&self) {
        let nueva = self.i.partes.borrow().is_none();
        if nueva {
            let partes = self.construir();
            self.i.partes.replace(Some(partes));
            self.ir(Paso::Comprobar);
        }
        self.partes().ventana.present();
        if self.i.e.borrow().paso == Paso::Comprobar {
            self.comprobar();
        }
    }

    fn partes(&self) -> Partes {
        self.i.partes.borrow().clone().expect("el instalador está construido")
    }

    /// Cierra la demostración (en Kaze OS en vivo no hay nada detrás: no se cierra).
    fn ocultar(&self) {
        if !self.i.solo {
            self.partes().ventana.set_visible(false);
        }
    }

    /// Apagar o reiniciar el equipo desde el instalador.
    fn energia(&self, orden: &str) {
        if demostracion() {
            self.ocultar();
            return;
        }
        let _ = gio::Subprocess::newv(&[OsStr::new("systemctl"), OsStr::new(orden)], gio::SubprocessFlags::NONE);
    }

    // ---------------------------------------------------------------- ventana

    fn construir(&self) -> Partes {
        let ventana = gtk::ApplicationWindow::new(&self.i.app);
        ventana.add_css_class("bienvenida");
        ventana.init_layer_shell();
        ventana.set_layer(Layer::Overlay);
        ventana.set_namespace(Some("kaze-instalador"));
        for borde in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            ventana.set_anchor(borde, true);
        }
        ventana.set_exclusive_zone(-1);
        ventana.set_keyboard_mode(KeyboardMode::Exclusive);

        let fondo = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).can_shrink(true).build();
        fondo.set_paintable(self::fondo().as_ref());
        let velo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        velo.add_css_class("instalador-velo");
        let raiz = gtk::Overlay::new();
        raiz.set_child(Some(&fondo));
        raiz.add_overlay(&velo);

        // Lado izquierdo: el dibujo y de qué va el paso
        let dibujo = gtk::Image::builder().pixel_size(72).build();
        dibujo.add_css_class("bienvenida-dibujo");
        dibujo.set_halign(gtk::Align::Center);
        dibujo.set_valign(gtk::Align::Center);
        dibujo.set_vexpand(true);
        let circulo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        circulo.add_css_class("bienvenida-circulo");
        circulo.set_halign(gtk::Align::Start);
        circulo.set_size_request(132, 132);
        circulo.append(&dibujo);
        let titulo = etiqueta("", "bienvenida-titulo");
        let texto = etiqueta("", "bienvenida-texto");
        let lado = gtk::Box::new(gtk::Orientation::Vertical, 18);
        lado.add_css_class("bienvenida-lado");
        lado.set_size_request(340, -1);
        lado.set_valign(gtk::Align::Center);
        lado.append(&circulo);
        lado.append(&titulo);
        lado.append(&texto);

        // Lado derecho: por qué paso vamos, el paso y los botones
        let fila_rayas = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        fila_rayas.set_homogeneous(true);
        fila_rayas.add_css_class("bienvenida-progreso");
        let mut rayas = Vec::new();
        for _ in 0..4 {
            let raya = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            raya.add_css_class("bienvenida-raya");
            fila_rayas.append(&raya);
            rayas.push(raya);
        }
        let paso = etiqueta("", "bienvenida-paso");
        let cabecera = gtk::Box::new(gtk::Orientation::Vertical, 0);
        cabecera.append(&fila_rayas);
        cabecera.append(&paso);

        let pila = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(220)
            .vexpand(true)
            .hhomogeneous(true)
            .vhomogeneous(true)
            .build();

        // 1. Antes de empezar (y el wifi)
        let comprobaciones = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pila.add_named(&pagina(&[comprobaciones.upcast_ref()]), Some("comprobar"));
        let (pagina_red, mirar_red) = red::pagina(self.i.canal.clone());
        pila.add_named(&pagina_red, Some("red"));

        // 2. El disco
        let lista = gtk::ListBox::new();
        lista.add_css_class("bienvenida-lista");
        lista.set_selection_mode(gtk::SelectionMode::Single);
        let yo = self.clone();
        lista.connect_row_selected(move |_, fila| {
            let elegido = fila.map(|f| f.index() as usize);
            yo.i.e.borrow_mut().elegido = elegido;
            if yo.i.e.borrow().paso == Paso::Disco {
                yo.partes_si_hay(|p| p.siguiente.set_sensitive(elegido.is_some()));
            }
        });
        let marco_lista = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&lista)
            .build();
        let pronto = gtk::Box::new(gtk::Orientation::Vertical, 2);
        pronto.add_css_class("instalador-pronto");
        pronto.append(&etiqueta("Kaze OS se queda con el disco entero.", "bienvenida-h2"));
        pronto.append(&etiqueta(
            "Instalar junto a Windows y cifrar el disco llegarán en una próxima versión.",
            "ajustes-nota",
        ));
        pila.add_named(&pagina(&[marco_lista.upcast_ref(), pronto.upcast_ref()]), Some("disco"));

        // 3. Último vistazo
        let resumen = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let casilla = gtk::CheckButton::new();
        let yo = self.clone();
        casilla.connect_toggled(move |casilla| {
            let marcada = casilla.is_active();
            if yo.i.e.borrow().paso == Paso::Confirmar {
                yo.partes_si_hay(|p| p.siguiente.set_sensitive(marcada));
            }
        });
        let marco_resumen = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&resumen)
            .build();
        pila.add_named(&pagina(&[marco_resumen.upcast_ref()]), Some("confirmar"));

        // 4. Instalando
        let caja_fases = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let mut fases = Vec::new();
        for fase in FASES {
            let estado = gtk::Stack::new();
            estado.set_size_request(18, 18);
            let punto = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            punto.add_css_class("instalador-pendiente");
            punto.set_halign(gtk::Align::Center);
            punto.set_valign(gtk::Align::Center);
            estado.add_named(&punto, Some("pendiente"));
            let girando = gtk::Spinner::new();
            girando.start();
            estado.add_named(&girando, Some("girando"));
            estado.add_named(&kaze_ui::iconos::imagen("marca", 16), Some("hecha"));
            estado.add_named(&kaze_ui::iconos::imagen("cerrar", 16), Some("fallida"));
            let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            fila.add_css_class("instalador-fase");
            fila.append(&estado);
            let nombre = etiqueta(fase.nombre(va_en_el_usb()), "instalador-fase-nombre");
            fila.append(&nombre);
            // Comprimir aparte solo hace falta si no se ha podido hacer al escribir
            fila.set_visible(fase != Fase::Compactar);
            caja_fases.append(&fila);
            fases.push((fila, estado, nombre));
        }
        let barra = gtk::ProgressBar::new();
        barra.add_css_class("instalador-progreso");
        let detalle = etiqueta("", "ajustes-nota");
        detalle.set_hexpand(true);
        detalle.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let porcentaje = etiqueta("0 %", "instalador-porcentaje");
        let fila_detalle = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        fila_detalle.append(&detalle);
        fila_detalle.append(&porcentaje);

        let diapositivas = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(500)
            .vexpand(true)
            .build();
        for (n, (icono, titulo, texto)) in DIAPOSITIVAS.iter().enumerate() {
            let textos = gtk::Box::new(gtk::Orientation::Vertical, 4);
            textos.set_valign(gtk::Align::Center);
            textos.append(&etiqueta(titulo, "instalador-diapositiva-titulo"));
            textos.append(&etiqueta(texto, "bienvenida-texto"));
            let imagen = kaze_ui::iconos::imagen(icono, 26);
            imagen.set_halign(gtk::Align::Center);
            imagen.set_valign(gtk::Align::Center);
            let redondel = gtk::CenterBox::new();
            redondel.add_css_class("instalador-redondel");
            redondel.add_css_class("icono-blanco");
            redondel.set_size_request(52, 52);
            redondel.set_halign(gtk::Align::Center);
            redondel.set_valign(gtk::Align::Center);
            redondel.set_center_widget(Some(&imagen));
            let diapositiva = gtk::Box::new(gtk::Orientation::Horizontal, 16);
            diapositiva.add_css_class("instalador-diapositiva");
            diapositiva.set_valign(gtk::Align::Center);
            diapositiva.append(&redondel);
            diapositiva.append(&textos);
            diapositivas.add_named(&diapositiva, Some(&n.to_string()));
        }

        let registro = gtk::TextBuffer::new(None);
        let vista = gtk::TextView::builder()
            .buffer(&registro)
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk::WrapMode::WordChar)
            .build();
        vista.add_css_class("instalador-registro");
        let marco_registro =
            gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&vista).build();
        marco_registro.set_visible(false);
        let detalles = gtk::Button::with_label("Ver los detalles");
        detalles.add_css_class("bienvenida-enlace");
        detalles.set_halign(gtk::Align::Start);
        {
            let (marco, diapositivas) = (marco_registro.clone(), diapositivas.clone());
            detalles.connect_clicked(move |boton| {
                let ver = !marco.is_visible();
                marco.set_visible(ver);
                diapositivas.set_visible(!ver);
                boton.set_label(if ver { "Ocultar los detalles" } else { "Ver los detalles" });
            });
        }
        pila.add_named(
            &pagina(&[
                caja_fases.upcast_ref(),
                barra.upcast_ref(),
                fila_detalle.upcast_ref(),
                diapositivas.upcast_ref(),
                marco_registro.upcast_ref(),
                detalles.upcast_ref(),
            ]),
            Some("instalando"),
        );

        // 5. El final (bien o mal): se rellena al llegar
        let fin = gtk::Box::new(gtk::Orientation::Vertical, 10);
        fin.set_vexpand(true);
        pila.add_named(&pagina(&[fin.upcast_ref()]), Some("fin"));

        // Botones
        let boton = |texto: &str, clase: &str| {
            let boton = gtk::Button::with_label(texto);
            boton.add_css_class(clase);
            boton.add_css_class("bienvenida-boton");
            boton
        };
        let cerrar = boton("Cerrar", "boton-secundario");
        let apagar = boton("Apagar", "boton-secundario");
        let reiniciar = boton("Reiniciar", "boton-secundario");
        let atras = boton("Atrás", "boton-secundario");
        let siguiente = boton("Siguiente", "boton-principal");
        let yo = self.clone();
        cerrar.connect_clicked(move |_| yo.ocultar());
        let yo = self.clone();
        apagar.connect_clicked(move |_| yo.energia("poweroff"));
        let yo = self.clone();
        reiniciar.connect_clicked(move |_| yo.energia("reboot"));
        let yo = self.clone();
        atras.connect_clicked(move |_| yo.atras());
        let yo = self.clone();
        siguiente.connect_clicked(move |_| yo.siguiente());
        let hueco = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        hueco.set_hexpand(true);
        let abajo = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        abajo.add_css_class("bienvenida-abajo");
        abajo.append(&cerrar);
        abajo.append(&apagar);
        abajo.append(&reiniciar);
        abajo.append(&hueco);
        abajo.append(&atras);
        abajo.append(&siguiente);

        let derecha = gtk::Box::new(gtk::Orientation::Vertical, 0);
        derecha.add_css_class("bienvenida-derecha");
        derecha.set_hexpand(true);
        derecha.append(&cabecera);
        derecha.append(&pila);
        derecha.append(&abajo);
        let pasos = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        pasos.append(&lado);
        pasos.append(&derecha);

        let marco = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::External)
            .propagate_natural_width(false)
            .propagate_natural_height(false)
            .child(&pasos)
            .build();
        let (ancho, alto) = gdk::Display::default()
            .and_then(|pantalla| pantalla.monitors().item(0))
            .and_then(|monitor| monitor.downcast::<gdk::Monitor>().ok())
            .map(|monitor| (monitor.geometry().width(), monitor.geometry().height()))
            .unwrap_or((1920, 1080));
        marco.set_size_request(1000.min(ancho - 40).max(640), 620.min(alto - 40).max(480));
        let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 0);
        tarjeta.add_css_class("bienvenida-tarjeta");
        tarjeta.add_css_class("instalador-tarjeta");
        tarjeta.set_halign(gtk::Align::Center);
        tarjeta.set_valign(gtk::Align::Center);
        tarjeta.set_overflow(gtk::Overflow::Hidden);
        tarjeta.append(&marco);
        raiz.add_overlay(&tarjeta);

        if demostracion() {
            let cartel = gtk::Label::new(Some("Modo demostración · no se toca ningún disco"));
            cartel.add_css_class("bienvenida-prueba");
            cartel.set_halign(gtk::Align::End);
            cartel.set_valign(gtk::Align::Start);
            cartel.set_margin_top(18);
            cartel.set_margin_end(18);
            raiz.add_overlay(&cartel);
        }

        // Esc cierra la demostración
        let teclas = gtk::EventControllerKey::new();
        let yo = self.clone();
        teclas.connect_key_pressed(move |_, tecla, _, _| {
            if tecla == gdk::Key::Escape {
                yo.ocultar();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        ventana.add_controller(teclas);
        ventana.set_child(Some(&raiz));

        Partes {
            ventana,
            pila,
            dibujo,
            titulo,
            texto,
            cabecera,
            rayas,
            paso,
            cerrar,
            apagar,
            reiniciar,
            atras,
            siguiente,
            comprobaciones,
            lista,
            resumen,
            casilla,
            fases,
            barra,
            detalle,
            porcentaje,
            diapositivas,
            registro,
            marco_registro,
            fin,
            mirar_red,
        }
    }

    fn partes_si_hay(&self, hacer: impl FnOnce(&Partes)) {
        let partes = self.i.partes.borrow().clone();
        if let Some(partes) = partes {
            hacer(&partes);
        }
    }

    // ------------------------------------------------------------------ pasos

    fn ir(&self, paso: Paso) {
        self.i.e.borrow_mut().paso = paso;
        let p = self.partes();
        let (dibujo, titulo, texto) = paso.lado();
        p.dibujo.set_paintable(ilustracion(dibujo).as_ref());
        p.titulo.set_text(titulo);
        p.texto.set_text(texto);
        for (n, raya) in p.rayas.iter().enumerate() {
            raya.remove_css_class("hecho");
            raya.remove_css_class("actual");
            if n < paso.numero() || paso == Paso::Hecho {
                raya.add_css_class("hecho");
            } else if n == paso.numero() {
                raya.add_css_class("actual");
            }
        }
        let nombre = match paso {
            Paso::Comprobar => "Antes de empezar",
            Paso::Red => "Internet",
            Paso::Disco => "El disco",
            Paso::Confirmar => "Último vistazo",
            _ => "Instalación",
        };
        p.paso.set_text(&format!("Paso {} de 4 · {nombre}", paso.numero() + 1));
        p.cabecera.set_visible(paso != Paso::Fallo);

        let (elegido, bloqueado, comprobando) = {
            let e = self.i.e.borrow();
            (e.elegido.is_some(), e.bloqueado, e.comprobando)
        };
        let demo = demostracion();
        // En Kaze OS en vivo se puede apagar o reiniciar (menos mientras se instala);
        // en la demostración, cerrar
        let solo = self.i.solo;
        p.cerrar.set_visible(!solo);
        p.apagar.set_visible(solo && paso != Paso::Instalando);
        p.reiniciar.set_visible(solo && !matches!(paso, Paso::Instalando | Paso::Hecho));
        p.atras.set_visible(true);
        p.atras.set_sensitive(true);
        p.atras.set_label("Atrás");
        p.siguiente.set_visible(true);
        p.siguiente.set_label("Siguiente");
        match paso {
            Paso::Comprobar => {
                p.atras.set_label("Volver a comprobar");
                p.atras.set_sensitive(!comprobando);
                p.siguiente.set_sensitive(!comprobando && (!bloqueado || demo));
            }
            Paso::Red => p.siguiente.set_visible(false),
            Paso::Disco => p.siguiente.set_sensitive(elegido),
            Paso::Confirmar => {
                p.siguiente.set_label("Instalar ahora");
                p.siguiente.set_sensitive(p.casilla.is_active());
            }
            Paso::Instalando => {
                p.cerrar.set_visible(false);
                p.atras.set_visible(false);
                p.siguiente.set_visible(false);
            }
            Paso::Hecho => {
                p.atras.set_visible(false);
                p.siguiente.set_label(if demo { "Cerrar la demostración" } else { "Reiniciar ahora" });
                p.siguiente.set_sensitive(true);
            }
            Paso::Fallo => {
                p.atras.set_visible(false);
                p.siguiente.set_label("Volver a intentarlo");
                p.siguiente.set_sensitive(true);
            }
        }
        p.pila.set_visible_child_name(paso.clave());
    }

    fn atras(&self) {
        let paso = self.i.e.borrow().paso;
        match paso {
            Paso::Comprobar => self.comprobar(),
            Paso::Red => {
                self.ir(Paso::Comprobar);
                self.comprobar();
            }
            Paso::Disco => self.ir(Paso::Comprobar),
            Paso::Confirmar => self.ir(Paso::Disco),
            _ => {}
        }
    }

    fn siguiente(&self) {
        let paso = self.i.e.borrow().paso;
        match paso {
            Paso::Comprobar => {
                self.llenar_discos();
                self.ir(Paso::Disco);
            }
            Paso::Disco => {
                self.llenar_resumen();
                self.ir(Paso::Confirmar);
            }
            Paso::Confirmar => self.instalar(),
            Paso::Hecho => {
                self.energia("reboot");
                if demostracion() {
                    self.ir(Paso::Comprobar);
                }
            }
            Paso::Fallo => {
                self.ir(Paso::Comprobar);
                self.comprobar();
            }
            Paso::Instalando | Paso::Red => {}
        }
    }

    /// Abre la página del wifi.
    fn ir_a_red(&self) {
        self.ir(Paso::Red);
        (self.partes().mirar_red)();
    }

    fn elegido(&self) -> Option<Disco> {
        let e = self.i.e.borrow();
        e.elegido.and_then(|n| e.discos.get(n).cloned())
    }

    // ---------------------------------------------------- 1. antes de empezar

    fn comprobar(&self) {
        if self.i.e.borrow().comprobando {
            return;
        }
        self.i.e.borrow_mut().comprobando = true;
        let p = self.partes();
        vaciar(&p.comprobaciones);
        let espera = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        espera.add_css_class("bienvenida-tarea");
        let girando = gtk::Spinner::new();
        girando.start();
        espera.append(&girando);
        espera.append(&gtk::Label::new(Some("Comprobando el equipo…")));
        p.comprobaciones.append(&espera);
        p.atras.set_sensitive(false);
        p.siguiente.set_sensitive(false);

        let yo = self.clone();
        glib::spawn_future_local(async move {
            let discos = leer_discos().await;
            let internet = ejecutar_con_tiempo(&["nmcli", "networking", "connectivity", "check"], 10)
                .await
                .map(|salida| salida.trim().to_string())
                .unwrap_or_default();
            let lista = comprobaciones(&internet, &discos);
            let bloqueado = lista.iter().any(|c| c.imprescindible && c.nota == Nota::Mal);
            {
                let mut e = yo.i.e.borrow_mut();
                e.discos = discos;
                e.elegido = None;
                e.bloqueado = bloqueado;
                e.comprobando = false;
            }
            let p = yo.partes();
            vaciar(&p.comprobaciones);
            for comprobacion in &lista {
                let fila = fila_comprobacion(comprobacion);
                // Sin Internet: conectarse a un wifi desde aquí mismo
                if comprobacion.titulo == INTERNET && comprobacion.nota != Nota::Bien {
                    let conectar = gtk::Button::with_label("Conectar");
                    conectar.add_css_class("boton-principal");
                    conectar.set_valign(gtk::Align::Center);
                    let para_ir = yo.clone();
                    conectar.connect_clicked(move |_| para_ir.ir_a_red());
                    fila.append(&conectar);
                }
                p.comprobaciones.append(&fila);
            }
            let pie = if bloqueado && demostracion() {
                "Falta algo imprescindible, pero como es una demostración puedes seguir."
            } else if bloqueado {
                "Arregla lo que está en rojo y pulsa «Volver a comprobar»."
            } else if lista.iter().any(|c| c.nota == Nota::Aviso) {
                "Puedes seguir, pero échale un ojo a lo que está en amarillo."
            } else {
                "Todo en orden. Cuando quieras."
            };
            let nota = etiqueta(pie, "ajustes-nota");
            nota.set_margin_top(6);
            p.comprobaciones.append(&nota);
            if yo.i.e.borrow().paso == Paso::Comprobar {
                yo.ir(Paso::Comprobar);
            }
        });
    }

    // ------------------------------------------------------------ 2. el disco

    fn llenar_discos(&self) {
        let discos = self.i.e.borrow().discos.clone();
        let p = self.partes();
        p.lista.remove_all();
        let mut primero = None;
        for (n, disco) in discos.iter().enumerate() {
            let fila = gtk::ListBoxRow::new();
            fila.set_child(Some(&fila_disco(disco)));
            if disco.pega().is_some() {
                fila.set_sensitive(false);
                fila.set_selectable(false);
                fila.set_activatable(false);
            } else if primero.is_none() {
                primero = Some(n);
            }
            p.lista.append(&fila);
        }
        // Si solo hay uno donde se puede, ya viene elegido
        let validos = discos.iter().filter(|d| d.pega().is_none()).count();
        if let (1, Some(n)) = (validos, primero) {
            p.lista.select_row(p.lista.row_at_index(n as i32).as_ref());
        }
    }

    // ------------------------------------------------------ 3. último vistazo

    fn llenar_resumen(&self) {
        let Some(disco) = self.elegido() else { return };
        let p = self.partes();
        p.casilla.set_active(false);
        vaciar(&p.resumen);

        let antes = gtk::Box::new(gtk::Orientation::Vertical, 4);
        antes.append(&etiqueta("Ahora", "bienvenida-h2"));
        antes.append(&barra_disco(&disco, 560));
        antes.append(&etiqueta(&leyenda(&disco), "ajustes-nota"));
        let despues = gtk::Box::new(gtk::Orientation::Vertical, 4);
        despues.append(&etiqueta("Después", "bienvenida-h2"));
        let nueva = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        nueva.add_css_class("instalador-barra");
        nueva.set_halign(gtk::Align::Start);
        for (clase, ancho) in [("arranque", 28), ("kaze", 530)] {
            let parte = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            parte.add_css_class("instalador-parte");
            parte.add_css_class(clase);
            parte.set_size_request(ancho, 14);
            nueva.append(&parte);
        }
        despues.append(&nueva);
        despues.append(&etiqueta(&format!("Kaze OS · {}", discos::tamano(disco.tamano)), "ajustes-nota"));
        p.resumen.append(&antes);
        p.resumen.append(&despues);

        let se_borra = match disco.contenido {
            discos::Contenido::Vacio => "Nada: el disco está vacío".to_string(),
            discos::Contenido::Windows => "Windows, sus programas y todos los archivos del disco".to_string(),
            discos::Contenido::Kaze => "El Kaze OS que hay instalado, con sus cuentas y archivos".to_string(),
            discos::Contenido::Linux => "El Linux que hay instalado y todos sus archivos".to_string(),
            discos::Contenido::Datos => "Todos los archivos que hay en el disco".to_string(),
        };
        let filas = gtk::Box::new(gtk::Orientation::Vertical, 0);
        filas.set_margin_top(6);
        for (icono, que, valor) in [
            (disco.clase.icono(), "Disco", format!("{} · {} ({})", disco.modelo, discos::tamano(disco.tamano), disco.ruta)),
            ("eliminar", "Se borra", se_borra),
            ("reloj", "Tardará", if va_en_el_usb() {
                if disco.clase == discos::Clase::Hdd {
                    "Unos 20–30 minutos (es un disco duro mecánico; en un SSD, la mitad)".to_string()
                } else {
                    "Unos 10–15 minutos. No hace falta Internet".to_string()
                }
            } else {
                "Entre 15 y 40 minutos: se descargan unos 5 GB".to_string()
            }),
            ("persona", "Después", "Reinicias y la Bienvenida te ayuda a crear tu cuenta".to_string()),
        ] {
            let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            fila.add_css_class("bienvenida-resumen-fila");
            fila.append(&kaze_ui::iconos::imagen(icono, 18));
            let que = etiqueta(que, "bienvenida-dato");
            que.set_size_request(92, -1);
            fila.append(&que);
            let valor = etiqueta(&valor, "instalador-valor");
            valor.set_hexpand(true);
            fila.append(&valor);
            filas.append(&fila);
        }
        p.resumen.append(&filas);

        let aviso = gtk::Box::new(gtk::Orientation::Vertical, 6);
        aviso.add_css_class("instalador-peligro");
        aviso.set_margin_top(6);
        let texto = if disco.contenido == discos::Contenido::Vacio {
            "El disco se formateará entero. Esto no se puede deshacer."
        } else {
            "Lo que hay en este disco se perderá para siempre. Si hay algo que quieras conservar (fotos, documentos…), cópialo antes a otro sitio."
        };
        aviso.append(&etiqueta(texto, "instalador-peligro-texto"));
        if let Some(padre) = p.casilla.parent().and_then(|padre| padre.downcast::<gtk::Box>().ok()) {
            padre.remove(&p.casilla);
        }
        p.casilla.set_label(Some(&format!("Entiendo que se borrará todo lo que hay en «{}»", disco.modelo)));
        aviso.append(&p.casilla);
        p.resumen.append(&aviso);
    }

    // ---------------------------------------------------------- 4. instalando

    fn instalar(&self) {
        let Some(disco) = self.elegido() else { return };
        let demo = demostracion();
        let ayudante = std::env::var("KAZE_INSTALAR_AYUDANTE").unwrap_or_else(|_| AYUDANTE.to_string());
        let mut orden: Vec<String> = Vec::new();
        if demo {
            orden.extend([ayudante, "--simular".into()]);
        } else {
            orden.extend(["sudo".into(), "-n".into(), ayudante]);
        }
        orden.extend(["--disco".into(), disco.ruta.clone()]);

        {
            let ahora = Instant::now();
            let mut e = self.i.e.borrow_mut();
            e.fase = Fase::Preparar;
            e.inicio = ahora;
            e.inicio_fase = ahora;
            e.usb = va_en_el_usb();
            e.red_inicio = escrito(&disco.ruta);
            e.red_antes = (0, ahora);
            e.velocidad = 0.0;
            e.descarga = 0;
            e.exacto = None;
            e.mostrado = 0.0;
            e.registro.clear();
            e.error = None;
            e.terminado = false;
            e.diapositiva = 0;
        }
        let p = self.partes();
        p.registro.set_text("");
        p.barra.set_fraction(0.0);
        p.porcentaje.set_text("0 %");
        p.detalle.set_text("Empezando…");
        p.diapositivas.set_visible_child_name("0");
        self.pintar_fases(None);
        self.ir(Paso::Instalando);
        // Que la pantalla no se apague ni el equipo se duerma a medias
        self.i.canal.enviar(&Orden::InhibirInactividad { activo: true });

        let argumentos: Vec<&OsStr> = orden.iter().map(OsStr::new).collect();
        let proceso = match gio::Subprocess::newv(
            &argumentos,
            gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_MERGE,
        ) {
            Ok(proceso) => proceso,
            Err(error) => {
                self.linea(&format!("No se ha podido arrancar el instalador: {error}"));
                self.i.e.borrow_mut().error = Some("No se ha podido arrancar el instalador".into());
                self.acabar();
                return;
            }
        };
        let Some(salida) = proceso.stdout_pipe() else { return };
        let flujo = gio::DataInputStream::new(&salida);
        let yo = self.clone();
        glib::spawn_future_local(async move {
            while let Ok(Some(linea)) = flujo.read_line_utf8_future(glib::Priority::DEFAULT).await {
                yo.linea(&linea);
            }
            let _ = proceso.wait_future().await;
            yo.acabar();
        });

        // El latido: la barra, lo que queda y las diapositivas
        let yo = self.clone();
        let mut latidos = 0u32;
        glib::timeout_add_local(Duration::from_millis(500), move || {
            if yo.i.e.borrow().paso != Paso::Instalando {
                return glib::ControlFlow::Break;
            }
            latidos += 1;
            yo.latido(latidos.is_multiple_of(18));
            glib::ControlFlow::Continue
        });
    }

    /// Una línea que ha escrito el ayudante.
    fn linea(&self, linea: &str) {
        let que = progreso::leer(linea);
        let mut nueva_fase = None;
        {
            let mut e = self.i.e.borrow_mut();
            match &que {
                Linea::Fase(fase) => nueva_fase = Some(*fase),
                Linea::Avance(n) => e.exacto = Some(*n),
                Linea::Descarga(bytes) => {
                    e.descarga = *bytes;
                    nueva_fase = Some(Fase::Descargar);
                }
                Linea::Origen(usb) => e.usb = *usb,
                Linea::Error(texto) => e.error = Some(texto.clone()),
                Linea::Fin => e.terminado = true,
                Linea::Texto => {}
            }
        }
        // Al registro va todo menos las órdenes para el instalador
        let para_registro = match &que {
            Linea::Error(texto) => Some(format!("Error: {texto}\n")),
            _ if linea.starts_with("@kaze ") => None,
            _ => Some(format!("{linea}\n")),
        };
        if let Some(texto) = para_registro {
            self.i.e.borrow_mut().registro.push_str(&texto);
            let p = self.partes();
            let mut fin = p.registro.end_iter();
            p.registro.insert(&mut fin, &texto);
            let barra = p.marco_registro.vadjustment();
            glib::idle_add_local_once(move || barra.set_value(barra.upper()));
        }
        if let Some(fase) = nueva_fase {
            self.poner_fase(fase);
        }
    }

    /// Las fases solo avanzan.
    fn poner_fase(&self, fase: Fase) {
        {
            let mut e = self.i.e.borrow_mut();
            if fase <= e.fase {
                return;
            }
            e.fase = fase;
            e.inicio_fase = Instant::now();
        }
        self.pintar_fases(None);
    }

    /// Pinta la lista de fases: hechas, la que está en marcha y las que faltan
    /// (`fallida`: la que estaba en marcha ha fallado; `Some(true)`: todas hechas).
    fn pintar_fases(&self, final_: Option<bool>) {
        let (actual, usb) = {
            let e = self.i.e.borrow();
            (e.fase, e.usb)
        };
        let p = self.partes();
        for (fase, (fila, estado, nombre)) in FASES.iter().zip(&p.fases) {
            nombre.set_text(fase.nombre(usb));
            if *fase == Fase::Compactar {
                fila.set_visible(actual == Fase::Compactar);
            }
            fila.remove_css_class("pendiente");
            fila.remove_css_class("actual");
            let nombre = if *fase < actual || final_ == Some(true) {
                "hecha"
            } else if *fase == actual {
                fila.add_css_class("actual");
                if final_ == Some(false) { "fallida" } else { "girando" }
            } else {
                fila.add_css_class("pendiente");
                "pendiente"
            };
            estado.set_visible_child_name(nombre);
        }
    }

    fn latido(&self, cambiar_diapositiva: bool) {
        let ahora = Instant::now();
        let ruta = self.elegido().map(|d| d.ruta).unwrap_or_default();
        let (fraccion, texto, diapositiva) = {
            let mut e = self.i.e.borrow_mut();
            let total = if e.descarga > 0 { e.descarga } else { DESCARGA_HABITUAL };
            let (desde, hasta) = Fase::Descargar.tramo();
            let descargado = match e.exacto {
                // En la simulación, lo "descargado" sale del avance
                Some(n) => {
                    let dentro = ((n as f64 / 100.0 - desde) / (hasta - desde)).clamp(0.0, 1.0);
                    (total as f64 * dentro) as u64
                }
                // Lo que va escrito en el disco (más o menos lo que ocupa Kaze OS comprimido)
                None => (escrito(&ruta).saturating_sub(e.red_inicio) as f64 / 1.12) as u64,
            };
            // Velocidad, suavizada
            let (antes, cuando) = e.red_antes;
            let segundos = ahora.duration_since(cuando).as_secs_f64();
            if segundos >= 1.0 {
                let instantanea = descargado.saturating_sub(antes) as f64 / segundos;
                e.velocidad = if e.velocidad == 0.0 { instantanea } else { e.velocidad * 0.7 + instantanea * 0.3 };
                e.red_antes = (descargado, ahora);
            }
            let en_fase = ahora.duration_since(e.inicio_fase).as_secs_f64();
            let fraccion = match e.exacto {
                Some(n) => n as f64 / 100.0,
                None => progreso::avance(e.fase, descargado, total, en_fase),
            };
            e.mostrado = e.mostrado.max(fraccion).min(0.995);
            let texto = match e.fase {
                Fase::Preparar => "Preparando el disco…".to_string(),
                Fase::Descargar => {
                    let mut texto = format!(
                        "{} · {} de {}",
                        if e.usb { "Copiando desde el USB" } else { "Descargando e instalando" },
                        progreso::cuanto(descargado.min(total)),
                        progreso::cuanto(total)
                    );
                    if e.velocidad > 50_000.0 {
                        texto.push_str(&format!(" · {}/s", progreso::cuanto(e.velocidad as u64)));
                        let queda = (total.saturating_sub(descargado)) as f64 / e.velocidad + 90.0;
                        texto.push_str(&format!(" · quedan unos {}", progreso::duracion(queda as u64)));
                    }
                    texto
                }
                Fase::Instalar => "Colocando Kaze OS en el disco…".to_string(),
                Fase::Arranque => "Preparando el arranque…".to_string(),
                Fase::Compactar => "Comprimiendo el sistema para que ocupe menos…".to_string(),
                Fase::Rematar => "Últimos detalles…".to_string(),
            };
            if cambiar_diapositiva {
                e.diapositiva = (e.diapositiva + 1) % DIAPOSITIVAS.len();
            }
            drop(e);
            let e = self.i.e.borrow();
            (e.mostrado, texto, e.diapositiva)
        };
        let p = self.partes();
        p.barra.set_fraction(fraccion);
        p.porcentaje.set_text(&format!("{:.0} %", fraccion * 100.0));
        p.detalle.set_text(&texto);
        if cambiar_diapositiva {
            p.diapositivas.set_visible_child_name(&diapositiva.to_string());
        }
    }

    // ------------------------------------------------------------ 5. el final

    /// El ayudante ha terminado: bien (dijo "fin") o mal.
    fn acabar(&self) {
        self.i.canal.enviar(&Orden::InhibirInactividad { activo: false });
        let (bien, error, registro, duracion) = {
            let mut e = self.i.e.borrow_mut();
            e.duracion = e.inicio.elapsed().as_secs();
            let bien = e.terminado && e.error.is_none();
            (bien, e.error.clone(), e.registro.clone(), e.duracion)
        };
        let disco = self.elegido();
        let p = self.partes();
        vaciar(&p.fin);
        if bien {
            self.pintar_fases(Some(true));
            let externo = disco.as_ref().is_some_and(|d| d.clase == discos::Clase::Usb);
            let donde = disco.map(|d| d.modelo).unwrap_or_default();
            p.fin.append(&etiqueta(
                &format!("Instalado en «{donde}» en {}.", progreso::duracion(duracion)),
                "bienvenida-texto",
            ));
            let pasos: [(&str, &str, &str); 3] = [
                ("reiniciar", "Reinicia el equipo", "Pulsa «Reiniciar ahora»."),
                (
                    "usb",
                    "Quita el USB",
                    "Sácalo cuando la pantalla se quede en negro, para que el equipo arranque desde el disco.",
                ),
                (
                    "persona",
                    "Crea tu cuenta",
                    "La Bienvenida te pedirá idioma, teclado y tu nombre. Dos minutos y Kaze es tuyo.",
                ),
            ];
            for (n, (icono, titulo, texto)) in pasos.iter().enumerate() {
                let fila = gtk::Box::new(gtk::Orientation::Horizontal, 14);
                fila.add_css_class("bienvenida-tarea");
                let numero = gtk::Label::new(Some(&(n + 1).to_string()));
                numero.add_css_class("instalador-numero");
                numero.set_valign(gtk::Align::Center);
                fila.append(&numero);
                let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
                textos.set_hexpand(true);
                textos.append(&etiqueta(titulo, "instalador-diapositiva-titulo"));
                textos.append(&etiqueta(texto, "ajustes-nota"));
                fila.append(&textos);
                fila.append(&kaze_ui::iconos::imagen(icono, 20));
                p.fin.append(&fila);
            }
            let pie = if externo {
                "Lo has instalado en un disco externo: para arrancar desde él, elígelo en el menú de arranque del equipo (suele ser F12, F9 o Esc al encender)."
            } else {
                "¿Vuelve a salir este instalador? El equipo sigue arrancando desde el USB: quítalo, o elige el disco en el menú de arranque (suele ser F12, F9 o Esc al encender)."
            };
            let pie = etiqueta(pie, "ajustes-nota");
            pie.set_margin_top(6);
            p.fin.append(&pie);
            self.ir(Paso::Hecho);
        } else {
            self.pintar_fases(Some(false));
            let motivo = error.unwrap_or_else(|| "El instalador se ha cerrado antes de terminar".to_string());
            p.fin.append(&etiqueta(progreso::pista(&registro), "instalador-valor"));
            p.fin.append(&etiqueta(&motivo, "bienvenida-aviso"));
            let memoria = gtk::TextBuffer::new(None);
            memoria.set_text(&registro);
            let vista = gtk::TextView::builder()
                .buffer(&memoria)
                .editable(false)
                .cursor_visible(false)
                .monospace(true)
                .wrap_mode(gtk::WrapMode::WordChar)
                .build();
            vista.add_css_class("instalador-registro");
            let marco =
                gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&vista).build();
            let barra = marco.vadjustment();
            glib::idle_add_local_once(move || barra.set_value(barra.upper()));
            p.fin.append(&marco);
            p.fin.append(&etiqueta(&format!("El registro completo está en {REGISTRO}"), "ajustes-nota"));
            self.ir(Paso::Fallo);
        }
        p.barra.set_fraction(if bien { 1.0 } else { p.barra.fraction() });
    }
}

// ------------------------------------------------------------------ piezas

fn etiqueta(texto: &str, clase: &str) -> gtk::Label {
    let etiqueta = gtk::Label::new(Some(texto));
    etiqueta.add_css_class(clase);
    etiqueta.set_xalign(0.0);
    etiqueta.set_wrap(true);
    etiqueta
}

fn pagina(piezas: &[&gtk::Widget]) -> gtk::Box {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 10);
    pagina.add_css_class("bienvenida-pagina");
    for pieza in piezas {
        pagina.append(*pieza);
    }
    pagina
}

fn vaciar(caja: &gtk::Box) {
    while let Some(hijo) = caja.first_child() {
        caja.remove(&hijo);
    }
}

fn fila_comprobacion(comprobacion: &Comprobacion) -> gtk::Box {
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 1);
    textos.set_hexpand(true);
    textos.append(&etiqueta(comprobacion.titulo, "instalador-diapositiva-titulo"));
    textos.append(&etiqueta(&comprobacion.detalle, "ajustes-nota"));
    let punto = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    punto.add_css_class("instalador-punto");
    punto.add_css_class(match comprobacion.nota {
        Nota::Bien => "nota-bien",
        Nota::Aviso => "nota-aviso",
        Nota::Mal => "nota-mal",
    });
    punto.set_valign(gtk::Align::Center);
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    fila.add_css_class("bienvenida-tarea");
    let icono = kaze_ui::iconos::imagen(comprobacion.icono, 20);
    icono.set_valign(gtk::Align::Center);
    fila.append(&icono);
    fila.append(&textos);
    fila.append(&punto);
    fila
}

fn fila_disco(disco: &Disco) -> gtk::Box {
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 3);
    textos.set_hexpand(true);
    textos.append(&etiqueta(&disco.modelo, "instalador-diapositiva-titulo"));
    textos.append(&etiqueta(
        &format!("{} · {} · {}", discos::tamano(disco.tamano), disco.clase.nombre(), disco.ruta),
        "ajustes-nota",
    ));
    textos.append(&barra_disco(disco, 440));
    let pie = match disco.pega() {
        Some(pega) => pega,
        None if disco.clase == discos::Clase::Hdd => {
            format!("{} · Disco mecánico: Kaze irá más lento que en un SSD", leyenda(disco))
        }
        None => leyenda(disco),
    };
    textos.append(&etiqueta(&pie, "ajustes-nota"));
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    fila.add_css_class("instalador-disco");
    let icono = kaze_ui::iconos::imagen(disco.clase.icono(), 28);
    icono.set_valign(gtk::Align::Start);
    icono.set_margin_top(2);
    fila.append(&icono);
    fila.append(&textos);
    fila
}

/// "Contiene Windows · Arranque 273 MB, Windows 255 GB"
fn leyenda(disco: &Disco) -> String {
    let mut partes: Vec<(&str, u64)> = Vec::new();
    for particion in &disco.particiones {
        match partes.iter_mut().find(|(que, _)| *que == particion.que) {
            Some((_, tamano)) => *tamano += particion.tamano,
            None => partes.push((particion.que, particion.tamano)),
        }
    }
    if partes.is_empty() {
        return disco.contenido.nombre().to_string();
    }
    let lista: Vec<String> = partes.iter().map(|(que, tamano)| format!("{que} {}", discos::tamano(*tamano))).collect();
    format!("{} · {}", disco.contenido.nombre(), lista.join(", "))
}

/// El disco dibujado como una barra, con sus particiones a escala.
fn barra_disco(disco: &Disco, ancho: i32) -> gtk::Box {
    let barra = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    barra.add_css_class("instalador-barra");
    barra.set_halign(gtk::Align::Start);
    let mut trozos: Vec<(&str, u64)> = disco.particiones.iter().map(|p| (p.color, p.tamano)).collect();
    let ocupado: u64 = trozos.iter().map(|(_, tamano)| tamano).sum();
    if disco.tamano > ocupado && (disco.tamano - ocupado) as f64 / disco.tamano as f64 > 0.01 {
        trozos.push(("nada", disco.tamano - ocupado));
    }
    for (clase, tamano) in trozos {
        let parte = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        parte.add_css_class("instalador-parte");
        parte.add_css_class(clase);
        let pixeles = (tamano as f64 / disco.tamano.max(1) as f64 * ancho as f64) as i32;
        parte.set_size_request(pixeles.clamp(6, ancho), 14);
        barra.append(&parte);
    }
    barra
}

// ------------------------------------------------------------ el equipo

async fn leer_discos() -> Vec<Disco> {
    // Para pruebas: una salida de lsblk guardada en un archivo
    if let Some(archivo) = std::env::var_os("KAZE_INSTALAR_DISCOS") {
        return discos::leer(&std::fs::read_to_string(archivo).unwrap_or_default());
    }
    match ejecutar_con_tiempo(discos::LSBLK, 10).await {
        Ok(json) => discos::leer(&json),
        Err(_) => Vec::new(),
    }
}

const INTERNET: &str = "Conexión a Internet";

fn comprobaciones(internet: &str, discos: &[Disco]) -> Vec<Comprobacion> {
    let mut lista = Vec::new();

    // Internet: Kaze OS se descarga al instalar
    let usb = va_en_el_usb();
    let (nota, detalle) = match (internet, usb) {
        ("full", true) => (Nota::Bien, "Conectado. No hace falta para instalar, pero el equipo ya tendrá la red guardada."),
        ("full", false) => (Nota::Bien, "Conectado. Kaze OS se descarga durante la instalación (unos 5 GB)."),
        (_, true) => (
            Nota::Aviso,
            "Sin conexión. No hace falta: Kaze OS va en este USB. Si te conectas, el equipo ya tendrá la red guardada.",
        ),
        ("portal", false) => (Nota::Mal, "Esta red pide iniciar sesión en una página antes de dejarte navegar."),
        ("limited", false) => (Nota::Mal, "Hay red, pero no llega a Internet."),
        _ => (Nota::Mal, "Sin conexión. Conéctate a un wifi o enchufa un cable de red."),
    };
    lista.push(Comprobacion {
        icono: if nota == Nota::Bien { "wifi_4" } else { "red_no" },
        titulo: INTERNET,
        detalle: detalle.into(),
        nota,
        imprescindible: true,
    });

    // Un disco donde quepa
    let validos: Vec<&Disco> = discos.iter().filter(|d| d.pega().is_none()).collect();
    let mayor = validos.iter().map(|d| d.tamano).max().unwrap_or(0);
    let (nota, detalle) = if validos.is_empty() {
        (Nota::Mal, format!("No hay ningún disco de al menos {} donde instalar.", discos::MINIMO_TEXTO))
    } else if mayor < discos::RECOMENDADO {
        (
            Nota::Aviso,
            format!(
                "Hay sitio ({}), pero va justo: recomendamos {} o más.",
                discos::tamano(mayor),
                discos::RECOMENDADO_TEXTO
            ),
        )
    } else if validos.len() == 1 {
        (Nota::Bien, format!("{} · {}", validos[0].modelo, discos::tamano(validos[0].tamano)))
    } else {
        (Nota::Bien, format!("{} discos donde elegir", validos.len()))
    };
    lista.push(Comprobacion { icono: "disco", titulo: "Un disco donde instalar", detalle, nota, imprescindible: true });

    // La corriente
    let (nota, detalle) = match energia() {
        Energia::Fija => (Nota::Bien, "Equipo de sobremesa, enchufado a la corriente.".to_string()),
        Energia::Enchufado => (Nota::Bien, "El cargador está enchufado.".to_string()),
        Energia::Bateria(carga) => (
            Nota::Aviso,
            format!("Funcionando con batería ({carga} %). Enchufa el cargador: si se apaga a medias, hay que empezar de nuevo."),
        ),
    };
    lista.push(Comprobacion { icono: "enchufe", titulo: "Corriente", detalle, nota, imprescindible: false });

    // La memoria
    let gigas = memoria() as f64 / 1e6;
    let (nota, detalle) = if gigas >= 3.5 {
        (Nota::Bien, format!("{gigas:.0} GB de memoria. De sobra."))
    } else {
        let gigas = format!("{gigas:.1}").replace('.', ",");
        (Nota::Aviso, format!("{gigas} GB de memoria. Kaze funciona, pero irá más a gusto con 4 GB o más."))
    };
    lista.push(Comprobacion { icono: "chip", titulo: "Memoria", detalle, nota, imprescindible: false });

    // El arranque
    let uefi = std::path::Path::new("/sys/firmware/efi").exists();
    let (nota, detalle) = match (uefi, arranque_seguro()) {
        (true, Some(true)) => (Nota::Bien, "UEFI con arranque seguro activado. Kaze OS es compatible."),
        (true, _) => (Nota::Bien, "UEFI. Es lo que Kaze OS necesita."),
        (false, _) => (Nota::Aviso, "Arranque antiguo (BIOS). Debería funcionar, pero Kaze OS está pensado para UEFI."),
    };
    lista.push(Comprobacion { icono: "candado", titulo: "Arranque del equipo", detalle: detalle.into(), nota, imprescindible: false });

    // La gráfica: con una NVIDIA, sus drivers llegan solos después de instalar
    if nvidia_con_driver(std::path::Path::new("/sys/bus/pci/devices")) {
        lista.push(Comprobacion {
            icono: "chip",
            titulo: "Gráfica NVIDIA",
            detalle: "Funciona desde el primer momento. El driver de NVIDIA que le toca a tu tarjeta se descarga solo la primera vez que haya Internet (o cuando quieras, en Configuración → Gráfica).".into(),
            nota: Nota::Bien,
            imprescindible: false,
        });
    }

    lista
}

/// ¿Hay una gráfica NVIDIA de las que tienen driver de NVIDIA en Kaze OS (de las
/// GTX 745/750 y GTX 9xx en adelante)? Lo mismo que mira `kaze-grafica` en el
/// sistema instalado.
fn nvidia_con_driver(dispositivos: &std::path::Path) -> bool {
    let Ok(entradas) = std::fs::read_dir(dispositivos) else { return false };
    entradas.flatten().any(|entrada| {
        let leer = |nombre: &str| std::fs::read_to_string(entrada.path().join(nombre)).unwrap_or_default();
        let numero = |texto: &str| u32::from_str_radix(texto.trim().trim_start_matches("0x"), 16).unwrap_or(0);
        // Fabricante NVIDIA, de tipo "pantalla" y de 2014 en adelante
        numero(&leer("vendor")) == 0x10de && numero(&leer("class")) >> 16 == 0x03 && numero(&leer("device")) >= 0x1340
    })
}

enum Energia {
    /// Sin batería
    Fija,
    Enchufado,
    Bateria(u8),
}

fn energia() -> Energia {
    let leer = |ruta: std::path::PathBuf| std::fs::read_to_string(ruta).unwrap_or_default().trim().to_string();
    let mut bateria = None;
    let mut enchufado = false;
    if let Ok(fuentes) = std::fs::read_dir("/sys/class/power_supply") {
        for fuente in fuentes.flatten() {
            let ruta = fuente.path();
            match leer(ruta.join("type")).as_str() {
                "Battery" if leer(ruta.join("scope")) != "Device" => {
                    bateria = Some(leer(ruta.join("capacity")).parse::<u8>().unwrap_or(0));
                }
                "Mains" | "USB" | "USB_PD" if leer(ruta.join("online")) == "1" => enchufado = true,
                _ => {}
            }
        }
    }
    match (bateria, enchufado) {
        (None, _) => Energia::Fija,
        (Some(_), true) => Energia::Enchufado,
        (Some(carga), false) => Energia::Bateria(carga),
    }
}

/// Memoria del equipo, en kB.
fn memoria() -> u64 {
    std::fs::read_to_string("/proc/meminfo")
        .unwrap_or_default()
        .lines()
        .find_map(|linea| linea.strip_prefix("MemTotal:"))
        .and_then(|resto| resto.split_whitespace().next())
        .and_then(|numero| numero.parse().ok())
        .unwrap_or(0)
}

fn arranque_seguro() -> Option<bool> {
    let datos = std::fs::read("/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c").ok()?;
    datos.get(4).map(|activo| *activo == 1)
}

/// Bytes escritos en un disco ("/dev/sda") desde que arrancó el equipo.
fn escrito(ruta: &str) -> u64 {
    let nombre = ruta.rsplit('/').next().unwrap_or(ruta);
    std::fs::read_to_string(format!("/sys/block/{nombre}/stat"))
        .ok()
        .and_then(|texto| texto.split_whitespace().nth(6).and_then(|sectores| sectores.parse::<u64>().ok()))
        .map(|sectores| sectores * 512)
        .unwrap_or(0)
}

#[cfg(test)]
mod pruebas {
    use super::nvidia_con_driver;

    fn tarjeta(carpeta: &std::path::Path, nombre: &str, fabricante: &str, clase: &str, modelo: &str) {
        let ruta = carpeta.join(nombre);
        std::fs::create_dir_all(&ruta).unwrap();
        std::fs::write(ruta.join("vendor"), format!("{fabricante}\n")).unwrap();
        std::fs::write(ruta.join("class"), format!("{clase}\n")).unwrap();
        std::fs::write(ruta.join("device"), format!("{modelo}\n")).unwrap();
    }

    #[test]
    fn reconoce_las_nvidia_con_driver() {
        let base = std::env::temp_dir().join(format!("kaze-prueba-pci-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        // Una RTX 4060 de portátil (la del LOQ) y su tarjeta de sonido
        let rtx = base.join("rtx");
        tarjeta(&rtx, "0000:01:00.0", "0x10de", "0x030000", "0x28e0");
        tarjeta(&rtx, "0000:01:00.1", "0x10de", "0x040300", "0x22be");
        assert!(nvidia_con_driver(&rtx));
        // Una GTX 1050 (la del driver 580) con una integrada de Intel
        let de_antes = base.join("de-antes");
        tarjeta(&de_antes, "0000:01:00.0", "0x10de", "0x030000", "0x1c8d");
        tarjeta(&de_antes, "0000:00:02.0", "0x8086", "0x030000", "0x9a49");
        assert!(nvidia_con_driver(&de_antes));
        // Una GT 710: para esa ya no hay driver de NVIDIA
        let vieja = base.join("vieja");
        tarjeta(&vieja, "0000:01:00.0", "0x10de", "0x030000", "0x128b");
        assert!(!nvidia_con_driver(&vieja));
        // Solo el sonido de una NVIDIA moderna no cuenta
        let sonido = base.join("sonido");
        tarjeta(&sonido, "0000:01:00.1", "0x10de", "0x040300", "0x2e00");
        assert!(!nvidia_con_driver(&sonido));
        assert!(!nvidia_con_driver(&base.join("no-existe")));
        let _ = std::fs::remove_dir_all(&base);
    }
}
