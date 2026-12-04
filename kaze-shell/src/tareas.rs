//! La parte de la barra de tareas con el botón de inicio y las apps: las que has
//! fijado (estén abiertas o no) y las ventanas abiertas.
//!
//! Como en Windows: clic en una ventana la trae al frente (o la minimiza si ya lo
//! estaba); Mayús+clic o clic con la rueda abre otra ventana de esa app; con el
//! botón derecho, el menú para cerrarla o fijarla.
//!
//! Los botones no se rehacen cada vez que cambia algo (un título, la ventana
//! activa…): se actualizan. Si se rehicieran, un clic a medias se perdería.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    path::PathBuf,
    rc::Rc,
};

use gtk::{gdk, glib, prelude::*};
use kaze_ipc::{InfoVentana, Orden};
use kaze_ui::menu_contextual::{Entrada, MenuContextual};

use crate::{
    apps::App,
    iconos_apps, ipc,
    menu::Menu,
    personalizar::{Pagina, Personalizar},
    ventanas,
};

/// Logo de Kaze para el botón de inicio.
const LOGO: &[u8] = include_bytes!("../recursos/logo.png");

/// Qué representa un botón de la barra.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Clave {
    /// Una ventana abierta (por su número)
    Ventana(u64),
    /// Una app fijada que ahora no tiene ninguna ventana
    Fijada(String),
}

/// Lo que un botón sabe en cada momento (cambia sin rehacer el botón).
#[derive(Default)]
struct Estado {
    ventana: Option<InfoVentana>,
    app: Option<App>,
    icono: String,
}

struct Boton {
    clave: Clave,
    boton: gtk::Button,
    imagen: gtk::Image,
    estado: Rc<RefCell<Estado>>,
}

#[derive(Clone)]
pub struct Tareas {
    pub zona: gtk::Box,
    logo: gtk::Image,
    apps: gtk::Box,
    canal: ipc::Canal,
    contextual: MenuContextual,
    personalizar: Personalizar,
    botones: Rc<RefCell<Vec<Boton>>>,
    lista: Rc<RefCell<Vec<InfoVentana>>>,
    tamano: Rc<Cell<i32>>,
    fijadas: Rc<RefCell<Vec<String>>>,
    /// El orden de los botones, si se han movido arrastrándolos
    orden: Rc<RefCell<Vec<String>>>,
    /// El grupo que se está arrastrando ahora (y si ya se ha movido de verdad)
    arrastre: Rc<RefCell<Option<(String, bool)>>>,
    /// Iconos que ya le hemos pasado al compositor (para Alt+Tab)
    enviados: Rc<RefCell<HashSet<(u64, String)>>>,
}

fn archivo_fijadas() -> PathBuf {
    kaze_ui::sistema::carpeta_config().join("barra.json")
}

/// Las apps fijadas a la barra. De serie, el explorador de archivos.
pub fn leer_fijadas() -> Vec<String> {
    std::fs::read_to_string(archivo_fijadas())
        .ok()
        .and_then(|texto| serde_json::from_str::<serde_json::Value>(&texto).ok())
        .and_then(|valor| serde_json::from_value(valor.get("fijadas")?.clone()).ok())
        .unwrap_or_else(|| vec!["kaze:archivos".to_string()])
}

/// El orden en que has dejado los botones al arrastrarlos (vacío: el de serie).
fn leer_orden() -> Vec<String> {
    std::fs::read_to_string(archivo_fijadas())
        .ok()
        .and_then(|texto| serde_json::from_str::<serde_json::Value>(&texto).ok())
        .and_then(|valor| serde_json::from_value(valor.get("orden")?.clone()).ok())
        .unwrap_or_default()
}

fn guardar_barra(fijadas: &[String], orden: &[String]) {
    let ruta = archivo_fijadas();
    if let Some(carpeta) = ruta.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    let _ = std::fs::write(ruta, serde_json::json!({ "fijadas": fijadas, "orden": orden }).to_string());
}

/// A qué grupo de la barra pertenece un botón: todas las ventanas de una app
/// van juntas y se mueven juntas.
fn grupo_de(ventana: Option<&InfoVentana>, app: Option<&App>) -> String {
    match (app, ventana) {
        (Some(app), _) => app.id.clone(),
        (None, Some(ventana)) => format!("ventana:{}", ventana.app_id),
        (None, None) => String::new(),
    }
}

/// Lleva un grupo al sitio `destino` de la fila (contando sin él).
fn mover_grupo(grupos: &[String], grupo: &str, destino: usize) -> Vec<String> {
    let mut nuevos: Vec<String> = grupos.iter().filter(|g| g.as_str() != grupo).cloned().collect();
    nuevos.insert(destino.min(nuevos.len()), grupo.to_string());
    nuevos
}

/// En qué sitio cae un grupo que se arrastra hasta `x`: detrás de todos los
/// que tienen su centro a la izquierda del puntero.
fn sitio_en(centros: &[(String, f64)], grupo: &str, x: f64) -> usize {
    centros.iter().filter(|(otro, centro)| otro != grupo && *centro < x).count()
}

/// La app de una ventana, si la conocemos.
fn duena(ventana: &InfoVentana, apps: &[App]) -> Option<App> {
    if ventanas::es_de_la_shell(&ventana.app_id) {
        // De las ventanas de la shell, solo Configuración es "una app"
        return (ventana.titulo == "Configuración")
            .then(|| apps.iter().find(|a| a.id == "kaze:configuracion").cloned())
            .flatten();
    }
    ventanas::app_de(&ventana.app_id, apps).cloned()
}

/// El icono de una ventana: el de su app; si no la conocemos, lo que encontremos
/// con su nombre.
fn icono_de(ventana: &InfoVentana, app: Option<&App>) -> String {
    // Los juegos de Steam, con el icono que Steam guarda de cada uno
    if let Some(icono) = ventana.steam.and_then(crate::juegos::icono_steam) {
        return icono;
    }
    if let Some(app) = app {
        return app.icono.clone();
    }
    match ventana.app_id.as_str() {
        // El selector de archivos de las apps también lleva el de Archivos
        "os.kaze.Portal" | "kaze-portal" => "kaze:archivos".into(),
        id if ventanas::es_de_la_shell(id) => "kaze:configuracion".into(),
        id => {
            let ultimo = id.rsplit('.').next().unwrap_or(id).to_lowercase();
            [id.to_string(), id.to_lowercase(), ultimo]
                .into_iter()
                .find(|nombre| iconos_apps::textura(nombre, 24).is_some())
                .unwrap_or_default()
        }
    }
}

/// En qué orden van los botones: primero las apps fijadas (con sus ventanas, si
/// tienen), después el resto de ventanas por orden de apertura. Si has movido
/// alguno arrastrándolo, manda el orden en que los dejaste (`movidos`); lo
/// nuevo va al final.
fn ordenar(
    lista: &[InfoVentana],
    apps: &[App],
    fijadas: &[String],
    movidos: &[String],
) -> Vec<(Clave, Option<InfoVentana>, Option<App>)> {
    let con_app: Vec<(&InfoVentana, Option<App>)> = lista.iter().map(|v| (v, duena(v, apps))).collect();
    let mut orden = Vec::new();
    for id in fijadas {
        let Some(app) = apps.iter().find(|a| &a.id == id) else { continue };
        let suyas: Vec<_> = con_app.iter().filter(|(_, d)| d.as_ref().is_some_and(|d| &d.id == id)).collect();
        if suyas.is_empty() {
            orden.push((Clave::Fijada(id.clone()), None, Some(app.clone())));
        }
        for (ventana, _) in suyas {
            orden.push((Clave::Ventana(ventana.id), Some((*ventana).clone()), Some(app.clone())));
        }
    }
    for (ventana, app) in &con_app {
        if app.as_ref().is_some_and(|a| fijadas.contains(&a.id)) {
            continue;
        }
        orden.push((Clave::Ventana(ventana.id), Some((*ventana).clone()), app.clone()));
    }
    if !movidos.is_empty() {
        orden.sort_by_key(|(_, ventana, app)| {
            let grupo = grupo_de(ventana.as_ref(), app.as_ref());
            movidos.iter().position(|movido| *movido == grupo).unwrap_or(usize::MAX)
        });
    }
    orden
}

impl Tareas {
    pub fn nuevas(menu: &Menu, canal: ipc::Canal, contextual: MenuContextual, personalizar: Personalizar) -> Self {
        let zona = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        zona.set_valign(gtk::Align::Center);

        let logo = gdk::Texture::from_bytes(&glib::Bytes::from_static(LOGO)).ok();
        let imagen = gtk::Image::builder().pixel_size(24).build();
        imagen.add_css_class("logo-kaze");
        if let Some(logo) = &logo {
            imagen.set_paintable(Some(logo));
        }
        // Mismo tamaño y misma forma que los botones de las apps: así todo queda
        // alineado (el logo a la misma altura que los iconos)
        let inicio = gtk::Button::builder().child(&imagen).tooltip_text("Inicio").build();
        inicio.add_css_class("boton-barra");
        inicio.add_css_class("boton-inicio");
        let menu = menu.clone();
        inicio.connect_clicked(move |_| menu.alternar());
        zona.append(&inicio);

        let apps = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        zona.append(&apps);
        let tareas = Tareas {
            zona,
            logo: imagen,
            apps,
            canal,
            contextual,
            personalizar,
            botones: Rc::default(),
            lista: Rc::default(),
            tamano: Rc::new(Cell::new(24)),
            fijadas: Rc::new(RefCell::new(leer_fijadas())),
            orden: Rc::new(RefCell::new(leer_orden())),
            arrastre: Rc::default(),
            enviados: Rc::default(),
        };
        tareas.conectar_arrastre();
        // Cuando se sabe qué apps hay instaladas, cada botón coge su icono
        let al_leer = tareas.clone();
        ventanas::al_leer(move || al_leer.repintar());
        tareas.pintar(Vec::new());
        tareas
    }

    pub fn cambiar_tamano(&self, tamano: i32) {
        self.logo.set_pixel_size(tamano);
        if self.tamano.replace(tamano) != tamano {
            for boton in self.botones.borrow().iter() {
                let icono = boton.estado.borrow().icono.clone();
                iconos_apps::poner(&boton.imagen, &icono, tamano);
            }
        }
    }

    /// El compositor ha contado qué ventanas hay: la barra se pone al día.
    pub fn pintar(&self, lista: Vec<InfoVentana>) {
        crate::vigia::paso("pintar la barra");
        ventanas::actualizar(&lista);
        self.lista.replace(lista);
        self.repintar();
    }

    fn repintar(&self) {
        let apps = ventanas::instaladas();
        let lista = self.lista.borrow().clone();
        let orden = ordenar(&lista, &apps, &self.fijadas.borrow(), &self.orden.borrow());

        // Fuera los botones de lo que ya no está
        let quedan: HashSet<&Clave> = orden.iter().map(|(clave, _, _)| clave).collect();
        self.botones.borrow_mut().retain(|boton| {
            let sigue = quedan.contains(&boton.clave);
            if !sigue {
                self.apps.remove(&boton.boton);
            }
            sigue
        });
        self.enviados.borrow_mut().retain(|(id, _)| lista.iter().any(|v| v.id == *id));

        let mut anterior: Option<gtk::Button> = None;
        for (clave, ventana, app) in orden {
            let existe = self.botones.borrow().iter().any(|b| b.clave == clave);
            if !existe {
                let nuevo = self.crear_boton(clave.clone());
                self.apps.append(&nuevo.boton);
                self.botones.borrow_mut().push(nuevo);
            }
            let botones = self.botones.borrow();
            let Some(boton) = botones.iter().find(|b| b.clave == clave) else { continue };
            self.apps.reorder_child_after(&boton.boton, anterior.as_ref());
            anterior = Some(boton.boton.clone());

            let icono = match &ventana {
                Some(ventana) => icono_de(ventana, app.as_ref()),
                None => app.as_ref().map(|a| a.icono.clone()).unwrap_or_default(),
            };
            if boton.estado.borrow().icono != icono || !existe {
                iconos_apps::poner(&boton.imagen, &icono, self.tamano.get());
            }
            let texto = match &ventana {
                Some(v) if !v.titulo.is_empty() => v.titulo.clone(),
                Some(v) => app.as_ref().map(|a| a.nombre.clone()).unwrap_or_else(|| v.app_id.clone()),
                None => app.as_ref().map(|a| a.nombre.clone()).unwrap_or_default(),
            };
            if boton.boton.tooltip_text().as_deref() != Some(texto.as_str()) {
                boton.boton.set_tooltip_text(Some(&texto));
            }
            for (clase, puesta) in [
                ("activa", ventana.as_ref().is_some_and(|v| v.activa)),
                ("minimizada", ventana.as_ref().is_some_and(|v| v.minimizada)),
                ("sin-abrir", ventana.is_none()),
            ] {
                if puesta {
                    boton.boton.add_css_class(clase);
                } else {
                    boton.boton.remove_css_class(clase);
                }
            }
            if let Some(ventana) = &ventana {
                self.enviar_icono(ventana.id, &icono);
            }
            *boton.estado.borrow_mut() = Estado { ventana, app, icono };
        }
    }

    /// Le pasa al compositor el icono de una ventana (lo enseña en Alt+Tab).
    fn enviar_icono(&self, id: u64, icono: &str) {
        if !self.enviados.borrow_mut().insert((id, icono.to_string())) {
            return;
        }
        let Some(textura) = iconos_apps::textura(icono, 32).or_else(|| kaze_ui::iconos::textura_app("app")) else {
            return;
        };
        let carpeta = glib::user_runtime_dir().join("kaze-iconos");
        if std::fs::create_dir_all(&carpeta).is_err() {
            return;
        }
        let ruta = carpeta.join(format!("{id}.png"));
        if textura.save_to_png(&ruta).is_ok() {
            self.canal.enviar(&Orden::IconoVentana { id, ruta: ruta.to_string_lossy().to_string() });
        }
    }

    fn crear_boton(&self, clave: Clave) -> Boton {
        let imagen = gtk::Image::builder().pixel_size(self.tamano.get()).build();
        imagen.set_halign(gtk::Align::Center);
        imagen.set_valign(gtk::Align::Center);
        // La rayita va superpuesta abajo del todo: el icono queda centrado, a la
        // misma altura que el logo de inicio (como en Windows 11)
        let indicador = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        indicador.add_css_class("indicador");
        indicador.set_halign(gtk::Align::Center);
        indicador.set_valign(gtk::Align::End);
        let contenido = gtk::Overlay::new();
        contenido.set_child(Some(&imagen));
        contenido.add_overlay(&indicador);

        let boton = gtk::Button::builder().child(&contenido).build();
        boton.add_css_class("boton-barra");
        boton.add_css_class("app");
        let estado: Rc<RefCell<Estado>> = Rc::default();

        // Clic: traer al frente o minimizar (lo decide el compositor, como en
        // Windows). Con Mayús, otra ventana de la misma app
        let (tareas, para_clic) = (self.clone(), estado.clone());
        boton.connect_clicked(move |boton| {
            let mayus = boton
                .display()
                .default_seat()
                .and_then(|asiento| asiento.keyboard())
                .is_some_and(|teclado| teclado.modifier_state().contains(gdk::ModifierType::SHIFT_MASK));
            let estado = para_clic.borrow();
            match (&estado.ventana, &estado.app) {
                (Some(_), Some(app)) if mayus => tareas.lanzar(app, true),
                (Some(ventana), _) => tareas.canal.enviar(&Orden::PulsarVentana { id: ventana.id }),
                (None, Some(app)) => tareas.lanzar(app, false),
                (None, None) => {}
            }
        });

        // Clic con la rueda: otra ventana de esa app
        let rueda = gtk::GestureClick::builder().button(gdk::BUTTON_MIDDLE).build();
        let (tareas, para_rueda) = (self.clone(), estado.clone());
        rueda.connect_released(move |_, _, _, _| {
            if let Some(app) = para_rueda.borrow().app.clone() {
                tareas.lanzar(&app, true);
            }
        });
        boton.add_controller(rueda);

        // Botón derecho: el menú de esa app
        let derecho = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
        let (tareas, para_menu) = (self.clone(), estado.clone());
        derecho.connect_pressed(move |gesto, _, _, _| {
            gesto.set_state(gtk::EventSequenceState::Claimed);
            let Some(boton) = gesto.widget() else { return };
            tareas.abrir_menu(&boton, &para_menu.borrow());
        });
        boton.add_controller(derecho);

        Boton { clave, boton, imagen, estado }
    }

    /// Abre una app desde la barra. `otra`: una ventana nueva aunque ya haya una.
    fn lanzar(&self, app: &App, otra: bool) {
        if !ventanas::abrir(app, &self.canal, otra) && app.interna() == Some("configuracion") {
            self.personalizar.mostrar(Pagina::Colores);
        }
    }

    fn fijar(&self, id: &str, fijar: bool) {
        {
            let mut fijadas = self.fijadas.borrow_mut();
            fijadas.retain(|f| f != id);
            if fijar {
                fijadas.push(id.to_string());
            }
            guardar_barra(&fijadas, &self.orden.borrow());
        }
        self.repintar();
    }

    /// Los grupos de la fila, de izquierda a derecha, con el centro de cada uno.
    fn centros(&self) -> Vec<(String, f64)> {
        let mut centros: Vec<(String, f64, f64)> = Vec::new();
        let botones = self.botones.borrow();
        let mut hijo = self.apps.first_child();
        while let Some(widget) = hijo {
            hijo = widget.next_sibling();
            let Some(boton) = botones.iter().find(|b| b.boton.upcast_ref::<gtk::Widget>() == &widget) else { continue };
            let Some(caja) = widget.compute_bounds(&self.apps) else { continue };
            let estado = boton.estado.borrow();
            let grupo = grupo_de(estado.ventana.as_ref(), estado.app.as_ref());
            let (izquierda, derecha) = (caja.x() as f64, (caja.x() + caja.width()) as f64);
            match centros.last_mut() {
                Some((ultimo, _, fin)) if *ultimo == grupo => *fin = derecha,
                _ => centros.push((grupo, izquierda, derecha)),
            }
        }
        centros.into_iter().map(|(grupo, inicio, fin)| (grupo, (inicio + fin) / 2.0)).collect()
    }

    fn marcar_arrastre(&self, grupo: &str, si: bool) {
        for boton in self.botones.borrow().iter() {
            let estado = boton.estado.borrow();
            if grupo_de(estado.ventana.as_ref(), estado.app.as_ref()) == grupo {
                if si {
                    boton.boton.add_css_class("moviendo");
                } else {
                    boton.boton.remove_css_class("moviendo");
                }
            }
        }
    }

    /// Arrastrar un botón a un lado u otro lo cambia de sitio (con todas las
    /// ventanas de su app). El orden se recuerda.
    fn conectar_arrastre(&self) {
        const UMBRAL: f64 = 12.0;
        let gesto = gtk::GestureDrag::builder()
            .button(gdk::BUTTON_PRIMARY)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        let tareas = self.clone();
        gesto.connect_drag_begin(move |_, x, _| {
            let grupo = tareas.botones.borrow().iter().find_map(|boton| {
                let caja = boton.boton.compute_bounds(&tareas.apps)?;
                let dentro = x >= caja.x() as f64 && x <= (caja.x() + caja.width()) as f64;
                let estado = boton.estado.borrow();
                dentro.then(|| grupo_de(estado.ventana.as_ref(), estado.app.as_ref()))
            });
            tareas.arrastre.replace(grupo.filter(|g| !g.is_empty()).map(|g| (g, false)));
        });
        let tareas = self.clone();
        gesto.connect_drag_update(move |gesto, dx, _| {
            let Some((grupo, movido)) = tareas.arrastre.borrow().clone() else { return };
            if !movido {
                if dx.abs() < UMBRAL {
                    return;
                }
                // Ya no es un clic: el botón no se pulsa al soltar
                gesto.set_state(gtk::EventSequenceState::Claimed);
                tareas.arrastre.replace(Some((grupo.clone(), true)));
                tareas.marcar_arrastre(&grupo, true);
            }
            let Some((inicio, _)) = gesto.start_point() else { return };
            let centros = tareas.centros();
            let grupos: Vec<String> = centros.iter().map(|(g, _)| g.clone()).collect();
            let nuevos = mover_grupo(&grupos, &grupo, sitio_en(&centros, &grupo, inicio + dx));
            if nuevos != grupos {
                tareas.orden.replace(nuevos);
                tareas.repintar();
            }
        });
        let tareas = self.clone();
        gesto.connect_drag_end(move |_, _, _| {
            let Some((grupo, movido)) = tareas.arrastre.take() else { return };
            if !movido {
                return;
            }
            tareas.marcar_arrastre(&grupo, false);
            // Las fijadas, en el orden en que han quedado
            let orden = tareas.orden.borrow().clone();
            let mut fijadas = tareas.fijadas.borrow_mut();
            fijadas.sort_by_key(|fijada| orden.iter().position(|g| g == fijada).unwrap_or(usize::MAX));
            guardar_barra(&fijadas, &orden);
        });
        self.apps.add_controller(gesto);
    }

    /// Clic derecho en un hueco de la barra: el Administrador de tareas, grabar
    /// la pantalla, ver el escritorio y la configuración de la barra.
    pub fn menu_de_barra(
        &self,
        barra: &impl IsA<gtk::Widget>,
        administrador: crate::administrador::Administrador,
        grabacion: crate::grabacion::Grabacion,
    ) {
        let derecho = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
        let (yo, raiz) = (self.clone(), barra.clone().upcast::<gtk::Widget>());
        derecho.connect_pressed(move |_, _, x, y| {
            // Sobre un botón (una app, el reloj…) manda el botón
            let mut debajo = raiz.pick(x, y, gtk::PickFlags::DEFAULT);
            while let Some(widget) = debajo {
                if widget.is::<gtk::Button>() {
                    return;
                }
                debajo = widget.parent();
            }
            let (administrador, canal_grabar, canal_escritorio, personalizar) =
                (administrador.clone(), yo.canal.clone(), yo.canal.clone(), yo.personalizar.clone());
            let grabar = if grabacion.grabando() { "Parar la grabación" } else { "Grabar la pantalla" };
            let entradas = vec![
                Entrada::accion("Administrador de tareas", Some("chip"), move || administrador.mostrar()),
                Entrada::accion(grabar, Some("videos"), move || canal_grabar.enviar(&Orden::Grabar)).atajo("Win+Alt+R"),
                Entrada::accion("Mostrar el escritorio", Some("pantalla"), move || {
                    canal_escritorio.enviar(&Orden::AlternarEscritorio)
                })
                .atajo("Win+D"),
                Entrada::Separador,
                Entrada::accion("Configuración de la barra de tareas", Some("barra_tareas"), move || {
                    personalizar.mostrar(Pagina::Barra)
                }),
            ];
            let Some((ancho, alto)) = tamano_pantalla(&raiz) else { return };
            let techo = alto - raiz.height() as f64 - 6.0;
            yo.contextual.mostrar(x, techo, Some((ancho, techo)), entradas);
        });
        barra.add_controller(derecho);
    }

    fn abrir_menu(&self, boton: &gtk::Widget, estado: &Estado) {
        let mut entradas = Vec::new();
        if let Some(app) = &estado.app {
            if estado.ventana.is_none() {
                let (tareas, app) = (self.clone(), app.clone());
                entradas.push(Entrada::accion("Abrir", Some("abrir"), move || tareas.lanzar(&app, false)));
            } else if app.interna().is_none() {
                let (tareas, app) = (self.clone(), app.clone());
                entradas.push(Entrada::accion("Abrir otra ventana", Some("nuevo"), move || tareas.lanzar(&app, true)));
            }
            let fijada = self.fijadas.borrow().contains(&app.id);
            let (tareas, id) = (self.clone(), app.id.clone());
            entradas.push(if fijada {
                Entrada::accion("Quitar de la barra de tareas", Some("desfijar"), move || tareas.fijar(&id, false))
            } else {
                Entrada::accion("Fijar a la barra de tareas", Some("fijar"), move || tareas.fijar(&id, true))
            });
        }
        if let Some(ventana) = &estado.ventana {
            if !entradas.is_empty() {
                entradas.push(Entrada::Separador);
            }
            let (canal, id) = (self.canal.clone(), ventana.id);
            entradas.push(Entrada::accion("Cerrar ventana", Some("cerrar"), move || {
                canal.enviar(&Orden::CerrarVentana { id })
            }));
        }
        if entradas.is_empty() {
            return;
        }
        // El menú sale justo encima de la barra, alineado con el botón
        let Some(raiz) = boton.root() else { return };
        let Some(caja) = boton.compute_bounds(&raiz) else { return };
        let Some((ancho, alto)) = tamano_pantalla(boton) else { return };
        let techo = alto - raiz.height() as f64 - 6.0;
        self.contextual.mostrar(caja.x() as f64, techo, Some((ancho, techo)), entradas);
    }
}

/// El tamaño (en píxeles lógicos) de la pantalla donde está un widget.
pub(crate) fn tamano_pantalla(widget: &gtk::Widget) -> Option<(f64, f64)> {
    let pantalla = widget.display();
    let monitor = widget
        .native()
        .and_then(|nativo| nativo.surface())
        .and_then(|superficie| pantalla.monitor_at_surface(&superficie))
        .or_else(|| pantalla.monitors().item(0).and_downcast::<gdk::Monitor>())?;
    let zona = monitor.geometry();
    Some((zona.width() as f64, zona.height() as f64))
}

/// Un clic en la barra que no ha caído en ningún botón (en el borde de abajo de la
/// pantalla, o en el hueco entre dos): vale para el botón que tenga más cerca. Así
/// se puede llevar el ratón al fondo de la pantalla y pulsar, sin apuntar.
pub fn clic_en_el_borde(barra: &impl IsA<gtk::Widget>) {
    let clic = gtk::GestureClick::builder().button(gdk::BUTTON_PRIMARY).build();
    let raiz = barra.clone().upcast::<gtk::Widget>();
    clic.connect_released(move |_, _, x, _| {
        let mut mejor: Option<(f64, gtk::Button)> = None;
        let mut pendientes = vec![raiz.clone()];
        while let Some(widget) = pendientes.pop() {
            if !widget.is_visible() {
                continue;
            }
            if let Some(boton) = widget.downcast_ref::<gtk::Button>() {
                if let Some(caja) = boton.compute_bounds(&raiz) {
                    let (izquierda, derecha) = (caja.x() as f64, (caja.x() + caja.width()) as f64);
                    let distancia = if x < izquierda { izquierda - x } else if x > derecha { x - derecha } else { 0.0 };
                    if distancia <= 10.0 && mejor.as_ref().is_none_or(|(d, _)| distancia < *d) {
                        mejor = Some((distancia, boton.clone()));
                    }
                }
                continue;
            }
            let mut hijo = widget.first_child();
            while let Some(actual) = hijo {
                hijo = actual.next_sibling();
                pendientes.push(actual);
            }
        }
        if let Some((_, boton)) = mejor {
            boton.emit_clicked();
        }
    });
    barra.add_controller(clic);
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ventana(id: u64, app_id: &str) -> InfoVentana {
        InfoVentana { id, titulo: format!("v{id}"), app_id: app_id.into(), activa: false, minimizada: false, steam: None }
    }

    fn apps() -> Vec<App> {
        ["org.kde.konsole", "org.kde.dolphin", "com.spotify.Client"]
            .into_iter()
            .map(crate::apps::de_prueba)
            .collect()
    }

    #[test]
    fn primero_las_fijadas_y_luego_por_orden_de_apertura() {
        let lista = vec![ventana(1, "org.kde.dolphin"), ventana(2, "una-rara"), ventana(3, "org.kde.konsole"), ventana(4, "org.kde.konsole")];
        let fijadas = vec!["com.spotify.Client".to_string(), "org.kde.konsole".to_string()];
        let claves: Vec<Clave> = ordenar(&lista, &apps(), &fijadas, &[]).into_iter().map(|(c, _, _)| c).collect();
        assert_eq!(
            claves,
            vec![
                // Spotify está fijada y cerrada: su botón para abrirla
                Clave::Fijada("com.spotify.Client".into()),
                // Konsole está fijada y tiene dos ventanas: van en su sitio
                Clave::Ventana(3),
                Clave::Ventana(4),
                Clave::Ventana(1),
                Clave::Ventana(2),
            ]
        );
    }

    #[test]
    fn los_botones_se_quedan_donde_los_dejas() {
        let lista = vec![ventana(1, "org.kde.dolphin"), ventana(2, "una-rara"), ventana(3, "org.kde.konsole")];
        let fijadas = vec!["com.spotify.Client".to_string()];
        // Arrastras la ventana rara al principio y Spotify detrás de Dolphin
        let movidos: Vec<String> =
            ["ventana:una-rara", "org.kde.dolphin", "com.spotify.Client"].into_iter().map(String::from).collect();
        let claves: Vec<Clave> = ordenar(&lista, &apps(), &fijadas, &movidos).into_iter().map(|(c, _, _)| c).collect();
        assert_eq!(
            claves,
            vec![
                Clave::Ventana(2),
                Clave::Ventana(1),
                Clave::Fijada("com.spotify.Client".into()),
                // Konsole no estaba cuando se ordenó: al final
                Clave::Ventana(3),
            ]
        );
    }

    #[test]
    fn arrastrar_un_grupo_lo_cambia_de_sitio() {
        let grupos: Vec<String> = ["a", "b", "c", "d"].into_iter().map(String::from).collect();
        let centros: Vec<(String, f64)> = grupos.iter().cloned().zip([20.0, 60.0, 100.0, 140.0]).collect();
        // "a" hasta pasar el centro de "c": queda detrás de "c"
        assert_eq!(sitio_en(&centros, "a", 110.0), 2);
        assert_eq!(mover_grupo(&grupos, "a", 2), ["b", "c", "a", "d"]);
        // "d" al principio
        assert_eq!(sitio_en(&centros, "d", 5.0), 0);
        assert_eq!(mover_grupo(&grupos, "d", 0), ["d", "a", "b", "c"]);
        // Sin moverse apenas, se queda donde estaba
        assert_eq!(mover_grupo(&grupos, "b", sitio_en(&centros, "b", 65.0)), grupos);
        assert_eq!(mover_grupo(&grupos, "c", 99), ["a", "b", "d", "c"]);
    }

    #[test]
    fn una_app_fijada_que_ya_no_esta_instalada_no_sale() {
        let fijadas = vec!["desinstalada".to_string()];
        assert!(ordenar(&[], &apps(), &fijadas, &[]).is_empty());
    }
}
