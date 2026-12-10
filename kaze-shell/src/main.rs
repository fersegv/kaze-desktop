//! Kaze Shell: la barra de tareas, el menú inicio y todo lo que rodea a las ventanas.
//!
//! Es un programa aparte del compositor (como explorer.exe en Windows): si falla,
//! se reinicia y tus ventanas siguen ahí. Se pega abajo de la pantalla gracias al
//! protocolo "layer-shell", que Kaze Compositor entiende.

mod actualizaciones;
mod administrador;
mod apps;
mod apps_pendientes;
mod apps_qt;
mod autoarranque;
mod avisos;
mod bandeja;
mod bienvenida;
mod bloqueo;
mod captura;
mod centro;
mod energia;
mod equipo;
mod cuenta;
mod disco;
mod escritorio;
mod grafica;
mod grabacion;
mod iconos_apps;
mod informe;
mod ipc;
mod juegos;
mod menu;
mod monitores;
mod permisos;
mod personalizar;
mod procesos;
mod precalentar;
mod sonido;
mod tareas;
mod unidades;
mod ventanas;
mod vigia;
mod instalador;
mod vivo;
mod widgets;

use std::{cell::RefCell, rc::Rc};

use gtk::{gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kaze_ipc::{AlineacionBarra, Barra, Evento, Orden, TamanoBarra};
use tareas::Tareas;

/// El aspecto de la barra (CSS, como en una web).
const ESTILO: &str = include_str!("estilo.css");

thread_local! {
    /// `kaze-shell --bienvenida` sin otra shell abierta: abrirla en cuanto arranque
    static BIENVENIDA_AL_ARRANCAR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Lo mismo con `kaze-shell --instalar`
    static INSTALAR_AL_ARRANCAR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder().application_id("os.kaze.Shell").build();
    app.add_main_option(
        "bienvenida",
        glib::Char::from(b'b'),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        "Abrir la Bienvenida de Kaze en modo prueba (no toca tu cuenta ni el sistema)",
        None,
    );
    app.add_main_option(
        "instalar",
        glib::Char::from(b'i'),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        "Abrir el instalador de Kaze OS",
        None,
    );
    app.connect_handle_local_options(|app, opciones| {
        if opciones.contains("instalar") {
            if app.register(gio::Cancellable::NONE).is_ok() && app.is_remote() {
                app.activate_action("instalar", None);
                return std::ops::ControlFlow::Break(glib::ExitCode::SUCCESS);
            }
            INSTALAR_AL_ARRANCAR.with(|i| i.set(true));
        }
        if opciones.contains("bienvenida") {
            // Si ya hay una shell, se lo pedimos a ella
            if app.register(gio::Cancellable::NONE).is_ok() && app.is_remote() {
                app.activate_action("bienvenida", None);
                return std::ops::ControlFlow::Break(glib::ExitCode::SUCCESS);
            }
            BIENVENIDA_AL_ARRANCAR.with(|b| b.set(true));
        }
        std::ops::ControlFlow::Continue(())
    });
    // Estilos comunes de Kaze + los de la shell, siguiendo el modo claro u oscuro
    app.connect_startup(|_| kaze_ui::tema::iniciar(ESTILO));
    app.connect_activate(|app| {
        if vivo::en_vivo() {
            solo_instalador(app);
        } else if bienvenida::en_configuracion() {
            solo_bienvenida(app);
        } else {
            construir_barra(app);
        }
    });
    app.run()
}

/// El primer arranque: solo la Bienvenida (sin barra, sin menú, sin bloqueo).
fn solo_bienvenida(app: &gtk::Application) {
    let (canal, eventos) = ipc::conectar();
    // Lo que se elija de apariencia (tema, fondo de Kaze claro u oscuro) también en el compositor
    let canal_apariencia = canal.clone();
    kaze_ui::tema::al_cambiar_apariencia(move |apariencia| {
        canal_apariencia.enviar(&Orden::CambiarApariencia { apariencia: apariencia.clone() })
    });
    canal.enviar(&Orden::CambiarApariencia { apariencia: kaze_ui::tema::apariencia_actual() });
    // Aquí no hay contraseña con la que desbloquear
    canal.enviar(&Orden::AjustesBloqueo { minutos: None });
    let bienvenida = bienvenida::Bienvenida::nueva(app, canal, bienvenida::Modo::Configuracion, None);
    bienvenida.abrir();
    // Lo que cuente el compositor no nos hace falta (pero hay que leerlo)
    glib::spawn_future_local(async move {
        let _bienvenida = bienvenida;
        while eventos.recv().await.is_ok() {}
    });
}

/// Kaze OS en vivo (desde el USB): solo el instalador (sin barra, sin menú, sin escritorio).
fn solo_instalador(app: &gtk::Application) {
    let (canal, eventos) = ipc::conectar();
    canal.enviar(&Orden::CambiarApariencia { apariencia: kaze_ui::tema::apariencia_actual() });
    // Aquí no hay contraseña con la que desbloquear
    canal.enviar(&Orden::AjustesBloqueo { minutos: None });
    let instalador = instalador::Instalador::nuevo(app, canal, true);
    instalador.abrir();
    glib::spawn_future_local(async move {
        let _instalador = instalador;
        while eventos.recv().await.is_ok() {}
    });
}

fn construir_barra(app: &gtk::Application) {
    vigia::vigilar();
    // Para ver también los iconos de las apps del sistema (fuera de la caja de desarrollo)
    if let Some(pantalla) = gdk::Display::default() {
        let tema = gtk::IconTheme::for_display(&pantalla);
        for carpeta in apps::carpetas_de_iconos() {
            tema.add_search_path(carpeta);
        }
    }

    vigia::paso("notificaciones y bloqueo");
    let (canal, eventos) = ipc::conectar();
    // Notificaciones, pantalla de bloqueo y capturas
    let avisos = avisos::Avisos::nuevos(app);
    let bloqueo = bloqueo::Bloqueo::nuevo(app, canal.clone());
    let capturas = captura::Capturas::nuevas(app, canal.clone(), avisos.clone());
    // La ventana de "se necesita permiso" (polkit)
    let _permisos = permisos::Permisos::iniciar(app);
    {
        let avisos = avisos.clone();
        bloqueo.contar_avisos_con(move || if avisos::ajustes::actuales().en_bloqueo { avisos.cuantas() } else { 0 });
    }
    vigia::paso("configuración y menú");
    let personalizar = personalizar::Personalizar::nuevo(app, canal.clone());
    let menu = menu::Menu::nuevo(app, canal.clone(), personalizar.clone());
    menu.precargar();
    // Y las apps que más usas, leídas del disco para que abran rápido a la primera
    precalentar::arrancar(tareas::leer_fijadas());
    vigia::paso("centro de control");
    let centro = centro::Centro::nuevo(app, canal.clone(), personalizar.clone());
    // USB y discos externos (en el centro de control y en la bandeja)
    let unidades = unidades::Unidades::nuevas(avisos.clone());
    centro.anadir_unidades(&unidades);
    // Apagar la pantalla, suspender y la batería
    {
        let (para_saber, canal_bloquear) = (bloqueo.clone(), canal.clone());
        let _energia = energia::Energia::nueva(
            canal.clone(),
            avisos.clone(),
            move || para_saber.bloqueada(),
            move || canal_bloquear.enviar(&Orden::Bloquear),
        );
    }
    vigia::paso("energía y apps de inicio");
    // Las apps que se abren solas al entrar (una vez por sesión)
    autoarranque::arrancar_si_toca();
    // Las apps elegidas en la Bienvenida se instalan en segundo plano: avisar
    apps_pendientes::vigilar(avisos.clone());
    // Los drivers de la gráfica NVIDIA: avisar de cómo va (y enseñar Configuración → Gráfica)
    let para_grafica = personalizar.clone();
    grafica::vigilar(avisos.clone(), move || para_grafica.mostrar(personalizar::Pagina::Grafica));
    disco::vigilar(avisos.clone());
    // El contador de FPS y el límite, por si el lanzador de juegos ha cambiado
    juegos::al_arrancar();
    // Lo que Kaze ha ajustado en este equipo (la suspensión)
    let para_equipo = personalizar.clone();
    equipo::vigilar(avisos.clone(), move || para_equipo.mostrar(personalizar::Pagina::Energia));
    vigia::paso("instalador y bienvenida");
    // El instalador en modo demostración (`kaze-shell --instalar`): no toca ningún disco
    {
        let instalador = instalador::Instalador::nuevo(app, canal.clone(), false);
        let accion = gio::SimpleAction::new("instalar", None);
        let para_abrir = instalador.clone();
        accion.connect_activate(move |_, _| para_abrir.abrir());
        app.add_action(&accion);
        if INSTALAR_AL_ARRANCAR.with(|i| i.replace(false)) {
            instalador.abrir();
        }
    }
    bienvenida::sistema::aplicar_privacidad();
    // La Bienvenida en modo prueba: desde Configuración o con `kaze-shell --bienvenida`
    {
        let (app_accion, canal, avisos) = (app.clone(), canal.clone(), avisos.clone());
        let abierta: Rc<RefCell<Option<bienvenida::Bienvenida>>> = Rc::default();
        let accion = gio::SimpleAction::new("bienvenida", None);
        accion.connect_activate(move |_, _| {
            let mut abierta = abierta.borrow_mut();
            if !abierta.as_ref().is_some_and(|b| b.abierta()) {
                *abierta = Some(bienvenida::Bienvenida::nueva(
                    &app_accion,
                    canal.clone(),
                    bienvenida::Modo::Prueba,
                    Some(avisos.clone()),
                ));
            }
            if let Some(bienvenida) = abierta.as_ref() {
                bienvenida.abrir();
            }
        });
        app.add_action(&accion);
        if BIENVENIDA_AL_ARRANCAR.with(|b| b.replace(false)) {
            app.activate_action("bienvenida", None);
        }
    }
    let contextual = menu_contextual(app);

    vigia::paso("apariencia de las apps");
    // Al cambiar la apariencia (aquí o desde Configuración), el compositor también:
    // fondo de Kaze, Alt+Tab, barras de título, sombras…
    let canal_apariencia = canal.clone();
    kaze_ui::tema::al_cambiar_apariencia(move |apariencia| {
        canal_apariencia.enviar(&Orden::CambiarApariencia { apariencia: apariencia.clone() })
    });
    // Y al arrancar, por si el compositor no la tiene al día
    canal.enviar(&Orden::CambiarApariencia { apariencia: kaze_ui::tema::apariencia_actual() });
    // Las apps de GTK y de GNOME (y las de Flatpak, a través del portal) también
    avisar_apps_gtk(kaze_ui::tema::actual());
    kaze_ui::tema::al_cambiar(avisar_apps_gtk);
    botones_apps_gtk(&kaze_ui::tema::apariencia_actual());
    kaze_ui::tema::al_cambiar_apariencia(botones_apps_gtk);
    // …y para las de Qt y KDE (Dolphin, Okular…), con tu color de énfasis
    apps_qt::avisar(&kaze_ui::tema::apariencia_actual());
    kaze_ui::tema::al_cambiar_apariencia(apps_qt::avisar);

    vigia::paso("barra de tareas");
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

    // Tres zonas: izquierda (vacía, o las apps si se eligen a la izquierda), centro
    // (inicio y apps), derecha (red, sonido y batería, que abren el centro de
    // control; y el reloj)
    let barra = gtk::CenterBox::new();
    barra.add_css_class("barra-fondo");
    let tareas = Tareas::nuevas(&menu, canal.clone(), contextual.clone(), personalizar.clone());
    // En el borde de abajo de la pantalla también se puede pulsar
    tareas::clic_en_el_borde(&barra);
    let derecha = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    derecha.set_valign(gtk::Align::Center);
    // Mientras se graba la pantalla, un punto rojo con el tiempo; y la flechita
    // de las apps que siguen abiertas sin ventana
    let grabacion = grabacion::Grabacion::nueva();
    derecha.append(&grabacion.boton());
    let bandeja = bandeja::Bandeja::nueva(app, contextual.clone());
    derecha.append(&bandeja.boton());
    derecha.append(&centro.bandeja());
    // El reloj abre el centro de notificaciones (y dice cuántas hay)
    derecha.append(&avisos.boton_reloj(&reloj()));
    barra.set_end_widget(Some(&derecha));

    tareas.menu_de_barra(&barra, administrador::Administrador::nuevo(app), grabacion.clone());

    ventana.set_child(Some(&barra));
    // Alineación y tamaño elegidos en Configuración (y cada vez que cambien)
    let poner = {
        let (ventana, barra, tareas, menu) = (ventana.clone(), barra.clone(), tareas.clone(), menu.clone());
        move |opciones: &Barra| {
            colocar_barra(&ventana, &barra, &tareas, opciones);
            // El menú inicio sale encima de su botón: centrado o a la izquierda
            menu.colocar(opciones.alineacion);
        }
    };
    poner(&kaze_ui::tema::apariencia_actual().barra);
    kaze_ui::tema::al_cambiar_apariencia(move |apariencia| poner(&apariencia.barra));
    ventana.present();

    // El escritorio (iconos, widgets y click derecho), debajo de las ventanas:
    // después de la barra, que es lo primero que se busca con la vista
    {
        let (app, contextual, personalizar, canal) = (app.clone(), contextual.clone(), personalizar.clone(), canal.clone());
        glib::idle_add_local_once(move || {
            vigia::paso("escritorio y widgets");
            let _escritorio = escritorio::Escritorio::nuevo(&app, contextual, personalizar, canal);
        });
    }

    vigia::paso("primer dibujo");
    // Al bloquear, todo lo abierto se cierra (y no salen avisos)
    {
        let (menu, centro, avisos) = (menu.clone(), centro.clone(), avisos.clone());
        bloqueo.al_cambiar(move |bloqueada| {
            if bloqueada {
                menu.cerrar();
                centro.cerrar();
            }
            avisos.poner_bloqueada(bloqueada);
        });
    }

    // Lo que nos cuenta el compositor (este bucle vive lo que la shell: guarda los USB)
    glib::spawn_future_local(async move {
        let _unidades = unidades;
        while let Ok(evento) = eventos.recv().await {
            match evento {
                Evento::Ventanas { lista } => tareas.pintar(lista),
                Evento::AlternarMenu => menu.alternar(),
                Evento::CerrarMenu => {
                    menu.cerrar();
                    centro.cerrar();
                    bandeja.cerrar();
                    avisos.cerrar_centro();
                }
                Evento::AlternarCentro => {
                    avisos.cerrar_centro();
                    centro.alternar();
                }
                Evento::AlternarAvisos => {
                    centro.cerrar();
                    menu.cerrar();
                    avisos.alternar_centro();
                }
                Evento::Bloquear => bloqueo.mostrar(),
                Evento::ElegirPantallas => personalizar.mostrar(personalizar::Pagina::Pantalla),
                Evento::Captura { ruta, modo, escala, ventanas, activa } => {
                    capturas.recibir(ruta, modo, escala, ventanas, activa)
                }
                Evento::Pantalla { info } => {
                    informe::recordar(&info);
                    personalizar.actualizar(info)
                }
                Evento::Juego { activo } => juegos::modo(activo),
                Evento::GraficaJusta => {
                    let abrir = personalizar.clone();
                    avisos.publicar_sistema(
                        "Kaze",
                        "chip",
                        "A la gráfica le cuesta pintar el escritorio",
                        "Kaze ha pasado al modo ligero, con animaciones más cortas, para ir más suelto.",
                        false,
                        &[("ver", "Ver la gráfica")],
                        move |_| abrir.mostrar(personalizar::Pagina::Grafica),
                    );
                }
                Evento::Ritmo { .. } => {}
                Evento::Grabar { pantalla } => grabacion.alternar(&pantalla),
            }
        }
    });
}

/// Modo claro u oscuro para las apps de GTK y GNOME: lo guardamos donde ellas lo
/// miran (gsettings). Solo en la sesión de Kaze: en desarrollo no tocamos tu escritorio.
fn avisar_apps_gtk(tema: kaze_ipc::Tema) {
    let en_kaze = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').next() == Some("Kaze"));
    if !en_kaze {
        return;
    }
    let oscuro = tema == kaze_ipc::Tema::Oscuro;
    let esquema = if oscuro { "prefer-dark" } else { "prefer-light" };
    let mut ordenes = vec![vec!["set", "org.gnome.desktop.interface", "color-scheme", esquema]];
    // Las de GTK 3 solo entienden de temas: Adwaita o Adwaita-dark (si usas otro, no lo tocamos)
    let tema_gtk = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "gtk-theme"])
        .output()
        .map(|s| String::from_utf8_lossy(&s.stdout).trim().trim_matches('\'').to_string())
        .unwrap_or_default();
    if tema_gtk.is_empty() || tema_gtk.starts_with("Adwaita") {
        ordenes.push(vec!["set", "org.gnome.desktop.interface", "gtk-theme", if oscuro { "Adwaita-dark" } else { "Adwaita" }]);
    }
    // El mismo puntero que pinta Kaze, para las apps de GTK que lo cargan ellas
    if let Ok(punteros) = std::env::var("XCURSOR_THEME") {
        let tamano = std::env::var("XCURSOR_SIZE").unwrap_or_else(|_| "24".into());
        for (clave, valor) in [("cursor-theme", punteros), ("cursor-size", tamano)] {
            let _ = std::process::Command::new("gsettings")
                .args(["set", "org.gnome.desktop.interface", clave, &valor])
                .spawn()
                .map(|mut h| std::thread::spawn(move || h.wait()));
        }
    }
    for orden in ordenes {
        let _ = std::process::Command::new("gsettings").args(orden).spawn().map(|mut h| std::thread::spawn(move || h.wait()));
    }
}

/// Las apps que se dibujan su barra de título (Chrome, las de GNOME…) miran en
/// gsettings qué botones poner: los tres, en el lado elegido en Configuración.
fn botones_apps_gtk(apariencia: &kaze_ipc::Apariencia) {
    let en_kaze = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').next() == Some("Kaze"));
    if !en_kaze {
        return;
    }
    thread_local! { static PUESTOS: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) }; }
    let botones = kaze_ui::tema::botones_gtk(apariencia);
    // Los botones, y los colores de la barra de título (cambian con el tema)
    let huella = format!("{botones} {:?}", apariencia.tema);
    if PUESTOS.replace(huella.clone()) == huella {
        return;
    }
    estilo_apps_gtk(apariencia);
    for (clave, valor) in [("button-layout", botones), ("action-double-click-titlebar", "toggle-maximize")] {
        let _ = std::process::Command::new("gsettings")
            .args(["set", "org.gnome.desktop.wm.preferences", clave, valor])
            .spawn()
            .map(|mut h| std::thread::spawn(move || h.wait()));
    }
}

/// La barra de título de las apps de GTK, con el aspecto de las de Kaze: se
/// escribe en el estilo de usuario de GTK 3 y GTK 4 (`~/.config/gtk-*/gtk.css`),
/// salvo que ahí tengas un archivo tuyo. A las apps de Flatpak se les deja leerlo.
fn estilo_apps_gtk(apariencia: &kaze_ipc::Apariencia) {
    let css = kaze_ui::tema::css_apps_gtk(apariencia);
    let config = glib::user_config_dir();
    for version in ["gtk-3.0", "gtk-4.0"] {
        let archivo = config.join(version).join("gtk.css");
        // GTK 3 no conoce "border-spacing" (y lo dice en cada app que se abre)
        let css = if version == "gtk-3.0" { css.replace("  border-spacing: 0;\n", "") } else { css.clone() };
        let actual = std::fs::read_to_string(&archivo).ok();
        let es_de_kaze = actual.as_deref().is_none_or(|texto| texto.starts_with(kaze_ui::tema::MARCA_CSS_APPS));
        if !es_de_kaze || actual.as_deref() == Some(css.as_str()) {
            continue;
        }
        let _ = std::fs::create_dir_all(config.join(version));
        let _ = std::fs::write(&archivo, &css);
    }
    let permisos = glib::user_data_dir().join("flatpak/overrides/global");
    if !permisos.exists()
        && let Some(carpeta) = permisos.parent()
    {
        let _ = std::fs::create_dir_all(carpeta);
        let _ = std::fs::write(&permisos, "[Context]\nfilesystems=xdg-config/gtk-3.0:ro;xdg-config/gtk-4.0:ro;\n");
    }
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

/// Coloca la barra según las opciones: apps en el centro o a la izquierda, y tamaño.
fn colocar_barra(ventana: &gtk::ApplicationWindow, barra: &gtk::CenterBox, tareas: &Tareas, opciones: &Barra) {
    // Sacamos la zona de donde esté y la ponemos donde toca
    if barra.center_widget().as_ref() == Some(tareas.zona.upcast_ref()) {
        barra.set_center_widget(gtk::Widget::NONE);
    }
    if barra.start_widget().as_ref() == Some(tareas.zona.upcast_ref()) {
        barra.set_start_widget(gtk::Widget::NONE);
    }
    match opciones.alineacion {
        AlineacionBarra::Centro => barra.set_center_widget(Some(&tareas.zona)),
        AlineacionBarra::Izquierda => barra.set_start_widget(Some(&tareas.zona)),
    }
    for (tamano, clase) in [
        (TamanoBarra::Pequena, "barra-pequena"),
        (TamanoBarra::Normal, "barra-normal"),
        (TamanoBarra::Grande, "barra-grande"),
    ] {
        if tamano == opciones.tamano {
            ventana.add_css_class(clase);
        } else {
            ventana.remove_css_class(clase);
        }
    }
    ventana.set_default_size(-1, opciones.tamano.alto());
    barra.set_size_request(-1, opciones.tamano.alto());
    tareas.cambiar_tamano(opciones.tamano.icono());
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
            let formato = if kaze_ui::tema::apariencia_actual().barra.segundos { "%H:%M:%S" } else { "%H:%M" };
            hora.set_text(&ahora.format(formato).map(|t| t.to_string()).unwrap_or_default());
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
