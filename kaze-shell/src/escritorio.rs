//! El escritorio de Kaze: los iconos de tu carpeta Escritorio, encima del fondo.
//!
//! Funciona como el de Windows:
//! - Clic para seleccionar, Ctrl+clic para añadir, Mayús+clic para un rango.
//! - Arrastrar en un hueco dibuja el rectángulo de selección.
//! - Arrastrar iconos los mueve; se quedan donde los sueltes (alineados a la cuadrícula).
//! - Doble clic o Intro abre. Supr manda a la papelera. F2 renombra. F5 actualiza.
//!   Ctrl+A, Ctrl+C, Ctrl+X, Ctrl+V y Ctrl+Mayús+N (nueva carpeta).
//! - Click derecho: el menú del escritorio o el de los iconos seleccionados.
//!
//! Es una capa "de fondo" (debajo de las ventanas). Si algo cambia en la carpeta
//! (desde la terminal, desde otra app…), el escritorio se actualiza solo.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, SystemTime},
};

use gtk::{gdk, gio, glib, graphene, pango, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use serde::{Deserialize, Serialize};

use kaze_ui::{
    archivos,
    menu_contextual::{Entrada, Marca, MenuContextual},
    miniaturas, portapapeles, sistema,
};

use crate::{
    apps,
    personalizar::{Pagina, Personalizar},
    widgets::Widgets,
};

/// Espacio entre el borde de la pantalla y los iconos.
const MARGEN: f64 = 10.0;
/// Lo que hay que mover el ratón para que cuente como arrastrar (y no como clic).
const UMBRAL_ARRASTRE: f64 = 5.0;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
enum TamanoIconos {
    Grandes,
    #[default]
    Medianos,
    Pequenos,
}

impl TamanoIconos {
    fn icono(self) -> i32 {
        match self {
            TamanoIconos::Grandes => 64,
            TamanoIconos::Medianos => 48,
            TamanoIconos::Pequenos => 32,
        }
    }

    /// Ancho y alto de cada hueco de la cuadrícula.
    fn celda(self) -> (f64, f64) {
        match self {
            TamanoIconos::Grandes => (108.0, 122.0),
            TamanoIconos::Medianos => (92.0, 104.0),
            TamanoIconos::Pequenos => (80.0, 86.0),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
enum Orden {
    #[default]
    Nombre,
    Tamano,
    Tipo,
    Fecha,
}

/// Lo que se recuerda del escritorio (en `~/.config/kaze/escritorio.json`).
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Ajustes {
    tamano: TamanoIconos,
    orden: Orden,
    /// Organizar automáticamente: siempre ordenados, sin huecos
    automatico: bool,
    /// Esconder los iconos (desmarcar "Mostrar iconos del escritorio")
    ocultar: bool,
    /// Dónde está cada icono (columna, fila), por nombre de archivo
    posiciones: HashMap<String, (i32, i32)>,
}

impl Ajustes {
    fn archivo() -> PathBuf {
        sistema::carpeta_config().join("escritorio.json")
    }

    fn cargar() -> Self {
        std::fs::read_to_string(Self::archivo())
            .ok()
            .and_then(|texto| serde_json::from_str(&texto).ok())
            .unwrap_or_default()
    }

    fn guardar(&self) {
        let _ = std::fs::create_dir_all(sistema::carpeta_config());
        if let Ok(texto) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::archivo(), texto);
        }
    }
}

/// Un icono del escritorio.
struct Icono {
    ruta: PathBuf,
    nombre_archivo: String,
    es_carpeta: bool,
    /// Si es un acceso directo a una app (archivo .desktop)
    app: Option<apps::App>,
    bytes: u64,
    modificado: SystemTime,
    tipo: String,
    widget: gtk::Box,
    etiqueta: gtk::Label,
    celda: (i32, i32),
}

enum Arrastre {
    /// Dibujando el rectángulo de selección
    Rectangulo,
    /// Moviendo iconos: el que agarraste y dónde estaba cada uno al empezar
    Iconos {
        origen: PathBuf,
        inicio: Vec<(PathBuf, f64, f64)>,
        movido: bool,
    },
}

#[derive(Clone)]
pub struct Escritorio {
    i: Rc<Interior>,
}

struct Interior {
    ventana: gtk::ApplicationWindow,
    canal: crate::ipc::Canal,
    fijo: gtk::Fixed,
    lienzo: gtk::DrawingArea,
    /// El rectángulo de selección. Es una pieza pequeña que se mueve y cambia de
    /// tamaño: así, al arrastrar, solo se repinta ese trozo y no la pantalla entera
    /// (se nota mucho en equipos lentos: el rectángulo sigue al ratón sin retraso)
    goma: gtk::Box,
    aviso: gtk::Label,
    carpeta: PathBuf,
    iconos: RefCell<Vec<Icono>>,
    seleccion: RefCell<HashSet<PathBuf>>,
    ajustes: RefCell<Ajustes>,
    /// Tamaño de la zona del escritorio (sin la barra de tareas)
    area: Cell<(f64, f64)>,
    /// Rectángulo de selección: (x0, y0, x1, y1)
    rectangulo: Cell<Option<(f64, f64, f64, f64)>>,
    /// Lo que estaba seleccionado al empezar el rectángulo (para Ctrl)
    base_seleccion: RefCell<HashSet<PathBuf>>,
    arrastre: RefCell<Option<Arrastre>>,
    /// El último icono pulsado (para Mayús+clic)
    ancla: RefCell<Option<PathBuf>>,
    /// Clic en un icono que ya estaba seleccionado: al soltar, se queda solo él
    solo_al_soltar: RefCell<Option<PathBuf>>,
    renombrando: RefCell<Option<(PathBuf, gtk::Entry)>>,
    recarga_pendiente: Cell<bool>,
    menu: MenuContextual,
    personalizar: Personalizar,
    monitor: RefCell<Option<gio::FileMonitor>>,
    aviso_reloj: RefCell<Option<glib::SourceId>>,
    /// Los widgets (reloj, tiempo, música…), encima del fondo
    widgets: Widgets,
}

impl Escritorio {
    pub fn nuevo(
        app: &gtk::Application,
        menu: MenuContextual,
        personalizar: Personalizar,
        canal: crate::ipc::Canal,
    ) -> Self {
        let ventana = gtk::ApplicationWindow::new(app);
        ventana.add_css_class("escritorio");
        ventana.init_layer_shell();
        ventana.set_layer(Layer::Background);
        ventana.set_namespace(Some("kaze-escritorio"));
        for borde in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            ventana.set_anchor(borde, true);
        }
        // Recibe el teclado cuando haces clic en él
        ventana.set_keyboard_mode(KeyboardMode::OnDemand);

        let fijo = gtk::Fixed::new();
        let lienzo = gtk::DrawingArea::new();
        lienzo.set_can_target(false);
        let aviso = gtk::Label::new(None);
        aviso.add_css_class("escritorio-aviso");
        aviso.set_halign(gtk::Align::Center);
        aviso.set_valign(gtk::Align::End);
        aviso.set_margin_bottom(24);
        aviso.set_can_target(false);
        aviso.set_visible(false);

        let goma = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        goma.add_css_class("escritorio-goma");
        goma.set_halign(gtk::Align::Start);
        goma.set_valign(gtk::Align::Start);
        goma.set_can_target(false);
        goma.set_visible(false);

        let capas = gtk::Overlay::new();
        capas.set_child(Some(&fijo));
        capas.add_overlay(&lienzo);
        capas.add_overlay(&goma);
        capas.add_overlay(&aviso);
        ventana.set_child(Some(&capas));
        let widgets = Widgets::nuevos(&capas, personalizar.clone());

        let escritorio = Escritorio {
            i: Rc::new(Interior {
                ventana,
                canal,
                fijo,
                lienzo,
                goma,
                aviso,
                carpeta: sistema::carpeta_escritorio(),
                iconos: RefCell::new(Vec::new()),
                seleccion: RefCell::new(HashSet::new()),
                ajustes: RefCell::new(Ajustes::cargar()),
                area: Cell::new((0.0, 0.0)),
                rectangulo: Cell::new(None),
                base_seleccion: RefCell::new(HashSet::new()),
                arrastre: RefCell::new(None),
                ancla: RefCell::new(None),
                solo_al_soltar: RefCell::new(None),
                renombrando: RefCell::new(None),
                recarga_pendiente: Cell::new(false),
                menu,
                personalizar,
                monitor: RefCell::new(None),
                aviso_reloj: RefCell::new(None),
                widgets,
            }),
        };
        escritorio.conectar(&capas);
        // Los iconos se apartan de donde estén los widgets
        let debil = Rc::downgrade(&escritorio.i);
        escritorio.i.widgets.al_recolocar(move || {
            if let Some(i) = debil.upgrade() {
                Escritorio { i }.colocar();
            }
        });
        escritorio.vigilar_carpeta();
        escritorio.recargar();
        escritorio.i.ventana.present();
        escritorio
    }

    // ───────────── Montaje ─────────────

    fn conectar(&self, capas: &gtk::Overlay) {
        // Al cambiar el tamaño de la pantalla, se recolocan los iconos
        let escritorio = self.clone();
        self.i.lienzo.connect_resize(move |_, ancho, alto| {
            escritorio.i.area.set((ancho as f64, alto as f64));
            escritorio.colocar();
        });

        // Clics (con cualquier botón)
        let clic = gtk::GestureClick::builder().button(0).build();
        let escritorio = self.clone();
        clic.connect_pressed(move |gesto, veces, x, y| escritorio.pulsado(gesto, veces, x, y));
        let escritorio = self.clone();
        clic.connect_released(move |_, _, _, _| {
            if let Some(ruta) = escritorio.i.solo_al_soltar.take() {
                escritorio.seleccionar_solo(&ruta);
            }
        });
        capas.add_controller(clic);

        // Arrastrar con el botón izquierdo: rectángulo o mover iconos
        let arrastre = gtk::GestureDrag::builder().button(1).build();
        let escritorio = self.clone();
        arrastre.connect_drag_begin(move |gesto, x, y| escritorio.empieza_arrastre(gesto, x, y));
        let escritorio = self.clone();
        arrastre.connect_drag_update(move |gesto, dx, dy| escritorio.sigue_arrastre(gesto, dx, dy));
        let escritorio = self.clone();
        arrastre.connect_drag_end(move |_, dx, dy| escritorio.termina_arrastre(dx, dy));
        capas.add_controller(arrastre);

        // Soltar archivos (desde Kaze Archivos u otra app): se mueven al escritorio (con Ctrl, se copian)
        let soltar = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY | gdk::DragAction::MOVE);
        let accion = |objetivo: &gtk::DropTarget| {
            if objetivo.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                gdk::DragAction::COPY
            } else {
                gdk::DragAction::MOVE
            }
        };
        soltar.connect_enter(move |objetivo, _, _| accion(objetivo));
        soltar.connect_motion(move |objetivo, _, _| accion(objetivo));
        let escritorio = self.clone();
        soltar.connect_drop(move |objetivo, valor, x, y| {
            let Ok(lista) = valor.get::<gdk::FileList>() else { return false };
            let carpeta = escritorio.i.carpeta.clone();
            let rutas: Vec<PathBuf> = lista
                .files()
                .iter()
                .filter_map(|f| f.path())
                .filter(|r| r.parent() != Some(carpeta.as_path()) && r != &carpeta)
                .collect();
            if rutas.is_empty() {
                return false;
            }
            let mover = accion(objetivo) == gdk::DragAction::MOVE;
            escritorio.pegar_rutas(rutas, mover, Some((x, y)));
            true
        });
        capas.add_controller(soltar);

        // Teclado
        let teclas = gtk::EventControllerKey::new();
        let escritorio = self.clone();
        teclas.connect_key_pressed(move |_, tecla, _, estado| escritorio.tecla(tecla, estado));
        self.i.ventana.add_controller(teclas);

        // Lo cortado se ve más tenue; si se copia otra cosa, vuelve a la normalidad
        let escritorio = self.clone();
        portapapeles::al_cambiar(move || escritorio.pintar_seleccion());
    }

    /// Vigila la carpeta: si algo cambia, se actualiza el escritorio.
    fn vigilar_carpeta(&self) {
        let carpeta = gio::File::for_path(&self.i.carpeta);
        let Ok(monitor) = carpeta.monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) else {
            return;
        };
        let escritorio = self.clone();
        let esperando = Rc::new(Cell::new(false));
        monitor.connect_changed(move |_, _, _, _| {
            // Varios cambios seguidos = una sola recarga
            if esperando.replace(true) {
                return;
            }
            let escritorio = escritorio.clone();
            let esperando = esperando.clone();
            glib::timeout_add_local_once(Duration::from_millis(120), move || {
                esperando.set(false);
                escritorio.recargar();
            });
        });
        self.i.monitor.replace(Some(monitor));
    }

    /// Vuelve a leer la carpeta y rehace los iconos.
    pub fn recargar(&self) {
        if self.i.renombrando.borrow().is_some() {
            self.i.recarga_pendiente.set(true);
            return;
        }
        let tamano = self.i.ajustes.borrow().tamano;
        let mut nuevos: Vec<Icono> = std::fs::read_dir(&self.i.carpeta)
            .map(|entradas| {
                entradas
                    .flatten()
                    .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
                    .filter_map(|e| crear_icono(&e.path(), tamano))
                    .collect()
            })
            .unwrap_or_default();

        for viejo in self.i.iconos.borrow().iter() {
            self.i.fijo.remove(&viejo.widget);
        }
        for icono in &nuevos {
            self.i.fijo.put(&icono.widget, 0.0, 0.0);
        }
        // La selección solo guarda lo que sigue existiendo
        let existentes: HashSet<PathBuf> = nuevos.iter().map(|i| i.ruta.clone()).collect();
        self.i.seleccion.borrow_mut().retain(|r| existentes.contains(r));
        ordenar(&mut nuevos, self.i.ajustes.borrow().orden);
        self.i.iconos.replace(nuevos);
        self.i.fijo.set_visible(!self.i.ajustes.borrow().ocultar);
        self.colocar();
        self.pintar_seleccion();
    }

    /// Columnas y filas que caben en la pantalla.
    fn rejilla(&self) -> (i32, i32) {
        let (ancho, alto) = self.i.area.get();
        let (celda_ancho, celda_alto) = self.i.ajustes.borrow().tamano.celda();
        let columnas = ((ancho - 2.0 * MARGEN) / celda_ancho).floor().max(1.0) as i32;
        let filas = ((alto - 2.0 * MARGEN) / celda_alto).floor().max(1.0) as i32;
        (columnas, filas)
    }

    /// Esquina de arriba a la izquierda de un hueco de la cuadrícula.
    fn posicion(&self, (columna, fila): (i32, i32)) -> (f64, f64) {
        let (celda_ancho, celda_alto) = self.i.ajustes.borrow().tamano.celda();
        (MARGEN + columna as f64 * celda_ancho, MARGEN + fila as f64 * celda_alto)
    }

    /// El hueco de la cuadrícula en esa posición de la pantalla.
    fn celda_en(&self, x: f64, y: f64) -> (i32, i32) {
        let (celda_ancho, celda_alto) = self.i.ajustes.borrow().tamano.celda();
        let (columnas, filas) = self.rejilla();
        let columna = ((x - MARGEN) / celda_ancho).floor() as i32;
        let fila = ((y - MARGEN) / celda_alto).floor() as i32;
        (columna.clamp(0, columnas - 1), fila.clamp(0, filas - 1))
    }

    /// Pone cada icono en su hueco: primero los que tienen sitio guardado y luego
    /// el resto, de arriba abajo y de izquierda a derecha (como en Windows).
    fn colocar(&self) {
        let (columnas, filas) = self.rejilla();
        // Los huecos que tapan los widgets no se usan
        let tapadas = self.celdas_tapadas(columnas, filas);
        let ajustes = self.i.ajustes.borrow();
        let mut iconos = self.i.iconos.borrow_mut();
        let mut ocupadas = tapadas.clone();
        let mut sin_sitio = Vec::new();
        for (indice, icono) in iconos.iter_mut().enumerate() {
            let guardada = (!ajustes.automatico)
                .then(|| ajustes.posiciones.get(&icono.nombre_archivo).copied())
                .flatten()
                .filter(|&(c, f)| c >= 0 && f >= 0 && c < columnas && f < filas && !ocupadas.contains(&(c, f)));
            match guardada {
                Some(celda) => {
                    ocupadas.insert(celda);
                    icono.celda = celda;
                }
                None => sin_sitio.push(indice),
            }
        }
        let mut libres = (0..).flat_map(|c| (0..filas).map(move |f| (c, f))).filter(|celda| !ocupadas.contains(celda));
        for indice in sin_sitio {
            if let Some(celda) = libres.next() {
                iconos[indice].celda = celda;
            }
        }
        drop(ajustes);
        let (celda_ancho, _) = self.i.ajustes.borrow().tamano.celda();
        for icono in iconos.iter() {
            let (x, y) = self.posicion(icono.celda);
            icono.widget.set_size_request(celda_ancho as i32 - 6, -1);
            self.i.fijo.move_(&icono.widget, x + 3.0, y);
        }
    }

    /// Los huecos de la cuadrícula que quedan debajo de algún widget.
    fn celdas_tapadas(&self, columnas: i32, filas: i32) -> HashSet<(i32, i32)> {
        let (celda_ancho, celda_alto) = self.i.ajustes.borrow().tamano.celda();
        let zonas = self.i.widgets.zonas();
        let mut tapadas = HashSet::new();
        for c in 0..columnas {
            for f in 0..filas {
                let (x, y) = self.posicion((c, f));
                // Un poco de margen: que el icono no quede pegado a la tarjeta
                let toca = zonas.iter().any(|&(wx, wy, ww, wh)| {
                    x < wx + ww + 4.0 && wx < x + celda_ancho - 4.0 && y < wy + wh + 4.0 && wy < y + celda_alto - 4.0
                });
                if toca {
                    tapadas.insert((c, f));
                }
            }
        }
        tapadas
    }

    // ───────────── Selección ─────────────

    fn icono_en(&self, x: f64, y: f64) -> Option<PathBuf> {
        let punto = graphene::Point::new(x as f32, y as f32);
        self.i
            .iconos
            .borrow()
            .iter()
            .find(|icono| {
                icono
                    .widget
                    .compute_bounds(&self.i.fijo)
                    .map(|caja| caja.contains_point(&punto))
                    .unwrap_or(false)
            })
            .map(|icono| icono.ruta.clone())
    }

    fn pintar_seleccion(&self) {
        let seleccion = self.i.seleccion.borrow();
        let cortados: HashSet<PathBuf> = portapapeles::cortados().into_iter().collect();
        for icono in self.i.iconos.borrow().iter() {
            marcar(&icono.widget, "seleccionado", seleccion.contains(&icono.ruta));
            marcar(&icono.widget, "cortado", cortados.contains(&icono.ruta));
        }
    }

    fn seleccionar_solo(&self, ruta: &Path) {
        self.i.seleccion.replace(HashSet::from([ruta.to_path_buf()]));
        self.i.ancla.replace(Some(ruta.to_path_buf()));
        self.pintar_seleccion();
    }

    fn seleccionar_nada(&self) {
        self.i.seleccion.borrow_mut().clear();
        self.pintar_seleccion();
    }

    fn seleccionar_todo(&self) {
        let todos = self.i.iconos.borrow().iter().map(|i| i.ruta.clone()).collect();
        self.i.seleccion.replace(todos);
        self.pintar_seleccion();
    }

    /// Lo seleccionado, en el orden en que se ve (por columnas).
    fn seleccionados(&self) -> Vec<PathBuf> {
        let seleccion = self.i.seleccion.borrow();
        let mut lista: Vec<(i32, i32, PathBuf)> = self
            .i
            .iconos
            .borrow()
            .iter()
            .filter(|i| seleccion.contains(&i.ruta))
            .map(|i| (i.celda.0, i.celda.1, i.ruta.clone()))
            .collect();
        lista.sort();
        lista.into_iter().map(|(_, _, ruta)| ruta).collect()
    }

    /// Mayús+clic: todo lo que hay entre el ancla y este icono (en orden de la cuadrícula).
    fn seleccionar_rango(&self, hasta: &Path) {
        let Some(desde) = self.i.ancla.borrow().clone() else {
            self.seleccionar_solo(hasta);
            return;
        };
        let mut orden: Vec<(i32, i32, PathBuf)> =
            self.i.iconos.borrow().iter().map(|i| (i.celda.0, i.celda.1, i.ruta.clone())).collect();
        orden.sort();
        let posicion = |ruta: &Path| orden.iter().position(|(_, _, r)| r == ruta);
        if let (Some(a), Some(b)) = (posicion(&desde), posicion(hasta)) {
            let (a, b) = (a.min(b), a.max(b));
            self.i.seleccion.replace(orden[a..=b].iter().map(|(_, _, r)| r.clone()).collect());
            self.pintar_seleccion();
        }
    }

    // ───────────── Ratón ─────────────

    fn pulsado(&self, gesto: &gtk::GestureClick, veces: i32, x: f64, y: f64) {
        let boton = gesto.current_button();
        let estado = gesto.current_event_state();
        let ctrl = estado.contains(gdk::ModifierType::CONTROL_MASK);
        let mayus = estado.contains(gdk::ModifierType::SHIFT_MASK);
        self.i.solo_al_soltar.replace(None);
        // Los widgets se encargan de sus clics; con el derecho, su menú
        if let Some(id) = self.i.widgets.en(x, y) {
            if boton == gdk::BUTTON_SECONDARY && !self.i.widgets.editando() {
                self.seleccionar_nada();
                self.i.menu.mostrar(x, y, Some(self.limites()), self.i.widgets.entradas_menu(id));
            }
            return;
        }
        if self.i.widgets.ocupa(x, y) {
            return;
        }
        // Clic fuera de una nota: el teclado vuelve al escritorio
        self.soltar_foco_de_widget();
        let tocado = self.icono_en(x, y);

        match (boton, tocado) {
            (gdk::BUTTON_PRIMARY, Some(ruta)) => {
                let ya_estaba = self.i.seleccion.borrow().contains(&ruta);
                if ctrl {
                    if ya_estaba {
                        self.i.seleccion.borrow_mut().remove(&ruta);
                    } else {
                        self.i.seleccion.borrow_mut().insert(ruta.clone());
                    }
                    self.i.ancla.replace(Some(ruta.clone()));
                    self.pintar_seleccion();
                } else if mayus {
                    self.seleccionar_rango(&ruta);
                } else if !ya_estaba {
                    self.seleccionar_solo(&ruta);
                } else {
                    // Puede que vayas a arrastrar todo lo seleccionado; si no, al soltar queda solo este
                    self.i.solo_al_soltar.replace(Some(ruta.clone()));
                }
                if veces == 2 {
                    self.i.solo_al_soltar.replace(None);
                    self.abrir(&ruta);
                }
            }
            (gdk::BUTTON_PRIMARY, None) => {
                if !ctrl && !mayus {
                    self.seleccionar_nada();
                }
            }
            (gdk::BUTTON_SECONDARY, Some(ruta)) => {
                if !self.i.seleccion.borrow().contains(&ruta) {
                    self.seleccionar_solo(&ruta);
                }
                self.menu_iconos(x, y);
            }
            (gdk::BUTTON_SECONDARY, None) => {
                self.seleccionar_nada();
                self.menu_escritorio(x, y);
            }
            _ => {}
        }
    }

    /// Pone el rectángulo de selección donde toca (o lo esconde si no hay).
    fn pintar_goma(&self) {
        let Some((x0, y0, x1, y1)) = self.i.rectangulo.get() else {
            self.i.goma.set_visible(false);
            return;
        };
        let (x, y) = (x0.min(x1).floor() as i32, y0.min(y1).floor() as i32);
        let (ancho, alto) = ((x1 - x0).abs().floor() as i32, (y1 - y0).abs().floor() as i32);
        self.i.goma.set_margin_start(x.max(0));
        self.i.goma.set_margin_top(y.max(0));
        self.i.goma.set_size_request(ancho.max(1), alto.max(1));
        self.i.goma.set_visible(true);
    }

    fn empieza_arrastre(&self, gesto: &gtk::GestureDrag, x: f64, y: f64) {
        if self.i.widgets.ocupa(x, y) {
            gesto.set_state(gtk::EventSequenceState::Denied);
            return;
        }
        if let Some(ruta) = self.icono_en(x, y) {
            // Qué iconos se mueven se decide al empezar a moverse: GTK avisa del
            // arrastre antes que del clic, y el clic es el que selecciona
            self.i.arrastre.replace(Some(Arrastre::Iconos {
                origen: ruta,
                inicio: Vec::new(),
                movido: false,
            }));
        } else {
            let ctrl = gesto.current_event_state().contains(gdk::ModifierType::CONTROL_MASK);
            let base = if ctrl { self.i.seleccion.borrow().clone() } else { HashSet::new() };
            self.i.base_seleccion.replace(base);
            self.i.rectangulo.set(Some((x, y, x, y)));
            self.pintar_goma();
            self.i.arrastre.replace(Some(Arrastre::Rectangulo));
        }
    }

    fn sigue_arrastre(&self, gesto: &gtk::GestureDrag, dx: f64, dy: f64) {
        let mut arrastre = self.i.arrastre.borrow_mut();
        match arrastre.as_mut() {
            Some(Arrastre::Rectangulo) => {
                let Some((x0, y0)) = gesto.start_point() else { return };
                let (x1, y1) = (x0 + dx, y0 + dy);
                self.i.rectangulo.set(Some((x0, y0, x1, y1)));
                self.pintar_goma();
                let zona = graphene::Rect::new(
                    x0.min(x1) as f32,
                    y0.min(y1) as f32,
                    (x1 - x0).abs() as f32,
                    (y1 - y0).abs() as f32,
                );
                let mut seleccion = self.i.base_seleccion.borrow().clone();
                for icono in self.i.iconos.borrow().iter() {
                    let toca = icono
                        .widget
                        .compute_bounds(&self.i.fijo)
                        .map(|caja| caja.intersection(&zona).is_some())
                        .unwrap_or(false);
                    if toca {
                        seleccion.insert(icono.ruta.clone());
                    }
                }
                drop(arrastre);
                self.i.seleccion.replace(seleccion);
                self.pintar_seleccion();
            }
            Some(Arrastre::Iconos { origen, inicio, movido }) => {
                if !*movido && dx.hypot(dy) < UMBRAL_ARRASTRE {
                    return;
                }
                if !*movido {
                    *movido = true;
                    self.i.solo_al_soltar.replace(None);
                    // Si arrastras un icono sin seleccionar, se mueve solo ese
                    if !self.i.seleccion.borrow().contains(origen) {
                        self.i.seleccion.replace(HashSet::from([origen.clone()]));
                        self.pintar_seleccion();
                    }
                    let seleccion = self.i.seleccion.borrow();
                    *inicio = self
                        .i
                        .iconos
                        .borrow()
                        .iter()
                        .filter(|i| seleccion.contains(&i.ruta))
                        .map(|i| {
                            let (x, y) = self.i.fijo.child_position(&i.widget);
                            (i.ruta.clone(), x, y)
                        })
                        .collect();
                }
                let iconos = self.i.iconos.borrow();
                for (ruta, x, y) in inicio.iter() {
                    if let Some(icono) = iconos.iter().find(|i| &i.ruta == ruta) {
                        icono.widget.add_css_class("arrastrando");
                        self.i.fijo.move_(&icono.widget, x + dx, y + dy);
                    }
                }
            }
            None => {}
        }
    }

    fn termina_arrastre(&self, dx: f64, dy: f64) {
        let arrastre = self.i.arrastre.take();
        match arrastre {
            Some(Arrastre::Rectangulo) => {
                self.i.rectangulo.set(None);
                self.pintar_goma();
            }
            Some(Arrastre::Iconos { inicio, movido: true, .. }) => self.soltar_iconos(&inicio, dx, dy),
            _ => {}
        }
    }

    /// Los iconos arrastrados se quedan en el hueco libre más cercano a donde los sueltas.
    fn soltar_iconos(&self, inicio: &[(PathBuf, f64, f64)], dx: f64, dy: f64) {
        let (columnas, filas) = self.rejilla();
        let (celda_ancho, celda_alto) = self.i.ajustes.borrow().tamano.celda();
        let moviendo: HashSet<&PathBuf> = inicio.iter().map(|(r, _, _)| r).collect();
        let mut ocupadas: HashSet<(i32, i32)> = self
            .i
            .iconos
            .borrow()
            .iter()
            .filter(|i| !moviendo.contains(&i.ruta))
            .map(|i| i.celda)
            .collect();
        let mut nuevas = HashMap::new();
        for (ruta, x, y) in inicio {
            let deseada = self.celda_en(x + dx + celda_ancho / 2.0, y + dy + celda_alto / 2.0);
            let celda = hueco_cercano(deseada, &ocupadas, columnas, filas);
            ocupadas.insert(celda);
            nuevas.insert(ruta.clone(), celda);
        }
        for icono in self.i.iconos.borrow().iter() {
            icono.widget.remove_css_class("arrastrando");
        }
        if !self.i.ajustes.borrow().automatico {
            // Guardamos dónde está cada icono, para que todo se quede como lo dejas
            let mut ajustes = self.i.ajustes.borrow_mut();
            for icono in self.i.iconos.borrow().iter() {
                let celda = nuevas.get(&icono.ruta).copied().unwrap_or(icono.celda);
                ajustes.posiciones.insert(icono.nombre_archivo.clone(), celda);
            }
            ajustes.guardar();
        }
        self.colocar();
    }

    // ───────────── Teclado ─────────────

    fn tecla(&self, tecla: gdk::Key, estado: gdk::ModifierType) -> glib::Propagation {
        if self.i.widgets.editando() && tecla == gdk::Key::Escape {
            self.i.widgets.salir_edicion();
            return glib::Propagation::Stop;
        }
        // Escribiendo en un widget (notas): las teclas son suyas
        if self.escribiendo_en_widget() {
            return glib::Propagation::Proceed;
        }
        if self.i.renombrando.borrow().is_some() {
            if tecla == gdk::Key::Escape {
                self.terminar_renombrar(false);
                return glib::Propagation::Stop;
            }
            return glib::Propagation::Proceed;
        }
        let ctrl = estado.contains(gdk::ModifierType::CONTROL_MASK);
        let mayus = estado.contains(gdk::ModifierType::SHIFT_MASK);
        let tecla_minuscula = tecla.to_lower();
        match tecla_minuscula {
            gdk::Key::Delete | gdk::Key::KP_Delete => self.eliminar(),
            gdk::Key::F2 => {
                if let [una] = self.seleccionados().as_slice() {
                    self.empezar_renombrar(una);
                }
            }
            gdk::Key::F5 => self.recargar(),
            gdk::Key::Return | gdk::Key::KP_Enter => {
                for ruta in self.seleccionados() {
                    self.abrir(&ruta);
                }
            }
            gdk::Key::Escape => self.seleccionar_nada(),
            gdk::Key::a if ctrl => self.seleccionar_todo(),
            gdk::Key::c if ctrl => self.copiar(false),
            gdk::Key::x if ctrl => self.copiar(true),
            gdk::Key::v if ctrl => self.pegar(None),
            gdk::Key::n if ctrl && mayus => self.nueva_carpeta(None),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }

    /// Si el teclado lo tiene un cuadro de texto de un widget (la nota).
    fn escribiendo_en_widget(&self) -> bool {
        gtk::prelude::GtkWindowExt::focus(&self.i.ventana).is_some_and(|foco| foco.is::<gtk::TextView>() || foco.is::<gtk::Text>())
            && self.i.renombrando.borrow().is_none()
    }

    fn soltar_foco_de_widget(&self) {
        if self.escribiendo_en_widget() {
            gtk::prelude::GtkWindowExt::set_focus(&self.i.ventana, None::<&gtk::Widget>);
        }
    }

    // ───────────── Menús de click derecho ─────────────

    fn limites(&self) -> (f64, f64) {
        self.i.area.get()
    }

    fn menu_escritorio(&self, x: f64, y: f64) {
        let ajustes = self.i.ajustes.borrow();
        let e = self.clone();
        let cambiar = move |cambio: fn(&mut Ajustes)| {
            let e = e.clone();
            move || e.cambiar_ajustes(cambio)
        };
        let tamano = ajustes.tamano;
        let orden = ajustes.orden;
        let ver = vec![
            Entrada::accion("Iconos grandes", None, cambiar(|a| a.tamano = TamanoIconos::Grandes))
                .marcada(Marca::Punto, tamano == TamanoIconos::Grandes),
            Entrada::accion("Iconos medianos", None, cambiar(|a| a.tamano = TamanoIconos::Medianos))
                .marcada(Marca::Punto, tamano == TamanoIconos::Medianos),
            Entrada::accion("Iconos pequeños", None, cambiar(|a| a.tamano = TamanoIconos::Pequenos))
                .marcada(Marca::Punto, tamano == TamanoIconos::Pequenos),
            Entrada::Separador,
            Entrada::accion("Organizar iconos automáticamente", None, cambiar(|a| a.automatico = !a.automatico))
                .marcada(Marca::Check, ajustes.automatico),
            Entrada::accion("Mostrar iconos del escritorio", None, cambiar(|a| a.ocultar = !a.ocultar))
                .marcada(Marca::Check, !ajustes.ocultar),
        ];
        // Ordenar coloca todo de nuevo en orden (como en Windows)
        let ordenar_por = |texto: &str, nuevo: Orden, cambio: fn(&mut Ajustes)| {
            Entrada::accion(texto, None, cambiar(cambio)).marcada(Marca::Punto, orden == nuevo)
        };
        let ordenar = vec![
            ordenar_por("Nombre", Orden::Nombre, |a| {
                a.orden = Orden::Nombre;
                a.posiciones.clear();
            }),
            ordenar_por("Tamaño", Orden::Tamano, |a| {
                a.orden = Orden::Tamano;
                a.posiciones.clear();
            }),
            ordenar_por("Tipo de elemento", Orden::Tipo, |a| {
                a.orden = Orden::Tipo;
                a.posiciones.clear();
            }),
            ordenar_por("Fecha de modificación", Orden::Fecha, |a| {
                a.orden = Orden::Fecha;
                a.posiciones.clear();
            }),
        ];
        drop(ajustes);

        let e = self.clone();
        let nuevo = vec![
            Entrada::accion("Carpeta", Some("carpeta_nueva"), {
                let e = e.clone();
                move || e.nueva_carpeta(Some((x, y)))
            }),
            Entrada::accion("Documento de texto", Some("documento"), {
                let e = e.clone();
                move || e.nuevo_documento(Some((x, y)))
            }),
        ];
        let hay_algo_que_pegar = self.hay_algo_que_pegar();
        let carpeta = self.i.carpeta.clone();
        let carpeta_terminal = carpeta.clone();
        let personalizar = self.i.personalizar.clone();
        let pantalla = self.i.personalizar.clone();
        let entradas = vec![
            Entrada::submenu("Ver", Some("ver"), ver),
            Entrada::submenu("Ordenar por", Some("ordenar"), ordenar),
            Entrada::accion("Actualizar", Some("actualizar"), {
                let e = e.clone();
                move || e.recargar()
            })
            .atajo("F5"),
            Entrada::Separador,
            Entrada::accion("Pegar", Some("pegar"), {
                let e = e.clone();
                move || e.pegar(Some((x, y)))
            })
            .atajo("Ctrl+V")
            .desactivada_si(!hay_algo_que_pegar),
            Entrada::Separador,
            Entrada::submenu("Nuevo", Some("nuevo"), nuevo),
            Entrada::Separador,
            Entrada::accion("Abrir terminal aquí", Some("terminal"), move || {
                sistema::terminal_en(&carpeta_terminal)
            }),
            Entrada::accion("Abrir carpeta Escritorio", Some("carpeta"), move || {
                sistema::abrir_carpeta(&carpeta)
            }),
            Entrada::Separador,
            Entrada::accion("Configuración de pantalla", Some("pantalla"), move || {
                pantalla.mostrar(Pagina::Pantalla)
            }),
            Entrada::accion("Personalizar", Some("personalizar"), move || {
                personalizar.mostrar(Pagina::Fondo)
            }),
            Entrada::accion("Editar widgets", Some("widgets"), {
                let widgets = self.i.widgets.clone();
                move || widgets.entrar_edicion()
            }),
        ];
        self.i.menu.mostrar(x, y, Some(self.limites()), entradas);
    }

    fn menu_iconos(&self, x: f64, y: f64) {
        let seleccionados = self.seleccionados();
        let uno = seleccionados.len() == 1;
        let e = self.clone();
        let rutas_texto = seleccionados
            .iter()
            .map(|r| r.to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let primero = seleccionados.first().cloned();
        let entradas = vec![
            Entrada::accion("Abrir", Some("abrir"), {
                let e = e.clone();
                move || {
                    for ruta in e.seleccionados() {
                        e.abrir(&ruta);
                    }
                }
            })
            .atajo("Intro"),
            Entrada::Separador,
            Entrada::accion("Cortar", Some("cortar"), {
                let e = e.clone();
                move || e.copiar(true)
            })
            .atajo("Ctrl+X"),
            Entrada::accion("Copiar", Some("copiar"), {
                let e = e.clone();
                move || e.copiar(false)
            })
            .atajo("Ctrl+C"),
            Entrada::accion("Copiar ruta", Some("copiar_ruta"), move || {
                if let Some(pantalla) = gdk::Display::default() {
                    pantalla.clipboard().set_text(&rutas_texto);
                }
            }),
            Entrada::Separador,
            Entrada::accion("Cambiar nombre", Some("renombrar"), {
                let e = e.clone();
                move || {
                    if let Some(ruta) = &primero {
                        e.empezar_renombrar(ruta);
                    }
                }
            })
            .atajo("F2")
            .desactivada_si(!uno),
            Entrada::accion("Eliminar", Some("eliminar"), {
                let e = e.clone();
                move || e.eliminar()
            })
            .atajo("Supr"),
        ];
        self.i.menu.mostrar(x, y, Some(self.limites()), entradas);
    }

    fn cambiar_ajustes(&self, cambio: fn(&mut Ajustes)) {
        let tamano_antes = self.i.ajustes.borrow().tamano;
        {
            let mut ajustes = self.i.ajustes.borrow_mut();
            cambio(&mut ajustes);
            ajustes.guardar();
        }
        if self.i.ajustes.borrow().tamano != tamano_antes {
            // Otro tamaño: hay que rehacer los iconos (y los huecos guardados ya no valen)
            self.i.ajustes.borrow_mut().posiciones.clear();
            self.recargar();
        } else {
            let orden = self.i.ajustes.borrow().orden;
            ordenar(&mut self.i.iconos.borrow_mut(), orden);
            self.i.fijo.set_visible(!self.i.ajustes.borrow().ocultar);
            self.colocar();
        }
    }

    // ───────────── Acciones ─────────────

    fn abrir(&self, ruta: &Path) {
        let app = self
            .i
            .iconos
            .borrow()
            .iter()
            .find(|i| i.ruta == ruta)
            .and_then(|i| i.app.clone());
        match app {
            // Si la app ya está abierta, su ventana pasa al frente
            Some(app) => {
                crate::ventanas::abrir(&app, &self.i.canal, false);
            }
            None => sistema::abrir(ruta),
        }
    }

    /// Lo nuevo (carpeta, documento, lo pegado) aparece donde hiciste clic derecho.
    fn reservar_hueco(&self, nombre: &str, donde: Option<(f64, f64)>) {
        let Some((x, y)) = donde else { return };
        if self.i.ajustes.borrow().automatico {
            return;
        }
        let celda = self.celda_en(x, y);
        let ocupada = self.i.iconos.borrow().iter().any(|i| i.celda == celda);
        if !ocupada {
            let mut ajustes = self.i.ajustes.borrow_mut();
            ajustes.posiciones.insert(nombre.to_string(), celda);
            ajustes.guardar();
        }
    }

    fn crear(&self, donde: Option<(f64, f64)>, crear: fn(&Path) -> std::io::Result<PathBuf>) {
        match crear(&self.i.carpeta) {
            Ok(ruta) => {
                if let Some(nombre) = ruta.file_name() {
                    self.reservar_hueco(&nombre.to_string_lossy(), donde);
                }
                self.recargar();
                self.seleccionar_solo(&ruta);
                self.empezar_renombrar(&ruta);
            }
            Err(error) => self.avisar(&format!("No se pudo crear: {error}")),
        }
    }

    fn nueva_carpeta(&self, donde: Option<(f64, f64)>) {
        self.crear(donde, archivos::nueva_carpeta);
    }

    fn nuevo_documento(&self, donde: Option<(f64, f64)>) {
        self.crear(donde, archivos::nuevo_documento);
    }

    fn eliminar(&self) {
        let seleccionados = self.seleccionados();
        if seleccionados.is_empty() {
            return;
        }
        match archivos::a_la_papelera(&seleccionados) {
            Ok(()) => {
                let texto = if seleccionados.len() == 1 {
                    "Enviado a la papelera".to_string()
                } else {
                    format!("{} elementos enviados a la papelera", seleccionados.len())
                };
                self.avisar(&texto);
            }
            Err(error) => self.avisar(&error),
        }
        self.recargar();
    }

    fn copiar(&self, cortar: bool) {
        let rutas = self.seleccionados();
        if rutas.is_empty() {
            return;
        }
        // Al portapapeles del sistema: se puede pegar en Archivos y en otras apps
        portapapeles::poner(&rutas, cortar);
        self.pintar_seleccion();
    }

    fn hay_algo_que_pegar(&self) -> bool {
        portapapeles::hay_archivos()
    }

    fn pegar(&self, donde: Option<(f64, f64)>) {
        let escritorio = self.clone();
        glib::spawn_future_local(async move {
            if let Some((rutas, cortar)) = portapapeles::leer().await {
                if cortar {
                    // Lo cortado solo se pega una vez
                    portapapeles::vaciar();
                }
                escritorio.pegar_rutas(rutas, cortar, donde);
            }
        });
    }

    fn pegar_rutas(&self, rutas: Vec<PathBuf>, cortar: bool, donde: Option<(f64, f64)>) {
        if rutas.is_empty() {
            return;
        }
        let destino = self.i.carpeta.clone();
        let (emisor, receptor) = async_channel::bounded(1);
        // Copiar puede tardar (carpetas grandes): se hace en otro hilo
        std::thread::spawn(move || {
            let _ = emisor.send_blocking(archivos::pegar(&rutas, &destino, cortar));
        });
        let escritorio = self.clone();
        glib::spawn_future_local(async move {
            let Ok(resultado) = receptor.recv().await else { return };
            match resultado {
                Ok(pegados) => {
                    if let Some(nombre) = pegados.first().and_then(|r| r.file_name()) {
                        escritorio.reservar_hueco(&nombre.to_string_lossy(), donde);
                    }
                    escritorio.recargar();
                    escritorio.i.seleccion.replace(pegados.into_iter().collect());
                    escritorio.pintar_seleccion();
                }
                Err(error) => escritorio.avisar(&error),
            }
        });
    }

    // ───────────── Renombrar ─────────────

    fn empezar_renombrar(&self, ruta: &Path) {
        if self.i.renombrando.borrow().is_some() {
            return;
        }
        let iconos = self.i.iconos.borrow();
        let Some(icono) = iconos.iter().find(|i| i.ruta == ruta) else { return };
        let entrada = gtk::Entry::builder().text(icono.nombre_archivo.as_str()).build();
        entrada.add_css_class("escritorio-renombrar");
        entrada.set_width_chars(1);
        icono.etiqueta.set_visible(false);
        icono.widget.append(&entrada);
        drop(iconos);

        let escritorio = self.clone();
        entrada.connect_activate(move |_| escritorio.terminar_renombrar(true));
        let foco = gtk::EventControllerFocus::new();
        let escritorio = self.clone();
        foco.connect_leave(move |_| {
            let escritorio = escritorio.clone();
            glib::idle_add_local_once(move || escritorio.terminar_renombrar(true));
        });
        entrada.add_controller(foco);

        self.i.renombrando.replace(Some((ruta.to_path_buf(), entrada.clone())));
        entrada.grab_focus();
        // Se selecciona el nombre sin la extensión, como en Windows
        let nombre = entrada.text();
        let fin = match nombre.rfind('.') {
            Some(punto) if punto > 0 && !ruta.is_dir() => nombre[..punto].chars().count() as i32,
            _ => -1,
        };
        entrada.select_region(0, fin);
    }

    fn terminar_renombrar(&self, aceptar: bool) {
        let Some((ruta, entrada)) = self.i.renombrando.take() else { return };
        let nuevo = entrada.text().to_string();
        if let Some(icono) = self.i.iconos.borrow().iter().find(|i| i.ruta == ruta) {
            icono.widget.remove(&entrada);
            icono.etiqueta.set_visible(true);
        }
        if aceptar {
            let viejo = ruta.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if nuevo.trim() != viejo {
                match archivos::renombrar(&ruta, &nuevo) {
                    Ok(nueva_ruta) => {
                        // El icono se queda en su sitio con el nombre nuevo
                        let mut ajustes = self.i.ajustes.borrow_mut();
                        if let Some(celda) = ajustes.posiciones.remove(&viejo) {
                            ajustes.posiciones.insert(nuevo.trim().to_string(), celda);
                        }
                        ajustes.guardar();
                        drop(ajustes);
                        self.i.recarga_pendiente.set(false);
                        self.recargar();
                        self.seleccionar_solo(&nueva_ruta);
                        return;
                    }
                    Err(error) => self.avisar(&error),
                }
            }
        }
        if self.i.recarga_pendiente.replace(false) {
            self.recargar();
        }
    }

    /// Un mensajito abajo durante unos segundos.
    fn avisar(&self, texto: &str) {
        self.i.aviso.set_text(texto);
        self.i.aviso.set_visible(true);
        if let Some(reloj) = self.i.aviso_reloj.take() {
            reloj.remove();
        }
        let aviso = self.i.aviso.clone();
        let escritorio = self.clone();
        let reloj = glib::timeout_add_local_once(Duration::from_secs(3), move || {
            aviso.set_visible(false);
            escritorio.i.aviso_reloj.take();
        });
        self.i.aviso_reloj.replace(Some(reloj));
    }
}

// ───────────── Iconos ─────────────

fn crear_icono(ruta: &Path, tamano: TamanoIconos) -> Option<Icono> {
    let datos = std::fs::metadata(ruta).ok()?;
    let nombre_archivo = ruta.file_name()?.to_string_lossy().to_string();
    let es_carpeta = datos.is_dir();
    let app = (ruta.extension().and_then(|e| e.to_str()) == Some("desktop"))
        .then(|| apps::desde_archivo(ruta))
        .flatten();
    let (tipo, _) = gio::content_type_guess(Some(ruta), None);
    let tipo = if es_carpeta { "inode/directory".into() } else { tipo.to_string() };

    let lado = tamano.icono();
    let imagen = match &app {
        Some(app) => crate::iconos_apps::imagen(&app.icono, lado),
        None => {
            let imagen = gtk::Image::from_gicon(&gio::content_type_get_icon(&tipo));
            imagen.set_pixel_size(lado);
            imagen
        }
    };
    // Las fotos se ven en miniatura
    if !es_carpeta && miniaturas::es_imagen(ruta) {
        let imagen_debil = imagen.downgrade();
        miniaturas::pedir(ruta.to_path_buf(), lado * 2, lado * 2, move |textura| {
            if let Some(imagen) = imagen_debil.upgrade() {
                imagen.set_paintable(Some(&textura));
            }
        });
    }

    let nombre = app.as_ref().map(|a| a.nombre.clone()).unwrap_or_else(|| nombre_archivo.clone());
    let etiqueta = gtk::Label::builder()
        .label(nombre.as_str())
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .lines(2)
        .ellipsize(pango::EllipsizeMode::End)
        .justify(gtk::Justification::Center)
        .max_width_chars(match tamano {
            TamanoIconos::Grandes => 13,
            TamanoIconos::Medianos => 11,
            TamanoIconos::Pequenos => 10,
        })
        .build();

    let widget = gtk::Box::new(gtk::Orientation::Vertical, 4);
    widget.add_css_class("escritorio-icono");
    widget.set_tooltip_text(Some(&nombre));
    widget.append(&imagen);
    widget.append(&etiqueta);

    Some(Icono {
        ruta: ruta.to_path_buf(),
        nombre_archivo,
        es_carpeta,
        app,
        bytes: datos.len(),
        modificado: datos.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        tipo,
        widget,
        etiqueta,
        celda: (0, 0),
    })
}

/// Ordena los iconos: carpetas primero y luego según lo elegido.
fn ordenar(iconos: &mut [Icono], orden: Orden) {
    let nombre = |i: &Icono| crate::apps::normalizar(&i.nombre_archivo);
    match orden {
        Orden::Nombre => iconos.sort_by_key(|i| (!i.es_carpeta, nombre(i))),
        Orden::Tamano => iconos.sort_by_key(|i| (!i.es_carpeta, i.bytes, nombre(i))),
        Orden::Tipo => iconos.sort_by_key(|i| (!i.es_carpeta, i.tipo.clone(), nombre(i))),
        Orden::Fecha => iconos.sort_by_key(|i| (!i.es_carpeta, std::cmp::Reverse(i.modificado), nombre(i))),
    }
}

fn marcar(widget: &impl IsA<gtk::Widget>, clase: &str, si: bool) {
    if si {
        widget.add_css_class(clase);
    } else {
        widget.remove_css_class(clase);
    }
}

/// El hueco libre más cercano a `deseado` dentro de la cuadrícula.
fn hueco_cercano(deseado: (i32, i32), ocupadas: &HashSet<(i32, i32)>, columnas: i32, filas: i32) -> (i32, i32) {
    let dentro = |(c, f): (i32, i32)| c >= 0 && f >= 0 && c < columnas && f < filas;
    let mut mejor: Option<((i32, i32), i32)> = None;
    for radio in 0..=(columnas + filas) {
        for c in deseado.0 - radio..=deseado.0 + radio {
            for f in deseado.1 - radio..=deseado.1 + radio {
                let celda = (c, f);
                if !dentro(celda) || ocupadas.contains(&celda) {
                    continue;
                }
                let distancia = (c - deseado.0).pow(2) + (f - deseado.1).pow(2);
                if mejor.map(|(_, d)| distancia < d).unwrap_or(true) {
                    mejor = Some((celda, distancia));
                }
            }
        }
        if let Some((celda, _)) = mejor {
            return celda;
        }
    }
    // Todo lleno: a la derecha de todo
    (columnas, 0)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn hueco_mas_cercano() {
        let ocupadas = HashSet::from([(0, 0), (1, 0)]);
        assert_eq!(hueco_cercano((2, 0), &ocupadas, 5, 5), (2, 0));
        assert_eq!(hueco_cercano((0, 0), &ocupadas, 5, 5), (0, 1));
        assert_eq!(hueco_cercano((9, 9), &ocupadas, 5, 5), (4, 4));
    }
}
