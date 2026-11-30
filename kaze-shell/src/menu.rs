//! El menú inicio: buscador arriba, cuadrícula de apps y, abajo, tu usuario y apagar.
//!
//! Se abre con la tecla Windows (el compositor nos avisa), con Ctrl+Alt+Espacio en
//! modo desarrollo, o pulsando la K de la barra. Escribe y filtra al momento;
//! Intro abre la primera app; Esc o un clic fuera lo cierran.

use std::{cell::RefCell, rc::Rc, time::Duration};

use gtk::{gdk, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kaze_ipc::Orden;

use crate::{
    apps,
    ipc::Canal,
    personalizar::{Pagina, Personalizar},
};

/// Icono de apagar (dibujado por nosotros, en recursos/apagar.svg).
const ICONO_APAGAR: &[u8] = include_bytes!("../recursos/apagar.png");
/// Columnas de la cuadrícula de apps.
const COLUMNAS: u32 = 6;
/// Lo que tarda en esconderse (debe coincidir con la transición del CSS).
const TIEMPO_CIERRE: Duration = Duration::from_millis(180);

#[derive(Clone)]
pub struct Menu {
    ventana: gtk::ApplicationWindow,
    panel: gtk::Box,
    buscador: gtk::SearchEntry,
    cuadricula: gtk::FlowBox,
    apps: Rc<RefCell<Vec<apps::App>>>,
    personalizar: Personalizar,
    /// Ha llegado a tener el teclado (para cerrar al perderlo, no antes)
    activo_alguna_vez: Rc<RefCell<bool>>,
}

impl Menu {
    pub fn nuevo(app: &gtk::Application, canal: Canal, personalizar: Personalizar) -> Self {
        let ventana = gtk::ApplicationWindow::new(app);
        ventana.add_css_class("menu-ventana");
        ventana.init_layer_shell();
        ventana.set_layer(Layer::Overlay);
        ventana.set_namespace(Some("kaze-menu"));
        // Pegado abajo y centrado, justo encima de la barra
        ventana.set_anchor(Edge::Bottom, true);
        ventana.set_margin(Edge::Bottom, 4);
        // Mientras está abierto, todo lo que escribes va al buscador
        ventana.set_keyboard_mode(KeyboardMode::Exclusive);

        let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
        panel.add_css_class("menu-panel");

        let buscador = gtk::SearchEntry::builder()
            .placeholder_text("Escribe para buscar apps")
            .hexpand(true)
            .build();
        buscador.add_css_class("menu-buscador");
        panel.append(&buscador);

        let titulo = gtk::Label::new(Some("Aplicaciones"));
        titulo.add_css_class("menu-titulo");
        titulo.set_halign(gtk::Align::Start);
        panel.append(&titulo);

        let cuadricula = gtk::FlowBox::builder()
            .max_children_per_line(COLUMNAS)
            .min_children_per_line(COLUMNAS)
            .homogeneous(true)
            .selection_mode(gtk::SelectionMode::Single)
            .activate_on_single_click(true)
            .valign(gtk::Align::Start)
            .build();
        cuadricula.add_css_class("menu-apps");
        let desplazable = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .min_content_height(360)
            .max_content_height(360)
            .child(&cuadricula)
            .build();
        panel.append(&desplazable);

        panel.append(&pie(&canal));
        ventana.set_child(Some(&panel));

        let menu = Menu {
            ventana,
            panel,
            buscador,
            cuadricula,
            apps: Rc::new(RefCell::new(Vec::new())),
            personalizar,
            activo_alguna_vez: Rc::new(RefCell::new(false)),
        };
        menu.conectar();
        menu
    }

    fn conectar(&self) {
        // Al escribir: filtrar
        let menu = self.clone();
        self.buscador.connect_search_changed(move |buscador| menu.pintar(&buscador.text()));

        // Intro en el buscador: abrir la primera
        let menu = self.clone();
        self.buscador.connect_activate(move |_| {
            if let Some(primera) = menu.cuadricula.child_at_index(0) {
                primera.activate();
            }
        });

        // Flecha abajo en el buscador: pasar a la cuadrícula
        let menu = self.clone();
        let teclas = gtk::EventControllerKey::new();
        teclas.connect_key_pressed(move |_, tecla, _, _| {
            if tecla == gdk::Key::Down {
                if let Some(primera) = menu.cuadricula.child_at_index(0) {
                    primera.grab_focus();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.buscador.add_controller(teclas);

        // Esc en cualquier sitio del menú: cerrar
        let menu = self.clone();
        let escape = gtk::EventControllerKey::new();
        escape.set_propagation_phase(gtk::PropagationPhase::Capture);
        escape.connect_key_pressed(move |_, tecla, _, _| {
            if tecla == gdk::Key::Escape {
                menu.cerrar();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.ventana.add_controller(escape);

        // Clic en una app: abrirla y cerrar el menú
        let menu = self.clone();
        self.cuadricula.connect_child_activated(move |_, hijo| {
            let indice = hijo.widget_name().parse::<usize>().ok();
            if let Some(app) = indice.and_then(|i| menu.apps.borrow().get(i).cloned()) {
                match app.interna() {
                    Some("configuracion") => menu.personalizar.mostrar(Pagina::Colores),
                    _ => app.abrir(),
                }
            }
            menu.cerrar();
        });

        // Si pierde el teclado (clic fuera, por ejemplo): cerrar
        let menu = self.clone();
        self.ventana.connect_is_active_notify(move |ventana| {
            if ventana.is_active() {
                *menu.activo_alguna_vez.borrow_mut() = true;
            } else if *menu.activo_alguna_vez.borrow() && ventana.is_visible() {
                menu.cerrar();
            }
        });
    }

    /// Rellena la cuadrícula con las apps que encajan con la búsqueda.
    fn pintar(&self, busqueda: &str) {
        while let Some(hijo) = self.cuadricula.first_child() {
            self.cuadricula.remove(&hijo);
        }
        let todas = self.apps.borrow();
        let encontradas = apps::buscar(&todas, busqueda);
        for app in encontradas {
            let indice = todas.iter().position(|a| std::ptr::eq(a, app)).unwrap_or(0);
            let ficha = gtk::Box::new(gtk::Orientation::Vertical, 6);
            ficha.add_css_class("menu-app");
            ficha.append(&icono(&app.icono, 40));
            let nombre = gtk::Label::builder()
                .label(app.nombre.as_str())
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .max_width_chars(11)
                .justify(gtk::Justification::Center)
                .build();
            ficha.append(&nombre);
            if !app.descripcion.is_empty() {
                ficha.set_tooltip_text(Some(&app.descripcion));
            }
            let hijo = gtk::FlowBoxChild::new();
            // Guardamos qué app es en el nombre del widget
            hijo.set_widget_name(&indice.to_string());
            hijo.set_child(Some(&ficha));
            self.cuadricula.append(&hijo);
        }
        // La primera queda marcada: es la que abre Intro
        if let Some(primera) = self.cuadricula.child_at_index(0) {
            self.cuadricula.select_child(&primera);
        }
    }

    pub fn alternar(&self) {
        if self.ventana.is_visible() && self.panel.has_css_class("abierto") {
            self.cerrar();
        } else {
            self.abrir();
        }
    }

    fn abrir(&self) {
        // Releemos las apps cada vez: así salen las recién instaladas
        *self.apps.borrow_mut() = apps::todas();
        *self.activo_alguna_vez.borrow_mut() = false;
        self.buscador.set_text("");
        self.pintar("");
        self.ventana.present();
        self.buscador.grab_focus();
        // La animación de entrada: en el siguiente fotograma pasa a "abierto"
        let panel = self.panel.clone();
        glib::timeout_add_local_once(Duration::from_millis(16), move || panel.add_css_class("abierto"));
    }

    pub fn cerrar(&self) {
        if !self.panel.has_css_class("abierto") {
            return;
        }
        self.panel.remove_css_class("abierto");
        let ventana = self.ventana.clone();
        let panel = self.panel.clone();
        glib::timeout_add_local_once(TIEMPO_CIERRE, move || {
            // Si mientras tanto se ha vuelto a abrir, no lo escondemos
            if !panel.has_css_class("abierto") {
                ventana.set_visible(false);
            }
        });
    }
}

/// Un icono por nombre (del tema) o por ruta a una imagen.
pub fn icono(nombre: &str, tamano: i32) -> gtk::Image {
    if let Some(propia) = nombre.strip_prefix("kaze:") {
        return kaze_ui::iconos::imagen_app(propia, tamano);
    }
    let imagen = if nombre.starts_with('/') {
        gtk::Image::from_file(nombre)
    } else {
        let tema = gdk::Display::default().map(|d| gtk::IconTheme::for_display(&d));
        let existe = tema.map(|t| !nombre.is_empty() && t.has_icon(nombre)).unwrap_or(false);
        gtk::Image::from_icon_name(if existe { nombre } else { "application-x-executable" })
    };
    imagen.set_pixel_size(tamano);
    imagen
}

/// Abajo del menú: tu usuario a la izquierda y apagar a la derecha.
fn pie(canal: &Canal) -> gtk::Box {
    let pie = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    pie.add_css_class("menu-pie");

    // Tu nombre (el que pusiste en la Bienvenida); si no hay, el de usuario
    let completo = glib::real_name().to_string_lossy().trim().trim_end_matches(',').to_string();
    let usuario = if completo.is_empty() || completo == "Unknown" {
        std::env::var("USER").unwrap_or_else(|_| "usuario".into())
    } else {
        completo
    };
    let inicial = usuario.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    let avatar = gtk::Label::new(Some(&inicial));
    avatar.add_css_class("menu-avatar");
    let nombre = gtk::Label::new(Some(&usuario));
    nombre.add_css_class("menu-usuario");
    pie.append(&avatar);
    pie.append(&nombre);

    let espacio = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    espacio.set_hexpand(true);
    pie.append(&espacio);

    let simbolo = gtk::Image::builder().pixel_size(18).build();
    simbolo.add_css_class("icono-kaze");
    if let Ok(textura) = gdk::Texture::from_bytes(&glib::Bytes::from_static(ICONO_APAGAR)) {
        simbolo.set_paintable(Some(&textura));
    }
    // Bloquear (como Windows+L)
    let bloquear = gtk::Button::builder()
        .child(&kaze_ui::iconos::imagen("candado", 18))
        .tooltip_text("Bloquear (Windows+L)")
        .build();
    bloquear.add_css_class("menu-apagar");
    let canal_bloquear = canal.clone();
    bloquear.connect_clicked(move |_| canal_bloquear.enviar(&Orden::Bloquear));
    pie.append(&bloquear);

    let apagar = gtk::Button::builder().child(&simbolo).tooltip_text("Cerrar sesión de Kaze").build();
    apagar.add_css_class("menu-apagar");
    let canal = canal.clone();
    apagar.connect_clicked(move |_| canal.enviar(&Orden::CerrarSesion));
    pie.append(&apagar);
    pie
}
