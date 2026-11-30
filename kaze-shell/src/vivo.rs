//! Kaze OS "en vivo": cuando arrancas desde el USB sin instalar nada.
//!
//! La ISO en vivo de Kaze OS trae el archivo `/usr/share/kaze/vivo`. Con él, al
//! entrar sale una tarjeta: **Probar Kaze OS** (se cierra y lo usas tal cual; nada
//! se guarda en el equipo) o **Instalar Kaze OS**. El instalador se abre también
//! desde el menú inicio ("Instalar Kaze OS") o con `kaze-shell --instalar`.
//!
//! Para verla sin la ISO (pruebas): `KAZE_VIVO=1`.

use std::{cell::RefCell, rc::Rc};

use gtk::{gdk, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

const LOGO: &[u8] = include_bytes!("../recursos/logo.png");

/// ¿Estamos en la ISO en vivo?
pub fn en_vivo() -> bool {
    std::env::var_os("KAZE_VIVO").is_some() || std::path::Path::new("/usr/share/kaze/vivo").exists()
}

/// Qué cara de la tarjeta se enseña.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cara {
    /// "Estás probando Kaze OS": probar o instalar
    Hola,
    /// El instalador
    Instalar,
}

#[derive(Clone)]
pub struct Vivo {
    app: gtk::Application,
    abierta: Rc<RefCell<Option<(gtk::ApplicationWindow, gtk::Stack)>>>,
}

impl Vivo {
    pub fn nuevo(app: &gtk::Application) -> Self {
        Vivo { app: app.clone(), abierta: Rc::default() }
    }

    /// Al entrar en la sesión en vivo, la tarjeta sale sola (una vez por sesión:
    /// si la shell se reinicia, no vuelve a salir).
    pub fn saludar_si_toca(&self) {
        if !en_vivo() {
            return;
        }
        let marca = glib::user_runtime_dir().join("kaze-vivo-visto");
        if marca.exists() {
            return;
        }
        let _ = std::fs::write(&marca, "");
        self.abrir(Cara::Hola);
    }

    pub fn abrir(&self, cara: Cara) {
        let nombre = match cara {
            Cara::Hola => "hola",
            Cara::Instalar => "instalar",
        };
        if let Some((ventana, pila)) = self.abierta.borrow().as_ref() {
            pila.set_visible_child_name(nombre);
            ventana.present();
            return;
        }
        let (ventana, pila) = self.construir();
        pila.set_visible_child_name(nombre);
        ventana.present();
        self.abierta.replace(Some((ventana, pila)));
    }

    fn cerrar(&self) {
        if let Some((ventana, _)) = self.abierta.take() {
            ventana.destroy();
        }
    }

    fn construir(&self) -> (gtk::ApplicationWindow, gtk::Stack) {
        let ventana = gtk::ApplicationWindow::new(&self.app);
        ventana.add_css_class("bienvenida");
        ventana.init_layer_shell();
        ventana.set_layer(Layer::Overlay);
        ventana.set_namespace(Some("kaze-vivo"));
        for borde in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            ventana.set_anchor(borde, true);
        }
        ventana.set_exclusive_zone(-1);
        ventana.set_keyboard_mode(KeyboardMode::Exclusive);

        // Detrás, tu fondo difuminado con un velo (como la Bienvenida)
        let fondo = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).can_shrink(true).build();
        fondo.add_css_class("bienvenida-difuminado");
        fondo.set_paintable(crate::bloqueo::fondo_difuminado().as_ref());
        let velo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        velo.add_css_class("bienvenida-velo");
        let raiz = gtk::Overlay::new();
        raiz.set_child(Some(&fondo));
        raiz.add_overlay(&velo);

        let pila = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(250)
            .build();
        pila.add_named(&self.cara_hola(&pila), Some("hola"));
        pila.add_named(&self.cara_instalar(&pila), Some("instalar"));

        let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 0);
        tarjeta.add_css_class("bienvenida-tarjeta");
        tarjeta.set_halign(gtk::Align::Center);
        tarjeta.set_valign(gtk::Align::Center);
        tarjeta.set_size_request(620, 440);
        tarjeta.append(&pila);
        raiz.add_overlay(&tarjeta);

        // Esc: seguir probando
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
        ventana.set_child(Some(&raiz));
        (ventana, pila)
    }

    fn cara_hola(&self, pila: &gtk::Stack) -> gtk::Widget {
        let caja = cara("Estás probando Kaze OS", "Kaze OS funciona ahora desde el USB: puedes probarlo todo con calma. Nada se guarda en este equipo hasta que lo instales.");
        let probar = gtk::Button::with_label("Probar Kaze OS");
        probar.add_css_class("boton-secundario");
        probar.add_css_class("bienvenida-empezar");
        let instalar = gtk::Button::with_label("Instalar Kaze OS");
        instalar.add_css_class("boton-principal");
        instalar.add_css_class("bienvenida-empezar");
        let yo = self.clone();
        probar.connect_clicked(move |_| yo.cerrar());
        let pila = pila.clone();
        instalar.connect_clicked(move |_| pila.set_visible_child_name("instalar"));
        let botones = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        botones.set_halign(gtk::Align::Center);
        botones.append(&probar);
        botones.append(&instalar);
        caja.append(&botones);
        let nota = gtk::Label::new(Some("Luego puedes instalarlo desde el menú inicio: «Instalar Kaze OS»."));
        nota.add_css_class("ajustes-nota");
        nota.set_margin_top(18);
        caja.append(&nota);
        caja.upcast()
    }

    /// El instalador de Kaze. De momento avisa de que está en camino: el de verdad
    /// (elegir disco, progreso y reiniciar a la Bienvenida) va aquí.
    fn cara_instalar(&self, pila: &gtk::Stack) -> gtk::Widget {
        let caja = cara(
            "El instalador de Kaze está en camino",
            "Muy pronto podrás instalar Kaze OS en tu disco desde aquí, en un par de clics. Mientras tanto, sigue probándolo: todo lo que ves funciona desde el USB.",
        );
        let atras = gtk::Button::with_label("Atrás");
        atras.add_css_class("boton-secundario");
        atras.add_css_class("bienvenida-empezar");
        let seguir = gtk::Button::with_label("Seguir probando");
        seguir.add_css_class("boton-principal");
        seguir.add_css_class("bienvenida-empezar");
        let pila = pila.clone();
        atras.connect_clicked(move |_| pila.set_visible_child_name("hola"));
        let yo = self.clone();
        seguir.connect_clicked(move |_| yo.cerrar());
        let botones = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        botones.set_halign(gtk::Align::Center);
        botones.append(&atras);
        botones.append(&seguir);
        caja.append(&botones);
        caja.upcast()
    }
}

/// El logo, un título y un texto, centrados (los botones se añaden debajo).
fn cara(titulo: &str, texto: &str) -> gtk::Box {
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
    let titulo = gtk::Label::new(Some(titulo));
    titulo.add_css_class("bienvenida-titulo");
    titulo.set_wrap(true);
    titulo.set_justify(gtk::Justification::Center);
    caja.append(&titulo);
    let texto = gtk::Label::new(Some(texto));
    texto.add_css_class("bienvenida-texto");
    texto.set_wrap(true);
    texto.set_justify(gtk::Justification::Center);
    texto.set_max_width_chars(52);
    caja.append(&texto);
    caja
}
