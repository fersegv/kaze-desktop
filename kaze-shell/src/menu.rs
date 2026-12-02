//! El menú inicio: buscador arriba, cuadrícula de apps y, abajo, tu usuario y apagar.
//!
//! Se abre con la tecla Windows (el compositor nos avisa), con Ctrl+Alt+Espacio en
//! modo desarrollo, o pulsando la K de la barra. Escribe y filtra al momento;
//! Intro abre la primera app; Esc o un clic fuera lo cierran.

use std::{cell::RefCell, rc::Rc, time::Duration};

use gtk::{gdk, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kaze_ipc::{AlineacionBarra, Orden};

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
    titulo: gtk::Label,
    apps: Rc<RefCell<Vec<apps::App>>>,
    canal: Canal,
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
        // Pegado abajo, justo encima de la barra (centrado o a la izquierda, según
        // dónde esté el botón de inicio: ver `colocar`)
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

        ventana.set_child(Some(&panel));

        let menu = Menu {
            ventana,
            panel,
            buscador,
            cuadricula,
            titulo,
            apps: Rc::new(RefCell::new(Vec::new())),
            canal,
            personalizar,
            activo_alguna_vez: Rc::new(RefCell::new(false)),
        };
        menu.panel.append(&menu.pie());
        menu.conectar();
        menu.colocar(kaze_ui::tema::apariencia_actual().barra.alineacion);
        menu
    }

    /// El menú sale encima del botón de inicio: en el centro si la barra va
    /// centrada, pegado a la izquierda si va a la izquierda.
    pub fn colocar(&self, alineacion: AlineacionBarra) {
        self.ventana.set_anchor(Edge::Left, alineacion == AlineacionBarra::Izquierda);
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
                // Si ya está abierta, su ventana pasa al frente; con Mayús, otra nueva
                let mayus = WidgetExt::display(&menu.ventana)
                    .default_seat()
                    .and_then(|asiento| asiento.keyboard())
                    .is_some_and(|teclado| teclado.modifier_state().contains(gdk::ModifierType::SHIFT_MASK));
                if !crate::ventanas::abrir(&app, &menu.canal, mayus) && app.interna() == Some("configuracion") {
                    menu.personalizar.mostrar(Pagina::Colores);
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
        // De entrada, solo las apps; las herramientas del sistema salen al buscarlas
        let buscando = !busqueda.trim().is_empty();
        self.titulo.set_text(if buscando { "Resultados" } else { "Aplicaciones" });
        let encontradas: Vec<&apps::App> = apps::buscar(&todas, busqueda)
            .into_iter()
            .filter(|app| buscando || !app.secundaria)
            .collect();
        for app in encontradas {
            let indice = todas.iter().position(|a| std::ptr::eq(a, app)).unwrap_or(0);
            let ficha = gtk::Box::new(gtk::Orientation::Vertical, 6);
            ficha.add_css_class("menu-app");
            let icono = crate::iconos_apps::imagen(&app.icono, 40);
            icono.set_halign(gtk::Align::Center);
            ficha.append(&icono);
            // Hasta dos líneas (los nombres largos no se cortan a la primera); todas
            // las fichas reservan sitio para dos, así la cuadrícula queda alineada
            let nombre = gtk::Label::builder()
                .label(app.nombre.as_str())
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .lines(2)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .max_width_chars(12)
                .width_chars(12)
                .justify(gtk::Justification::Center)
                .valign(gtk::Align::Start)
                .build();
            nombre.set_size_request(-1, 32);
            ficha.append(&nombre);
            let ayuda = if app.descripcion.is_empty() || app.descripcion == app.nombre {
                app.nombre.clone()
            } else {
                format!("{}\n{}", app.nombre, app.descripcion)
            };
            ficha.set_tooltip_text(Some(&ayuda));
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

    /// En cuanto se sabe qué apps hay, deja cargados sus iconos (uno a uno, en
    /// los ratos libres) y la cuadrícula montada: así el menú se abre al
    /// instante desde la primera vez.
    pub fn precargar(&self) {
        let yo = self.clone();
        crate::ventanas::al_leer(move || {
            let instaladas = crate::ventanas::instaladas();
            let mut iconos: Vec<String> =
                instaladas.iter().filter(|app| !app.secundaria).map(|app| app.icono.clone()).collect();
            *yo.apps.borrow_mut() = instaladas;
            // Abierto: lo que se ve se pone al día ya
            if yo.ventana.is_visible() {
                yo.pintar(&yo.buscador.text());
                return;
            }
            let yo = yo.clone();
            glib::idle_add_local(move || match iconos.pop() {
                Some(icono) => {
                    let _ = crate::iconos_apps::textura(&icono, 40);
                    glib::ControlFlow::Continue
                }
                None => {
                    if !yo.ventana.is_visible() {
                        yo.pintar("");
                    }
                    glib::ControlFlow::Break
                }
            });
        });
        crate::ventanas::releer_apps();
    }

    pub fn alternar(&self) {
        if self.ventana.is_visible() && self.panel.has_css_class("abierto") {
            self.cerrar();
        } else {
            self.abrir();
        }
    }

    fn abrir(&self) {
        // Se vuelven a leer las apps por si hay alguna recién instalada: si la
        // lista cambia, el menú se pone al día solo (ver `precargar`)
        crate::ventanas::releer_apps();
        let apps = crate::ventanas::instaladas();
        if apps.len() != self.apps.borrow().len() {
            crate::iconos_apps::olvidar();
        }
        *self.apps.borrow_mut() = apps;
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

impl Menu {
    /// Abajo del menú: tu usuario a la izquierda (abre los ajustes de tu cuenta) y
    /// bloquear y apagar a la derecha.
    fn pie(&self) -> gtk::Box {
        let canal = &self.canal;
        let pie = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        pie.add_css_class("menu-pie");

        let avatar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let nombre = gtk::Label::new(None);
        nombre.add_css_class("menu-usuario");
        let fila = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        fila.append(&avatar);
        fila.append(&nombre);
        let usuario = gtk::Button::builder().child(&fila).tooltip_text("Tu cuenta: nombre, foto y contraseña").build();
        usuario.add_css_class("menu-cuenta");
        let menu = self.clone();
        usuario.connect_clicked(move |_| {
            menu.personalizar.mostrar(Pagina::Cuenta);
            menu.cerrar();
        });
        pie.append(&usuario);
        // Tu nombre y tu foto, al día cada vez que se abre el menú
        let pintar = move || {
            let cuenta = crate::cuenta::actual();
            nombre.set_text(&cuenta.nombre_visible());
            while let Some(hijo) = avatar.first_child() {
                avatar.remove(&hijo);
            }
            avatar.append(&crate::cuenta::avatar(&cuenta, 30));
        };
        pintar();
        self.ventana.connect_show(move |_| pintar());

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
}
