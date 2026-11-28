//! Kaze Shell: la barra de tareas, el menú inicio y todo lo que rodea a las ventanas.
//!
//! Es un programa aparte del compositor (como explorer.exe en Windows): si falla,
//! se reinicia y tus ventanas siguen ahí. Se pega abajo de la pantalla gracias al
//! protocolo "layer-shell", que Kaze Compositor entiende.

mod apps;
mod centro;
mod escritorio;
mod ipc;
mod menu;
mod personalizar;

use gtk::{gdk, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kaze_ipc::{Evento, InfoVentana, Orden};

/// Logo de Kaze para el botón de inicio.
const LOGO: &[u8] = include_bytes!("../recursos/logo.png");
/// El aspecto de la barra (CSS, como en una web).
const ESTILO: &str = include_str!("estilo.css");
/// Alto de la barra de tareas, en píxeles.
const ALTO_BARRA: i32 = 48;

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder().application_id("os.kaze.Shell").build();
    // Estilos comunes de Kaze + los de la shell, siguiendo el modo claro u oscuro
    app.connect_startup(|_| kaze_ui::tema::iniciar(ESTILO));
    app.connect_activate(construir_barra);
    app.run()
}

fn construir_barra(app: &gtk::Application) {
    // Para ver también los iconos de las apps del sistema (fuera de la caja de desarrollo)
    if let Some(pantalla) = gdk::Display::default() {
        let tema = gtk::IconTheme::for_display(&pantalla);
        for carpeta in apps::carpetas_de_iconos() {
            tema.add_search_path(carpeta);
        }
    }

    let (canal, eventos) = ipc::conectar();
    let personalizar = personalizar::Personalizar::nuevo(app, canal.clone());
    let menu = menu::Menu::nuevo(app, canal.clone(), personalizar.clone());
    let centro = centro::Centro::nuevo(app, canal.clone(), personalizar.clone());
    // El escritorio (iconos y click derecho), debajo de las ventanas
    let _escritorio = escritorio::Escritorio::nuevo(app, menu_contextual(app), personalizar.clone());

    // Al cambiar entre claro y oscuro, el compositor también (fondo de Kaze, Alt+Tab)
    let canal_tema = canal.clone();
    kaze_ui::tema::al_cambiar(move |tema| canal_tema.enviar(&Orden::CambiarTema { tema }));

    let ventana = gtk::ApplicationWindow::new(app);
    ventana.add_css_class("barra");

    // Le pedimos al compositor: "ponme abajo, de lado a lado, y resérvame mi sitio"
    ventana.init_layer_shell();
    ventana.set_layer(Layer::Top);
    ventana.set_namespace(Some("kaze-barra"));
    ventana.set_anchor(Edge::Left, true);
    ventana.set_anchor(Edge::Right, true);
    ventana.set_anchor(Edge::Bottom, true);
    ventana.auto_exclusive_zone_enable();
    ventana.set_default_size(-1, ALTO_BARRA);

    // Tres zonas: izquierda (libre de momento), centro (inicio y apps),
    // derecha (red, sonido y batería, que abren el centro de control; y el reloj)
    let barra = gtk::CenterBox::new();
    barra.add_css_class("barra-fondo");
    let (zona, apps) = zona_central(&menu);
    barra.set_center_widget(Some(&zona));
    let derecha = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    derecha.set_valign(gtk::Align::Center);
    derecha.append(&centro.bandeja());
    derecha.append(&reloj());
    barra.set_end_widget(Some(&derecha));

    ventana.set_child(Some(&barra));
    ventana.present();

    // Lo que nos cuenta el compositor
    glib::spawn_future_local(async move {
        while let Ok(evento) = eventos.recv().await {
            match evento {
                Evento::Ventanas { lista } => pintar_apps(&apps, &lista, &canal),
                Evento::AlternarMenu => menu.alternar(),
                Evento::CerrarMenu => {
                    menu.cerrar();
                    centro.cerrar();
                }
                Evento::AlternarCentro => centro.alternar(),
                Evento::Pantalla { info } => personalizar.actualizar(info),
            }
        }
    });
}

/// La capa del menú de click derecho: cubre toda la pantalla (también la barra)
/// para que un clic fuera lo cierre.
fn menu_contextual(app: &gtk::Application) -> kaze_ui::menu_contextual::MenuContextual {
    let ventana = gtk::ApplicationWindow::new(app);
    ventana.init_layer_shell();
    ventana.set_layer(Layer::Overlay);
    ventana.set_namespace(Some("kaze-contextual"));
    for borde in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        ventana.set_anchor(borde, true);
    }
    ventana.set_exclusive_zone(-1);
    ventana.set_keyboard_mode(KeyboardMode::Exclusive);
    kaze_ui::menu_contextual::MenuContextual::en_ventana(&ventana)
}

/// El centro de la barra: botón de inicio y las apps abiertas.
fn zona_central(menu: &menu::Menu) -> (gtk::Box, gtk::Box) {
    let zona = gtk::Box::new(gtk::Orientation::Horizontal, 4);

    let logo = gdk::Texture::from_bytes(&glib::Bytes::from_static(LOGO)).ok();
    let imagen = gtk::Image::builder().pixel_size(24).build();
    imagen.add_css_class("logo-kaze");
    if let Some(logo) = &logo {
        imagen.set_paintable(Some(logo));
    }
    let inicio = gtk::Button::builder().child(&imagen).tooltip_text("Inicio").build();
    inicio.add_css_class("boton-inicio");
    let menu = menu.clone();
    inicio.connect_clicked(move |_| menu.alternar());
    zona.append(&inicio);

    // Las apps abiertas: se rehacen cada vez que el compositor nos cuenta algo nuevo
    let apps = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    zona.append(&apps);
    (zona, apps)
}

/// Un botón por ventana abierta, con su icono y la rayita de debajo.
fn pintar_apps(apps: &gtk::Box, lista: &[InfoVentana], canal: &ipc::Canal) {
    while let Some(hijo) = apps.first_child() {
        apps.remove(&hijo);
    }
    for ventana in lista {
        let contenido = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let icono = match ventana.app_id.as_str() {
            // Nuestras propias ventanas llevan nuestros iconos
            "os.kaze.Archivos" | "kaze-archivos" => kaze_ui::iconos::imagen_app("archivos", 24),
            "os.kaze.Shell" | "kaze-shell" => kaze_ui::iconos::imagen_app("configuracion", 24),
            _ => menu::icono(&nombre_icono(&ventana.app_id), 24),
        };
        let indicador = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        indicador.add_css_class("indicador");
        indicador.set_halign(gtk::Align::Center);
        contenido.append(&icono);
        contenido.append(&indicador);

        let titulo = if ventana.titulo.is_empty() { &ventana.app_id } else { &ventana.titulo };
        let boton = gtk::Button::builder().child(&contenido).tooltip_text(titulo.as_str()).build();
        boton.add_css_class("app");
        if ventana.activa {
            boton.add_css_class("activa");
        }
        if ventana.minimizada {
            boton.add_css_class("minimizada");
        }

        // Clic: traer al frente / minimizar (lo decide el compositor, como en Windows)
        let id = ventana.id;
        let canal_clic = canal.clone();
        boton.connect_clicked(move |_| canal_clic.enviar(&Orden::PulsarVentana { id }));

        // Clic con la rueda del ratón: cerrar la ventana (como en Windows)
        let rueda = gtk::GestureClick::builder().button(2).build();
        let canal_rueda = canal.clone();
        rueda.connect_released(move |_, _, _, _| canal_rueda.enviar(&Orden::CerrarVentana { id }));
        boton.add_controller(rueda);

        apps.append(&boton);
    }
}

/// Busca el icono de una app por su identificador; si no hay, uno genérico.
fn nombre_icono(app_id: &str) -> String {
    let Some(pantalla) = gdk::Display::default() else {
        return "application-x-executable".into();
    };
    let tema = gtk::IconTheme::for_display(&pantalla);
    let ultimo_trozo = app_id.rsplit('.').next().unwrap_or(app_id).to_lowercase();
    [app_id.to_string(), app_id.to_lowercase(), ultimo_trozo]
        .into_iter()
        .find(|nombre| !nombre.is_empty() && tema.has_icon(nombre))
        .unwrap_or_else(|| "application-x-executable".into())
}

/// El reloj de la derecha: hora arriba y fecha abajo, como en Windows 11.
fn reloj() -> gtk::Box {
    let caja = gtk::Box::new(gtk::Orientation::Vertical, 0);
    caja.add_css_class("reloj");
    caja.set_valign(gtk::Align::Center);

    let hora = gtk::Label::new(None);
    hora.add_css_class("hora");
    hora.set_halign(gtk::Align::End);
    let fecha = gtk::Label::new(None);
    fecha.add_css_class("fecha");
    fecha.set_halign(gtk::Align::End);
    caja.append(&hora);
    caja.append(&fecha);

    let actualizar = move || {
        if let Ok(ahora) = glib::DateTime::now_local() {
            hora.set_text(&ahora.format("%H:%M").map(|t| t.to_string()).unwrap_or_default());
            fecha.set_text(&ahora.format("%d/%m/%Y").map(|t| t.to_string()).unwrap_or_default());
        }
    };
    actualizar();
    glib::timeout_add_seconds_local(1, move || {
        actualizar();
        glib::ControlFlow::Continue
    });
    caja
}
