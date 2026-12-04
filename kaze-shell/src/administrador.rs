//! El Administrador de tareas: qué apps están abiertas, cuánto gasta cada una y
//! un botón para cerrarlas del todo.
//!
//! Tres partes: las apps que tienen una ventana, las que siguen abiertas sin
//! ventana (en segundo plano) y el sistema, que va junto en una sola fila y no
//! se puede cerrar. Los números se ponen al día cada dos segundos, solo
//! mientras la ventana se ve.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

use gtk::{gio, glib, prelude::*};

use crate::{
    iconos_apps,
    procesos::{self, Clave, Grupo, Proceso},
    ventanas,
    widgets::pagina::{izquierda, nota},
};

const REFRESCO: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub struct Administrador {
    i: Rc<Interior>,
}

struct Interior {
    app: gtk::Application,
    partes: RefCell<Option<Partes>>,
    /// Lo gastado por cada proceso la última vez (para saber cuánto gasta ahora)
    antes: RefCell<HashMap<u32, u64>>,
    antes_total: Cell<Option<(u64, u64)>>,
    leyendo: Cell<bool>,
}

struct Partes {
    ventana: gtk::Window,
    procesador: (gtk::Label, gtk::LevelBar),
    memoria: (gtk::Label, gtk::LevelBar),
    abiertas: Seccion,
    fondo: Seccion,
    sistema: Seccion,
    filas: RefCell<Vec<Fila>>,
}

struct Seccion {
    titulo: gtk::Label,
    caja: gtk::Box,
}

struct Fila {
    clave: Clave,
    fila: gtk::Box,
    icono: gtk::Image,
    nombre: gtk::Label,
    detalle: gtk::Label,
    procesador: gtk::Label,
    memoria: gtk::Label,
    cerrar: gtk::Button,
    grupo: Rc<RefCell<Grupo>>,
}

/// ¿Qué apps tienen ahora mismo una ventana abierta?
fn con_ventana() -> (HashSet<String>, HashSet<String>) {
    let apps = ventanas::instaladas();
    let (mut ids, mut sueltas) = (HashSet::new(), HashSet::new());
    for ventana in ventanas::abiertas() {
        // Un juego abierto desde Steam es una ventana de Steam
        if ventana.steam.is_some() {
            ids.insert("com.valvesoftware.Steam".to_string());
        }
        match ventanas::app_de(&ventana.app_id, &apps) {
            Some(app) => {
                ids.insert(app.id.clone());
            }
            None => {
                sueltas.insert(ventana.app_id.to_lowercase());
            }
        }
    }
    (ids, sueltas)
}

fn porcentaje(parte: f64) -> String {
    if parte < 0.05 { "0 %".into() } else { format!("{} %", format!("{parte:.1}").replace('.', ",")) }
}

impl Administrador {
    pub fn nuevo(app: &gtk::Application) -> Self {
        Administrador {
            i: Rc::new(Interior {
                app: app.clone(),
                partes: RefCell::default(),
                antes: RefCell::default(),
                antes_total: Cell::new(None),
                leyendo: Cell::new(false),
            }),
        }
    }

    /// Abre la ventana (o la trae al frente si ya está abierta).
    pub fn mostrar(&self) {
        if self.i.partes.borrow().is_none() {
            let partes = self.construir();
            self.i.partes.replace(Some(partes));
        }
        if let Some(partes) = self.i.partes.borrow().as_ref() {
            partes.ventana.present();
        }
        self.refrescar();
    }

    fn construir(&self) -> Partes {
        let ventana = gtk::Window::builder()
            .application(&self.i.app)
            .title("Administrador de tareas")
            .default_width(640)
            .default_height(620)
            .hide_on_close(true)
            .build();
        ventana.add_css_class("kaze-app");
        ventana.set_titlebar(Some(&kaze_ui::ventana::barra_titulo(
            &ventana,
            "Administrador de tareas",
            Some(kaze_ui::iconos::imagen("chip", 16)),
        )));

        let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
        pagina.add_css_class("ajustes-pagina");
        pagina.add_css_class("tareas-pagina");

        // Arriba: cómo va el equipo entero
        let resumen = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        resumen.set_homogeneous(true);
        let medidor = |nombre: &str| {
            let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 8);
            tarjeta.add_css_class("ajustes-tarjeta");
            let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let etiqueta = gtk::Label::builder().label(nombre).xalign(0.0).hexpand(true).build();
            let valor = gtk::Label::new(Some("–"));
            valor.add_css_class("tareas-numero");
            cabecera.append(&etiqueta);
            cabecera.append(&valor);
            let barra = gtk::LevelBar::builder().min_value(0.0).max_value(1.0).build();
            barra.add_css_class("tareas-barra");
            tarjeta.append(&cabecera);
            tarjeta.append(&barra);
            resumen.append(&tarjeta);
            (valor, barra)
        };
        let procesador = medidor("Procesador");
        let memoria = medidor("Memoria");
        pagina.append(&resumen);

        let seccion = |nombre: &str| {
            let titulo = izquierda(gtk::Label::new(Some(nombre)));
            titulo.add_css_class("ajustes-h2");
            let caja = gtk::Box::new(gtk::Orientation::Vertical, 4);
            pagina.append(&titulo);
            pagina.append(&caja);
            Seccion { titulo, caja }
        };
        let abiertas = seccion("Aplicaciones");
        let fondo = seccion("En segundo plano");
        let sistema = seccion("Sistema");
        let pie = nota(
            "«Finalizar» cierra la app del todo, con todo lo que tenga abierto: lo que no esté guardado se pierde.",
        );
        pie.set_margin_top(14);
        pagina.append(&pie);

        let desplazable = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&pagina)
            .vexpand(true)
            .build();
        ventana.set_child(Some(&desplazable));

        // Al día mientras se ve
        let yo = self.clone();
        let debil = ventana.downgrade();
        glib::timeout_add_local(REFRESCO, move || {
            let Some(ventana) = debil.upgrade() else { return glib::ControlFlow::Break };
            if ventana.is_visible() {
                yo.refrescar();
            }
            glib::ControlFlow::Continue
        });
        Partes { ventana, procesador, memoria, abiertas, fondo, sistema, filas: RefCell::default() }
    }

    /// Lee los procesos (aparte, para no parar nada) y pinta.
    fn refrescar(&self) {
        if self.i.leyendo.replace(true) {
            return;
        }
        let yo = self.clone();
        glib::spawn_future_local(async move {
            let leido = gio::spawn_blocking(|| (procesos::leer(), procesos::procesador(), procesos::memoria())).await;
            yo.i.leyendo.set(false);
            if let Ok((procesos, procesador, memoria)) = leido {
                yo.pintar(procesos, procesador, memoria);
            }
        });
    }

    fn pintar(&self, procesos: Vec<Proceso>, procesador: Option<(u64, u64)>, memoria: Option<(u64, u64)>) {
        let partes = self.i.partes.borrow();
        let Some(partes) = partes.as_ref() else { return };

        // Cuánto procesador se ha gastado desde la última vez, en total y cada uno
        let pasado = match (self.i.antes_total.replace(procesador), procesador) {
            (Some((trabajo_antes, total_antes)), Some((trabajo, total))) if total > total_antes => {
                Some((trabajo.saturating_sub(trabajo_antes), total - total_antes))
            }
            _ => None,
        };
        let antes = self.i.antes.replace(procesos.iter().map(|proceso| (proceso.pid, proceso.tics)).collect());
        let gastado: HashMap<u32, u64> = procesos
            .iter()
            .filter_map(|proceso| Some((proceso.pid, proceso.tics.saturating_sub(*antes.get(&proceso.pid)?))))
            .collect();

        if let Some((trabajo, total)) = pasado {
            let parte = trabajo as f64 / total as f64;
            partes.procesador.0.set_text(&format!("{:.0} %", parte * 100.0));
            partes.procesador.1.set_value(parte.clamp(0.0, 1.0));
        }
        if let Some((usada, total)) = memoria {
            partes.memoria.0.set_text(&format!("{} de {}", procesos::tamano(usada), procesos::tamano(total)));
            partes.memoria.1.set_value((usada as f64 / total.max(1) as f64).clamp(0.0, 1.0));
        }

        let grupos = procesos::agrupar(&procesos, &ventanas::instaladas(), std::process::id());
        let (con_ventana, sueltas) = con_ventana();
        let mut filas = partes.filas.borrow_mut();
        // Fuera lo que ya no está
        filas.retain(|fila| {
            let sigue = grupos.iter().any(|grupo| grupo.clave == fila.clave);
            if !sigue && let Some(padre) = fila.fila.parent().and_downcast::<gtk::Box>() {
                padre.remove(&fila.fila);
            }
            sigue
        });
        for grupo in &grupos {
            let seccion = match &grupo.clave {
                Clave::Sistema => &partes.sistema,
                Clave::App(id) | Clave::Flatpak(id) if con_ventana.contains(id) => &partes.abiertas,
                Clave::Programa(_) if sueltas.contains(&grupo.icono) => &partes.abiertas,
                _ => &partes.fondo,
            };
            if !filas.iter().any(|fila| fila.clave == grupo.clave) {
                filas.push(self.crear_fila(grupo));
            }
            let Some(fila) = filas.iter().find(|fila| fila.clave == grupo.clave) else { continue };
            if fila.fila.parent().as_ref() != Some(seccion.caja.upcast_ref()) {
                if let Some(padre) = fila.fila.parent().and_downcast::<gtk::Box>() {
                    padre.remove(&fila.fila);
                }
                seccion.caja.append(&fila.fila);
            }
            fila.grupo.replace(grupo.clone());
            if grupo.clave == Clave::Sistema {
                fila.nombre.set_text("Kaze y el sistema");
                fila.detalle.set_text("El escritorio, el sonido, la red… No se puede cerrar.");
            } else {
                fila.nombre.set_text(&grupo.nombre);
                fila.detalle.set_text(&match grupo.pids.len() {
                    1 => "1 proceso".to_string(),
                    cuantos => format!("{cuantos} procesos"),
                });
                iconos_apps::poner(&fila.icono, &grupo.icono, 28);
            }
            if fila.cerrar.label().as_deref() == Some("Cerrando…") {
                // Sigue viva tras pedirle que se cierre: se puede volver a intentar
                fila.cerrar.set_label("Finalizar");
                fila.cerrar.set_sensitive(true);
            }
            let suyo: u64 = grupo.pids.iter().filter_map(|pid| gastado.get(pid)).sum();
            match pasado {
                Some((_, total)) => fila.procesador.set_text(&porcentaje(suyo as f64 * 100.0 / total as f64)),
                None => fila.procesador.set_text("–"),
            }
            fila.memoria.set_text(&procesos::tamano(grupo.memoria));
        }
        // En cada parte, por orden alfabético (no saltan de sitio al cambiar los números)
        for seccion in [&partes.abiertas, &partes.fondo, &partes.sistema] {
            let mut suyas: Vec<&Fila> =
                filas.iter().filter(|fila| fila.fila.parent().as_ref() == Some(seccion.caja.upcast_ref())).collect();
            suyas.sort_by_key(|fila| fila.nombre.text().to_lowercase());
            let mut anterior: Option<gtk::Box> = None;
            for fila in &suyas {
                seccion.caja.reorder_child_after(&fila.fila, anterior.as_ref());
                anterior = Some(fila.fila.clone());
            }
            seccion.titulo.set_visible(!suyas.is_empty());
        }
    }

    fn crear_fila(&self, grupo: &Grupo) -> Fila {
        let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        fila.add_css_class("ajustes-tarjeta");
        fila.add_css_class("tareas-fila");
        let icono = if grupo.clave == Clave::Sistema {
            let icono = gtk::Image::builder().pixel_size(28).build();
            icono.set_paintable(kaze_ui::iconos::textura_app("configuracion").as_ref());
            icono
        } else {
            gtk::Image::builder().pixel_size(28).build()
        };
        let textos = gtk::Box::new(gtk::Orientation::Vertical, 1);
        textos.set_hexpand(true);
        textos.set_valign(gtk::Align::Center);
        let nombre = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
        let detalle = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
        detalle.add_css_class("ajustes-nota");
        textos.append(&nombre);
        textos.append(&detalle);
        let numero = |ayuda: &str| {
            let etiqueta = gtk::Label::builder().xalign(1.0).width_chars(8).tooltip_text(ayuda).build();
            etiqueta.add_css_class("tareas-numero");
            etiqueta
        };
        let procesador = numero("Procesador");
        let memoria = numero("Memoria");
        let cerrar = gtk::Button::with_label("Finalizar");
        cerrar.add_css_class("ajustes-opcion");
        cerrar.add_css_class("tareas-finalizar");
        cerrar.set_valign(gtk::Align::Center);
        // El sistema no se cierra: el hueco se guarda para que los números queden en columna
        if grupo.clave == Clave::Sistema {
            cerrar.set_opacity(0.0);
            cerrar.set_sensitive(false);
        }
        fila.append(&icono);
        fila.append(&textos);
        fila.append(&procesador);
        fila.append(&memoria);
        fila.append(&cerrar);

        let datos = Rc::new(RefCell::new(grupo.clone()));
        cerrar.connect_clicked({
            let (datos, yo) = (datos.clone(), self.clone());
            move |boton| {
                procesos::finalizar(&datos.borrow());
                boton.set_label("Cerrando…");
                boton.set_sensitive(false);
                let yo = yo.clone();
                glib::timeout_add_local_once(Duration::from_millis(700), move || yo.refrescar());
            }
        });
        Fila { clave: grupo.clave.clone(), fila, icono, nombre, detalle, procesador, memoria, cerrar, grupo: datos }
    }
}
