//! La ventana de Kaze Archivos.
//!
//! ```text
//! ┌──────────────────────────────────────────────────────────────────────┐
//! │ ← → ↑ ⟳  [ Inicio › Documentos › Fotos ]   [🔍 Buscar en Fotos ]  — ▢ ✕ │  cabecera
//! │ [+ Nuevo ▾] │ ✂ ⧉ 📋 ✎ 🗑 │ [Ordenar ▾] [Ver ▾] │ 🗜 ⇩        ⓘ  >_    │  comandos
//! ├────────────┬─────────────────────────────────────────────────────────┤
//! │ Inicio     │                                                         │
//! │ Escritorio │      (los archivos: en iconos o en lista)               │
//! │ Descargas  │                                                         │
//! │ …          │                                                         │
//! ├────────────┴─────────────────────────────────────────────────────────┤
//! │ 12 elementos · 2 seleccionados (4,2 MB)          Copiando…    ▦ ☰   │  estado
//! └──────────────────────────────────────────────────────────────────────┘
//! ```
//!
//! Los archivos se leen con `gtk::DirectoryList`: se cargan poco a poco (carpetas
//! enormes no congelan nada) y se actualizan solos si algo cambia en la carpeta.
//! Encima van un filtro (buscador y ocultos) y la ordenación (carpetas primero).

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use gtk::{gdk, gio, glib, prelude::*};
use kaze_ui::{
    archivos,
    dialogo::Dialogos,
    formato, iconos,
    menu_contextual::{Entrada, Marca, MenuContextual},
    miniaturas, portapapeles, sistema,
};
use serde::{Deserialize, Serialize};

use crate::{
    comprimir,
    lugares::{self, Ubicacion},
    papelera, propiedades,
};

/// Lo que pedimos saber de cada archivo.
const ATRIBUTOS: &str = "standard::name,standard::display-name,standard::type,standard::size,\
standard::content-type,standard::icon,standard::is-hidden,standard::is-backup,standard::is-symlink,time::modified";

// ───────────── Ajustes que se recuerdan ─────────────

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
enum Vista {
    #[default]
    Iconos,
    Lista,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
enum Tamano {
    Grandes,
    #[default]
    Medianos,
    Pequenos,
}

impl Tamano {
    fn icono(self) -> i32 {
        match self {
            Tamano::Grandes => 96,
            Tamano::Medianos => 64,
            Tamano::Pequenos => 40,
        }
    }

    fn ancho(self) -> i32 {
        match self {
            Tamano::Grandes => 128,
            Tamano::Medianos => 104,
            Tamano::Pequenos => 88,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
struct Ajustes {
    vista: Vista,
    tamano: Tamano,
    ocultos: bool,
}

impl Ajustes {
    fn archivo() -> PathBuf {
        sistema::carpeta_config().join("archivos.json")
    }

    fn cargar() -> Self {
        std::fs::read_to_string(Self::archivo())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn guardar(&self) {
        let _ = std::fs::create_dir_all(sistema::carpeta_config());
        if let Ok(texto) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::archivo(), texto);
        }
    }
}

// ───────────── Ayudas con FileInfo ─────────────

fn info(objeto: &glib::Object) -> Option<gio::FileInfo> {
    objeto.downcast_ref::<gio::FileInfo>().cloned()
}

/// La ruta de un elemento (DirectoryList guarda el archivo en "standard::file").
fn ruta_de(info: &gio::FileInfo) -> Option<PathBuf> {
    info.attribute_object("standard::file")
        .and_downcast::<gio::File>()
        .and_then(|f| f.path())
}

fn es_carpeta(info: &gio::FileInfo) -> bool {
    info.file_type() == gio::FileType::Directory
}

fn nombre(info: &gio::FileInfo) -> String {
    info.display_name().to_string()
}

fn tipo_legible(info: &gio::FileInfo) -> String {
    if es_carpeta(info) {
        return "Carpeta".into();
    }
    info.content_type()
        .map(|t| gio::content_type_get_description(&t).to_string())
        .unwrap_or_else(|| "Archivo".into())
}

fn icono_de(info: &gio::FileInfo) -> gtk::Image {
    match info.icon() {
        Some(icono) => gtk::Image::from_gicon(&icono),
        None => gtk::Image::from_icon_name(if es_carpeta(info) { "folder" } else { "text-x-generic" }),
    }
}

/// Recorre un widget y todos los que lleva dentro.
fn recorrer(widget: &gtk::Widget, f: &mut dyn FnMut(&gtk::Widget)) {
    f(widget);
    let mut hijo = widget.first_child();
    while let Some(w) = hijo {
        recorrer(&w, f);
        hijo = w.next_sibling();
    }
}

fn marcar(widget: &impl IsA<gtk::Widget>, clase: &str, si: bool) {
    if si {
        widget.add_css_class(clase);
    } else {
        widget.remove_css_class(clase);
    }
}

// ───────────── La ventana ─────────────

#[derive(Clone)]
pub struct Explorador {
    i: Rc<Interior>,
}

struct Interior {
    app: gtk::Application,
    ventana: gtk::ApplicationWindow,
    ajustes: Cell<Ajustes>,

    ubicacion: RefCell<Ubicacion>,
    historial: RefCell<Vec<Ubicacion>>,
    posicion: Cell<usize>,

    lista: gtk::DirectoryList,
    filtro: gtk::CustomFilter,
    ordenada: gtk::SortListModel,
    seleccion: gtk::MultiSelection,
    ocultos: Rc<Cell<bool>>,
    busqueda: Rc<RefCell<String>>,

    pila: gtk::Stack,
    rejilla: gtk::GridView,
    columnas: gtk::ColumnView,
    col_nombre: gtk::ColumnViewColumn,
    col_fecha: gtk::ColumnViewColumn,
    col_tipo: gtk::ColumnViewColumn,
    col_tamano: gtk::ColumnViewColumn,
    vacia: gtk::Label,

    atras: gtk::Button,
    adelante: gtk::Button,
    arriba: gtk::Button,
    migas: gtk::Box,
    migas_desplazable: gtk::ScrolledWindow,
    ruta_pila: gtk::Stack,
    ruta_entrada: gtk::Entry,
    buscador: gtk::SearchEntry,

    comandos_normales: gtk::Box,
    comandos_papelera: gtk::Box,
    con_seleccion: RefCell<Vec<gtk::Button>>,
    renombrar: gtk::Button,
    extraer: gtk::Button,
    pegar: gtk::Button,
    restaurar: gtk::Button,
    borrar_papelera: gtk::Button,
    vaciar: gtk::Button,
    boton_iconos: gtk::Button,
    boton_lista: gtk::Button,

    lateral: gtk::ListBox,
    filas_lugares: RefCell<Vec<(gtk::ListBoxRow, Ubicacion)>>,

    estado: gtk::Label,
    trabajo: gtk::Label,
    girando: gtk::Spinner,
    trabajos: Cell<u32>,
    aviso_reloj: RefCell<Option<glib::SourceId>>,

    menu: MenuContextual,
    dialogos: Dialogos,
    /// Rutas que hay que seleccionar en cuanto aparezcan (lo recién creado, pegado…)
    pendiente: RefCell<Option<(Vec<PathBuf>, bool)>>,
}

impl Explorador {
    pub fn nuevo(app: &gtk::Application, destino: Ubicacion) -> Self {
        let ajustes = Ajustes::cargar();
        let ventana = gtk::ApplicationWindow::builder()
            .application(app)
            .title("Archivos")
            .default_width(1080)
            .default_height(680)
            .build();
        ventana.add_css_class("kaze-app");
        ventana.add_css_class("archivos");

        // Modelo: carpeta → filtro → orden → selección
        let lista = gtk::DirectoryList::new(Some(ATRIBUTOS), None::<&gio::File>);
        lista.set_monitored(true);
        let ocultos = Rc::new(Cell::new(ajustes.ocultos));
        let busqueda = Rc::new(RefCell::new(String::new()));
        let filtro = {
            let ocultos = ocultos.clone();
            let busqueda = busqueda.clone();
            gtk::CustomFilter::new(move |objeto| {
                let Some(info) = info(objeto) else { return false };
                if !ocultos.get() && (info.is_hidden() || info.is_backup()) {
                    return false;
                }
                let buscado = busqueda.borrow();
                buscado.is_empty() || kaze_ui::formato::contiene(&nombre(&info), &buscado)
            })
        };
        let filtrada = gtk::FilterListModel::new(Some(lista.clone()), Some(filtro.clone()));

        let (columnas, col_nombre, col_fecha, col_tipo, col_tamano) = crear_columnas();
        let carpetas_primero = gtk::CustomSorter::new(|a, b| {
            let (Some(a), Some(b)) = (info(a), info(b)) else { return gtk::Ordering::Equal };
            es_carpeta(&b).cmp(&es_carpeta(&a)).into()
        });
        let orden = gtk::MultiSorter::new();
        orden.append(carpetas_primero);
        if let Some(sorter) = columnas.sorter() {
            orden.append(sorter);
        }
        let ordenada = gtk::SortListModel::new(Some(filtrada), Some(orden));
        let seleccion = gtk::MultiSelection::new(Some(ordenada.clone()));
        columnas.set_model(Some(&seleccion));
        columnas.sort_by_column(Some(&col_nombre), gtk::SortType::Ascending);

        let rejilla = gtk::GridView::builder()
            .model(&seleccion)
            .enable_rubberband(true)
            .max_columns(40)
            .min_columns(1)
            .build();
        rejilla.add_css_class("archivo-rejilla");

        // Piezas de la barra
        let atras = iconos::boton("atras", "Atrás (Alt+←)");
        let adelante = iconos::boton("adelante", "Adelante (Alt+→)");
        let arriba = iconos::boton("arriba", "Subir a la carpeta de arriba (Alt+↑)");
        let migas = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let migas_desplazable = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .child(&migas)
            .hexpand(true)
            .build();
        let ruta_entrada = gtk::Entry::new();
        ruta_entrada.add_css_class("archivos-ruta-entrada");
        let ruta_pila = gtk::Stack::new();
        ruta_pila.add_named(&migas_desplazable, Some("migas"));
        ruta_pila.add_named(&ruta_entrada, Some("entrada"));
        let buscador = gtk::SearchEntry::builder().placeholder_text("Buscar").width_request(260).build();
        buscador.add_css_class("archivos-buscador");

        let pila = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(120)
            .build();
        let vacia = gtk::Label::new(None);
        vacia.add_css_class("archivos-vacio");
        vacia.set_can_target(false);
        vacia.set_valign(gtk::Align::Center);
        vacia.set_halign(gtk::Align::Center);
        vacia.set_visible(false);

        let lateral = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Single).build();
        lateral.add_css_class("archivos-lateral");

        let raiz = gtk::Overlay::new();
        let menu = MenuContextual::en_capa(&raiz);
        let dialogos = Dialogos::en(&raiz);

        let boton_iconos = iconos::boton("ver", "Iconos (Ctrl+1)");
        let boton_lista = iconos::boton("lista", "Lista con detalles (Ctrl+2)");

        let explorador = Explorador {
            i: Rc::new(Interior {
                app: app.clone(),
                ventana,
                ajustes: Cell::new(ajustes),
                ubicacion: RefCell::new(destino.clone()),
                historial: RefCell::new(Vec::new()),
                posicion: Cell::new(0),
                lista,
                filtro,
                ordenada,
                seleccion,
                ocultos,
                busqueda,
                pila,
                rejilla,
                columnas,
                col_nombre,
                col_fecha,
                col_tipo,
                col_tamano,
                vacia,
                atras,
                adelante,
                arriba,
                migas,
                migas_desplazable,
                ruta_pila,
                ruta_entrada,
                buscador,
                comandos_normales: gtk::Box::new(gtk::Orientation::Horizontal, 2),
                comandos_papelera: gtk::Box::new(gtk::Orientation::Horizontal, 2),
                con_seleccion: RefCell::new(Vec::new()),
                renombrar: iconos::boton("renombrar", "Cambiar nombre (F2)"),
                extraer: iconos::boton("extraer", "Extraer aquí"),
                pegar: iconos::boton("pegar", "Pegar (Ctrl+V)"),
                restaurar: boton_con_texto("restaurar", "Restaurar", false),
                borrar_papelera: boton_con_texto("eliminar", "Eliminar para siempre", false),
                vaciar: boton_con_texto("eliminar", "Vaciar papelera", false),
                boton_iconos,
                boton_lista,
                lateral,
                filas_lugares: RefCell::new(Vec::new()),
                estado: gtk::Label::new(None),
                trabajo: gtk::Label::new(None),
                girando: gtk::Spinner::new(),
                trabajos: Cell::new(0),
                aviso_reloj: RefCell::new(None),
                menu,
                dialogos,
                pendiente: RefCell::new(None),
            }),
        };
        explorador.montar(&raiz);
        explorador.conectar();
        explorador.ir(destino, true);
        explorador
    }

    pub fn mostrar(&self) {
        self.i.ventana.present();
    }

    // ───────────── Montaje de la interfaz ─────────────

    fn montar(&self, raiz: &gtk::Overlay) {
        let i = &self.i;

        // Cabecera (hace de barra de título: se arrastra y doble clic maximiza)
        let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        cabecera.add_css_class("archivos-cabecera");
        let navegacion = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        // Botones de ventana estilo Mac (si se eligen en Configuración → Ventanas)
        cabecera.append(&kaze_ui::ventana::controles_mac(&i.ventana));
        navegacion.append(&i.atras);
        navegacion.append(&i.adelante);
        navegacion.append(&i.arriba);
        let actualizar = iconos::boton("actualizar", "Actualizar (F5)");
        let e = self.clone();
        actualizar.connect_clicked(move |_| e.actualizar());
        navegacion.append(&actualizar);
        cabecera.append(&navegacion);
        i.ruta_pila.add_css_class("archivos-ruta");
        i.ruta_pila.set_hexpand(true);
        cabecera.append(&i.ruta_pila);
        cabecera.append(&i.buscador);
        cabecera.append(&kaze_ui::ventana::controles(&i.ventana));
        let asa = gtk::WindowHandle::new();
        asa.set_child(Some(&cabecera));
        i.ventana.set_titlebar(Some(&asa));

        // Barra de comandos
        let comandos = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        comandos.add_css_class("archivos-comandos");
        self.montar_comandos();
        comandos.append(&i.comandos_normales);
        comandos.append(&i.comandos_papelera);

        // Lateral
        self.montar_lateral();
        let lateral = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&i.lateral)
            .width_request(210)
            .build();
        lateral.add_css_class("archivos-lateral-fondo");

        // Contenido: iconos o lista
        self.montar_fabrica_rejilla();
        let desplazable_rejilla = gtk::ScrolledWindow::builder()
            .child(&i.rejilla)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let desplazable_lista = gtk::ScrolledWindow::builder().child(&i.columnas).build();
        i.pila.add_named(&desplazable_rejilla, Some("iconos"));
        i.pila.add_named(&desplazable_lista, Some("lista"));
        let contenido = gtk::Overlay::new();
        contenido.add_css_class("archivos-contenido");
        contenido.set_child(Some(&i.pila));
        contenido.add_overlay(&i.vacia);
        contenido.set_hexpand(true);
        contenido.set_vexpand(true);
        self.soltar_en(&contenido, None);

        let cuerpo = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        cuerpo.append(&lateral);
        cuerpo.append(&contenido);

        // Barra de estado
        let estado = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        estado.add_css_class("archivos-estado");
        i.estado.set_xalign(0.0);
        i.estado.set_hexpand(true);
        estado.append(&i.estado);
        estado.append(&i.girando);
        estado.append(&i.trabajo);
        let vistas = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        vistas.append(&i.boton_iconos);
        vistas.append(&i.boton_lista);
        estado.append(&vistas);

        let todo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        todo.append(&comandos);
        todo.append(&cuerpo);
        todo.append(&estado);
        raiz.set_child(Some(&todo));
        i.ventana.set_child(Some(raiz));
        self.poner_vista(i.ajustes.get().vista);
    }

    fn montar_comandos(&self) {
        let i = &self.i;
        let normales = &i.comandos_normales;

        let nuevo = boton_con_texto("nuevo", "Nuevo", true);
        let e = self.clone();
        nuevo.connect_clicked(move |boton| {
            let e2 = e.clone();
            let e3 = e.clone();
            e.i.menu.mostrar_bajo(
                boton,
                vec![
                    Entrada::accion("Carpeta", Some("carpeta_nueva"), move || e2.nueva_carpeta()).atajo("Ctrl+Mayús+N"),
                    Entrada::accion("Documento de texto", Some("documento"), move || e3.nuevo_documento()),
                ],
            );
        });
        normales.append(&nuevo);
        normales.append(&separador());

        let cortar = iconos::boton("cortar", "Cortar (Ctrl+X)");
        let copiar = iconos::boton("copiar", "Copiar (Ctrl+C)");
        let eliminar = iconos::boton("eliminar", "Enviar a la papelera (Supr)");
        let e = self.clone();
        cortar.connect_clicked(move |_| e.copiar(true));
        let e = self.clone();
        copiar.connect_clicked(move |_| e.copiar(false));
        let e = self.clone();
        i.pegar.connect_clicked(move |_| e.pegar(None));
        let e = self.clone();
        i.renombrar.connect_clicked(move |_| e.renombrar());
        let e = self.clone();
        eliminar.connect_clicked(move |_| e.eliminar());
        for boton in [&cortar, &copiar, &i.pegar, &i.renombrar, &eliminar] {
            normales.append(boton);
        }
        normales.append(&separador());

        let ordenar = boton_con_texto("ordenar", "Ordenar", true);
        let e = self.clone();
        ordenar.connect_clicked(move |boton| e.i.menu.mostrar_bajo(boton, e.entradas_ordenar()));
        let ver = boton_con_texto("ver", "Ver", true);
        let e = self.clone();
        ver.connect_clicked(move |boton| e.i.menu.mostrar_bajo(boton, e.entradas_ver()));
        normales.append(&ordenar);
        normales.append(&ver);
        normales.append(&separador());

        let comprimir = iconos::boton("comprimir", "Comprimir en ZIP");
        let e = self.clone();
        comprimir.connect_clicked(move |_| e.comprimir());
        let e = self.clone();
        i.extraer.connect_clicked(move |_| e.extraer());
        normales.append(&comprimir);
        normales.append(&i.extraer);

        let hueco = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        hueco.set_hexpand(true);
        normales.append(&hueco);
        let terminal = iconos::boton("terminal", "Abrir terminal aquí");
        let e = self.clone();
        terminal.connect_clicked(move |_| sistema::terminal_en(&e.carpeta()));
        let info = iconos::boton("info", "Propiedades (Alt+Intro)");
        let e = self.clone();
        info.connect_clicked(move |_| e.propiedades());
        normales.append(&terminal);
        normales.append(&info);
        normales.set_hexpand(true);

        i.con_seleccion.replace(vec![cortar, copiar, eliminar, comprimir]);

        // En la papelera
        let papelera = &i.comandos_papelera;
        papelera.set_hexpand(true);
        let e = self.clone();
        i.restaurar.connect_clicked(move |_| e.restaurar());
        let e = self.clone();
        i.borrar_papelera.connect_clicked(move |_| e.eliminar_para_siempre());
        let e = self.clone();
        i.vaciar.connect_clicked(move |_| e.vaciar_papelera());
        papelera.append(&i.restaurar);
        papelera.append(&i.borrar_papelera);
        papelera.append(&separador());
        papelera.append(&i.vaciar);
    }

    fn montar_lateral(&self) {
        let i = &self.i;
        let mut filas = Vec::new();
        let seccion = |texto: &str| {
            let etiqueta = gtk::Label::new(Some(texto));
            etiqueta.add_css_class("lateral-seccion");
            etiqueta.set_xalign(0.0);
            let fila = gtk::ListBoxRow::builder()
                .child(&etiqueta)
                .activatable(false)
                .selectable(false)
                .build();
            fila.add_css_class("lateral-titulo");
            fila
        };
        let lugar = |l: &lugares::Lugar| {
            let caja = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            caja.append(&iconos::imagen(l.icono, 16));
            let etiqueta = gtk::Label::new(Some(&l.nombre));
            etiqueta.set_ellipsize(gtk::pango::EllipsizeMode::End);
            caja.append(&etiqueta);
            gtk::ListBoxRow::builder().child(&caja).build()
        };
        for l in lugares::favoritos() {
            let fila = lugar(&l);
            i.lateral.append(&fila);
            filas.push((fila, l.destino));
        }
        let fila = lugar(&lugares::Lugar {
            nombre: "Papelera".into(),
            icono: "eliminar",
            destino: Ubicacion::Papelera,
        });
        i.lateral.append(&fila);
        filas.push((fila, Ubicacion::Papelera));
        i.lateral.append(&seccion("Este equipo"));
        for l in lugares::dispositivos() {
            let fila = lugar(&l);
            i.lateral.append(&fila);
            filas.push((fila, l.destino));
        }
        // Soltar archivos sobre un sitio del lateral los mueve allí
        for (fila, destino) in &filas {
            if let Ubicacion::Carpeta(carpeta) = destino {
                self.soltar_en(fila, Some(carpeta.clone()));
            }
        }
        i.filas_lugares.replace(filas);
    }

    /// La fábrica de iconos: cómo se pinta cada archivo en la vista de iconos.
    fn montar_fabrica_rejilla(&self) {
        let tamano = self.i.ajustes.get().tamano;
        let fabrica = gtk::SignalListItemFactory::new();
        let e = self.clone();
        fabrica.connect_setup(move |_, objeto| {
            let Some(item) = objeto.downcast_ref::<gtk::ListItem>() else { return };
            let ficha = gtk::Box::new(gtk::Orientation::Vertical, 6);
            ficha.add_css_class("archivo-ficha");
            ficha.set_size_request(tamano.ancho(), -1);
            let imagen = gtk::Image::new();
            imagen.set_pixel_size(tamano.icono());
            let etiqueta = gtk::Label::builder()
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .lines(2)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .justify(gtk::Justification::Center)
                .max_width_chars(12)
                .build();
            ficha.append(&imagen);
            ficha.append(&etiqueta);
            e.arrastrar_desde(&ficha);
            e.soltar_en(&ficha, None);
            item.set_child(Some(&ficha));
        });
        fabrica.connect_bind(move |_, objeto| {
            let Some(item) = objeto.downcast_ref::<gtk::ListItem>() else { return };
            let (Some(ficha), Some(info)) = (item.child().and_downcast::<gtk::Box>(), item.item().and_then(|o| info(&o)))
            else {
                return;
            };
            let Some(ruta) = ruta_de(&info) else { return };
            let (Some(imagen), Some(etiqueta)) = (
                ficha.first_child().and_downcast::<gtk::Image>(),
                ficha.last_child().and_downcast::<gtk::Label>(),
            ) else {
                return;
            };
            let texto_ruta = ruta.to_string_lossy().to_string();
            ficha.set_widget_name(&texto_ruta);
            marcar(&ficha, "es-carpeta", es_carpeta(&info));
            marcar(&ficha, "cortado", portapapeles::cortados().contains(&ruta));
            etiqueta.set_text(&nombre(&info));
            ficha.set_tooltip_text(Some(&format!("{}\n{}", nombre(&info), tipo_legible(&info))));
            let icono = icono_de(&info);
            match icono.gicon() {
                Some(g) => imagen.set_from_gicon(&g),
                None => imagen.set_icon_name(icono.icon_name().as_deref()),
            }
            // Las fotos, en miniatura
            if !es_carpeta(&info) && miniaturas::es_imagen(&ruta) {
                imagen.set_widget_name(&texto_ruta);
                let debil = imagen.downgrade();
                let lado = tamano.icono() * 2;
                miniaturas::pedir(ruta, lado, lado, move |textura| {
                    if let Some(imagen) = debil.upgrade()
                        && imagen.widget_name() == texto_ruta
                    {
                        imagen.set_paintable(Some(&textura));
                    }
                });
            } else {
                imagen.set_widget_name("");
            }
        });
        self.i.rejilla.set_factory(Some(&fabrica));
    }

    // ───────────── Señales ─────────────

    fn conectar(&self) {
        let i = &self.i;

        let e = self.clone();
        i.atras.connect_clicked(move |_| e.atras());
        let e = self.clone();
        i.adelante.connect_clicked(move |_| e.adelante());
        let e = self.clone();
        i.arriba.connect_clicked(move |_| e.subir());
        let e = self.clone();
        i.boton_iconos.connect_clicked(move |_| e.cambiar_vista(Vista::Iconos, None));
        let e = self.clone();
        i.boton_lista.connect_clicked(move |_| e.cambiar_vista(Vista::Lista, None));

        // Abrir con doble clic o Intro
        let e = self.clone();
        i.rejilla.connect_activate(move |_, posicion| e.abrir_posicion(posicion));
        let e = self.clone();
        i.columnas.connect_activate(move |_, posicion| e.abrir_posicion(posicion));

        // Click derecho y clic en un hueco (quita la selección)
        for vista in [i.rejilla.clone().upcast::<gtk::Widget>(), i.columnas.clone().upcast()] {
            let derecho = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
            derecho.set_propagation_phase(gtk::PropagationPhase::Capture);
            let e = self.clone();
            let w = vista.clone();
            derecho.connect_pressed(move |gesto, _, x, y| {
                gesto.set_state(gtk::EventSequenceState::Claimed);
                e.click_derecho(&w, x, y);
            });
            vista.add_controller(derecho);

            let izquierdo = gtk::GestureClick::builder().button(gdk::BUTTON_PRIMARY).build();
            let e = self.clone();
            let w = vista.clone();
            izquierdo.connect_released(move |gesto, _, x, y| {
                let estado = gesto.current_event_state();
                let con_teclas = estado.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK);
                if !con_teclas && e.ruta_en(&w, x, y).is_none() {
                    e.i.seleccion.unselect_all();
                }
            });
            vista.add_controller(izquierdo);
        }

        // La selección cambia: barra de estado y botones
        let e = self.clone();
        i.seleccion.connect_selection_changed(move |_, _, _| e.pintar_estado());
        let e = self.clone();
        i.ordenada.connect_items_changed(move |_, _, _, _| {
            e.pintar_estado();
            e.seleccionar_pendiente();
        });
        let e = self.clone();
        i.lista.connect_loading_notify(move |_| e.pintar_estado());

        // Lateral
        let e = self.clone();
        i.lateral.connect_row_activated(move |_, fila| {
            let destino = e.i.filas_lugares.borrow().iter().find(|(f, _)| f == fila).map(|(_, d)| d.clone());
            if let Some(destino) = destino {
                e.ir(destino, true);
            }
        });

        // Buscador
        let e = self.clone();
        i.buscador.connect_search_changed(move |buscador| {
            e.i.busqueda.replace(buscador.text().trim().to_string());
            e.i.filtro.changed(gtk::FilterChange::Different);
            e.pintar_estado();
        });
        let e = self.clone();
        i.buscador.connect_stop_search(move |buscador| {
            buscador.set_text("");
            e.foco_en_vista();
        });
        let e = self.clone();
        i.buscador.connect_activate(move |_| e.foco_en_vista());

        // Ruta: clic en un hueco para escribirla; Intro para ir; Esc para volver
        let clic_ruta = gtk::GestureClick::new();
        let e = self.clone();
        clic_ruta.connect_released(move |_, _, x, y| {
            let migas = &e.i.migas_desplazable;
            let tocado = migas.pick(x, y, gtk::PickFlags::DEFAULT);
            let en_boton = tocado.map(|w| w.ancestor(gtk::Button::static_type()).is_some()).unwrap_or(false);
            if !en_boton {
                e.editar_ruta();
            }
        });
        i.migas_desplazable.add_controller(clic_ruta);
        let e = self.clone();
        i.ruta_entrada.connect_activate(move |entrada| e.ir_a_texto(&entrada.text()));
        let teclas_ruta = gtk::EventControllerKey::new();
        let e = self.clone();
        teclas_ruta.connect_key_pressed(move |_, tecla, _, _| {
            if tecla == gdk::Key::Escape {
                e.dejar_de_editar_ruta();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        i.ruta_entrada.add_controller(teclas_ruta);
        let foco_ruta = gtk::EventControllerFocus::new();
        let e = self.clone();
        foco_ruta.connect_leave(move |_| e.dejar_de_editar_ruta());
        i.ruta_entrada.add_controller(foco_ruta);

        // Teclado de la ventana
        let teclas = gtk::EventControllerKey::new();
        let e = self.clone();
        teclas.connect_key_pressed(move |_, tecla, _, estado| e.tecla(tecla, estado));
        i.ventana.add_controller(teclas);

        // Lo cortado se ve más tenue
        let e = self.clone();
        portapapeles::al_cambiar(move || {
            e.pintar_cortados();
            e.pintar_estado();
        });
    }

    // ───────────── Navegación ─────────────

    fn carpeta(&self) -> PathBuf {
        match &*self.i.ubicacion.borrow() {
            Ubicacion::Carpeta(ruta) => ruta.clone(),
            Ubicacion::Papelera => papelera::archivos(),
        }
    }

    fn en_papelera(&self) -> bool {
        *self.i.ubicacion.borrow() == Ubicacion::Papelera
    }

    pub fn ir(&self, destino: Ubicacion, recordar: bool) {
        let carpeta = match &destino {
            Ubicacion::Carpeta(ruta) => ruta.clone(),
            Ubicacion::Papelera => papelera::archivos(),
        };
        if !carpeta.is_dir() {
            self.error(&format!("No se encuentra «{}».", carpeta.display()));
            return;
        }
        if recordar {
            let mut historial = self.i.historial.borrow_mut();
            let posicion = self.i.posicion.get();
            let largo = historial.len();
            historial.truncate((posicion + 1).min(largo));
            if historial.last() != Some(&destino) {
                historial.push(destino.clone());
            }
            self.i.posicion.set(historial.len() - 1);
        }
        self.i.ubicacion.replace(destino);
        self.i.buscador.set_text("");
        self.i.busqueda.replace(String::new());
        self.i.seleccion.unselect_all();
        self.i.lista.set_file(Some(&gio::File::for_path(&carpeta)));
        self.i.filtro.changed(gtk::FilterChange::Different);
        self.pintar_ubicacion();
        self.foco_en_vista();
    }

    fn atras(&self) {
        let posicion = self.i.posicion.get();
        if posicion > 0 {
            let destino = self.i.historial.borrow()[posicion - 1].clone();
            self.i.posicion.set(posicion - 1);
            self.ir(destino, false);
        }
    }

    fn adelante(&self) {
        let posicion = self.i.posicion.get();
        let destino = self.i.historial.borrow().get(posicion + 1).cloned();
        if let Some(destino) = destino {
            self.i.posicion.set(posicion + 1);
            self.ir(destino, false);
        }
    }

    fn subir(&self) {
        if self.en_papelera() {
            self.ir(Ubicacion::Carpeta(sistema::casa()), true);
            return;
        }
        let actual = self.carpeta();
        if let Some(padre) = actual.parent() {
            let padre = padre.to_path_buf();
            self.ir(Ubicacion::Carpeta(padre), true);
            // Como en Windows: queda seleccionada la carpeta de la que venías
            self.seleccionar_cuando_aparezca(vec![actual], false);
        }
    }

    fn actualizar(&self) {
        // Volver a pedir la carpeta la relee entera
        let carpeta = gio::File::for_path(self.carpeta());
        self.i.lista.set_file(None::<&gio::File>);
        self.i.lista.set_file(Some(&carpeta));
    }

    fn pintar_ubicacion(&self) {
        let i = &self.i;
        let papelera = self.en_papelera();
        let carpeta = self.carpeta();
        let nombre = if papelera { "Papelera".to_string() } else { lugares::nombre_de(&carpeta) };
        i.ventana.set_title(Some(&format!("{nombre} — Archivos")));
        i.buscador.set_placeholder_text(Some(&format!("Buscar en {nombre}")));
        i.atras.set_sensitive(i.posicion.get() > 0);
        i.adelante.set_sensitive(i.posicion.get() + 1 < i.historial.borrow().len());
        i.arriba.set_sensitive(papelera || carpeta.parent().is_some());
        i.comandos_normales.set_visible(!papelera);
        i.comandos_papelera.set_visible(papelera);

        // El sitio del lateral, marcado
        let ubicacion = i.ubicacion.borrow().clone();
        let fila = i.filas_lugares.borrow().iter().find(|(_, d)| *d == ubicacion).map(|(f, _)| f.clone());
        match fila {
            Some(fila) => i.lateral.select_row(Some(&fila)),
            None => i.lateral.unselect_all(),
        }
        self.pintar_migas();
        self.pintar_estado();
    }

    /// La ruta como botones: Inicio › Documentos › Fotos.
    fn pintar_migas(&self) {
        let migas = &self.i.migas;
        while let Some(hijo) = migas.first_child() {
            migas.remove(&hijo);
        }
        let mut trozos: Vec<(Option<&str>, String, Ubicacion)> = Vec::new();
        if self.en_papelera() {
            trozos.push((Some("eliminar"), "Papelera".into(), Ubicacion::Papelera));
        } else {
            let carpeta = self.carpeta();
            let casa = sistema::casa();
            let (raiz, nombre, icono) = if carpeta.starts_with(&casa) {
                (casa.clone(), "Inicio", "inicio")
            } else {
                (PathBuf::from("/"), "Sistema", "disco")
            };
            trozos.push((Some(icono), nombre.into(), Ubicacion::Carpeta(raiz.clone())));
            let mut acumulada = raiz.clone();
            if let Ok(resto) = carpeta.strip_prefix(&raiz) {
                for parte in resto.components() {
                    acumulada.push(parte);
                    trozos.push((
                        None,
                        parte.as_os_str().to_string_lossy().to_string(),
                        Ubicacion::Carpeta(acumulada.clone()),
                    ));
                }
            }
        }
        let total = trozos.len();
        for (indice, (icono, texto, destino)) in trozos.into_iter().enumerate() {
            if indice > 0 {
                let flecha = gtk::Label::new(Some("›"));
                flecha.add_css_class("miga-separador");
                migas.append(&flecha);
            }
            let caja = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            if let Some(icono) = icono {
                caja.append(&iconos::imagen(icono, 16));
            }
            caja.append(&gtk::Label::new(Some(&texto)));
            let boton = gtk::Button::builder().child(&caja).focusable(false).build();
            boton.add_css_class("miga");
            if indice + 1 == total {
                boton.add_css_class("actual");
            }
            if let Ubicacion::Carpeta(carpeta) = &destino {
                self.soltar_en(&boton, Some(carpeta.clone()));
            }
            let e = self.clone();
            boton.connect_clicked(move |_| e.ir(destino.clone(), true));
            migas.append(&boton);
        }
        // Que se vea el final de la ruta si no cabe
        let ajuste = self.i.migas_desplazable.hadjustment();
        glib::idle_add_local_once(move || ajuste.set_value(ajuste.upper()));
    }

    fn editar_ruta(&self) {
        let texto = if self.en_papelera() {
            String::new()
        } else {
            self.carpeta().to_string_lossy().to_string()
        };
        self.i.ruta_entrada.set_text(&texto);
        self.i.ruta_pila.set_visible_child_name("entrada");
        self.i.ruta_entrada.grab_focus();
        self.i.ruta_entrada.select_region(0, -1);
    }

    fn dejar_de_editar_ruta(&self) {
        if self.i.ruta_pila.visible_child_name().as_deref() == Some("entrada") {
            self.i.ruta_pila.set_visible_child_name("migas");
            self.i.ruta_entrada.remove_css_class("error");
        }
    }

    /// Lo escrito en la ruta: una carpeta (va), un archivo (va a su carpeta y lo marca)
    /// o "~/algo" (tu carpeta personal).
    fn ir_a_texto(&self, texto: &str) {
        let texto = texto.trim();
        let ruta = if let Some(resto) = texto.strip_prefix('~') {
            sistema::casa().join(resto.trim_start_matches('/'))
        } else if texto.is_empty() {
            sistema::casa()
        } else {
            PathBuf::from(texto)
        };
        if ruta.is_dir() {
            self.dejar_de_editar_ruta();
            self.ir(Ubicacion::Carpeta(ruta), true);
        } else if ruta.exists()
            && let Some(padre) = ruta.parent()
        {
            self.dejar_de_editar_ruta();
            self.ir(Ubicacion::Carpeta(padre.to_path_buf()), true);
            self.seleccionar_cuando_aparezca(vec![ruta], false);
        } else {
            self.i.ruta_entrada.add_css_class("error");
            self.avisar(&format!("No existe «{texto}»"));
        }
    }

    // ───────────── Vista y selección ─────────────

    fn cambiar_vista(&self, vista: Vista, tamano: Option<Tamano>) {
        let mut ajustes = self.i.ajustes.get();
        let tamano_cambia = tamano.is_some_and(|t| t != ajustes.tamano);
        ajustes.vista = vista;
        if let Some(tamano) = tamano {
            ajustes.tamano = tamano;
        }
        self.i.ajustes.set(ajustes);
        ajustes.guardar();
        if tamano_cambia {
            self.montar_fabrica_rejilla();
        }
        self.poner_vista(vista);
    }

    fn poner_vista(&self, vista: Vista) {
        let i = &self.i;
        i.pila.set_visible_child_name(match vista {
            Vista::Iconos => "iconos",
            Vista::Lista => "lista",
        });
        marcar(&i.boton_iconos, "activo", vista == Vista::Iconos);
        marcar(&i.boton_lista, "activo", vista == Vista::Lista);
    }

    fn foco_en_vista(&self) {
        match self.i.ajustes.get().vista {
            Vista::Iconos => self.i.rejilla.grab_focus(),
            Vista::Lista => self.i.columnas.grab_focus(),
        };
    }

    fn info_en(&self, posicion: u32) -> Option<gio::FileInfo> {
        self.i.ordenada.item(posicion).and_then(|o| info(&o))
    }

    /// Lo seleccionado, en el orden en que se ve.
    fn seleccionados(&self) -> Vec<PathBuf> {
        let bits = self.i.seleccion.selection();
        (0..bits.size() as u32)
            .filter_map(|n| self.info_en(bits.nth(n)))
            .filter_map(|info| ruta_de(&info))
            .collect()
    }

    fn infos_seleccionadas(&self) -> Vec<gio::FileInfo> {
        let bits = self.i.seleccion.selection();
        (0..bits.size() as u32).filter_map(|n| self.info_en(bits.nth(n))).collect()
    }

    fn posicion_de(&self, ruta: &Path) -> Option<u32> {
        (0..self.i.ordenada.n_items())
            .find(|&p| self.info_en(p).and_then(|i| ruta_de(&i)).as_deref() == Some(ruta))
    }

    /// Selecciona estas rutas (las que estén) y lleva la vista hasta la primera.
    fn seleccionar_rutas(&self, rutas: &[PathBuf]) -> usize {
        let posiciones: Vec<u32> = rutas.iter().filter_map(|r| self.posicion_de(r)).collect();
        if posiciones.is_empty() {
            return 0;
        }
        self.i.seleccion.unselect_all();
        for &p in &posiciones {
            self.i.seleccion.select_item(p, false);
        }
        let primera = posiciones[0];
        match self.i.ajustes.get().vista {
            Vista::Iconos => self.i.rejilla.scroll_to(primera, gtk::ListScrollFlags::FOCUS, None),
            Vista::Lista => self.i.columnas.scroll_to(primera, None, gtk::ListScrollFlags::FOCUS, None),
        }
        posiciones.len()
    }

    /// Lo recién creado o pegado aparece en la carpeta un instante después:
    /// en cuanto esté, se selecciona (y, si se pide, se abre "Cambiar nombre").
    pub fn seleccionar_cuando_aparezca(&self, rutas: Vec<PathBuf>, renombrar: bool) {
        self.i.pendiente.replace(Some((rutas, renombrar)));
        self.seleccionar_pendiente();
        // Si no aparece en un rato, se olvida
        let e = self.clone();
        glib::timeout_add_local_once(Duration::from_secs(4), move || {
            e.i.pendiente.replace(None);
        });
    }

    fn seleccionar_pendiente(&self) {
        let Some((rutas, renombrar)) = self.i.pendiente.borrow().clone() else { return };
        if rutas.iter().all(|r| self.posicion_de(r).is_some()) {
            self.i.pendiente.replace(None);
            self.seleccionar_rutas(&rutas);
            if renombrar {
                self.renombrar();
            }
        }
    }

    /// La ruta del archivo que hay en (x, y) de una vista, si lo hay.
    fn ruta_en(&self, vista: &gtk::Widget, x: f64, y: f64) -> Option<PathBuf> {
        let mut tocado = vista.pick(x, y, gtk::PickFlags::DEFAULT);
        while let Some(w) = tocado {
            if w.has_css_class("archivo-ficha") || w.has_css_class("archivo-celda") {
                let nombre = w.widget_name();
                return (!nombre.is_empty()).then(|| PathBuf::from(nombre.as_str()));
            }
            if &w == vista {
                return None;
            }
            tocado = w.parent();
        }
        None
    }

    fn abrir_posicion(&self, posicion: u32) {
        let Some(info) = self.info_en(posicion) else { return };
        let Some(ruta) = ruta_de(&info) else { return };
        self.abrir(&ruta, es_carpeta(&info));
    }

    fn abrir(&self, ruta: &Path, carpeta: bool) {
        if self.en_papelera() {
            self.error("Para abrir algo de la papelera, primero restáuralo.");
        } else if carpeta {
            self.ir(Ubicacion::Carpeta(ruta.to_path_buf()), true);
        } else {
            sistema::abrir(ruta);
        }
    }

    fn abrir_seleccion(&self) {
        let infos = self.infos_seleccionadas();
        // Una sola carpeta: se entra en ella. Varias cosas: cada una con su app.
        if let [una] = infos.as_slice() {
            if let Some(ruta) = ruta_de(una) {
                self.abrir(&ruta, es_carpeta(una));
            }
            return;
        }
        for info in infos {
            if let Some(ruta) = ruta_de(&info) {
                if es_carpeta(&info) {
                    Explorador::nuevo(&self.i.app, Ubicacion::Carpeta(ruta)).mostrar();
                } else {
                    sistema::abrir(&ruta);
                }
            }
        }
    }

    // ───────────── Estado ─────────────

    fn pintar_estado(&self) {
        let i = &self.i;
        let total = i.ordenada.n_items() as usize;
        let infos = self.infos_seleccionadas();
        let mut texto = formato::elementos(total);
        if !infos.is_empty() {
            let bytes: u64 = infos.iter().filter(|i| !es_carpeta(i)).map(|i| i.size().max(0) as u64).sum();
            let seleccion = if infos.len() == 1 { "1 seleccionado".into() } else { format!("{} seleccionados", infos.len()) };
            texto = if infos.iter().all(es_carpeta) {
                format!("{texto}  ·  {seleccion}")
            } else {
                format!("{texto}  ·  {seleccion} ({})", formato::tamano(bytes))
            };
        }
        i.estado.set_text(&texto);

        // Botones según lo seleccionado
        let hay = !infos.is_empty();
        for boton in i.con_seleccion.borrow().iter() {
            boton.set_sensitive(hay);
        }
        i.renombrar.set_sensitive(infos.len() == 1);
        let un_comprimido = match infos.as_slice() {
            [una] => !es_carpeta(una) && ruta_de(una).map(|r| comprimir::es_comprimido(&r)).unwrap_or(false),
            _ => false,
        };
        i.extraer.set_sensitive(un_comprimido);
        i.pegar.set_sensitive(portapapeles::hay_archivos());
        i.restaurar.set_sensitive(hay);
        i.borrar_papelera.set_sensitive(hay);
        i.vaciar.set_sensitive(total > 0);

        // Carpeta vacía, sin resultados o sin permiso
        let cargando = i.lista.is_loading();
        let mensaje = if let Some(error) = i.lista.error() {
            Some(if error.matches(gio::IOErrorEnum::PermissionDenied) {
                "No tienes permiso para ver esta carpeta.".to_string()
            } else {
                format!("No se puede abrir esta carpeta: {}", error.message())
            })
        } else if total == 0 && !cargando {
            let busqueda = i.busqueda.borrow();
            Some(if !busqueda.is_empty() {
                format!("No hay nada que se llame «{busqueda}» aquí.")
            } else if self.en_papelera() {
                "La papelera está vacía.".into()
            } else {
                "Esta carpeta está vacía.".into()
            })
        } else {
            None
        };
        i.vacia.set_visible(mensaje.is_some());
        if let Some(mensaje) = mensaje {
            i.vacia.set_text(&mensaje);
        }
    }

    fn pintar_cortados(&self) {
        let cortados = portapapeles::cortados();
        recorrer(self.i.rejilla.upcast_ref(), &mut |w| {
            if w.has_css_class("archivo-ficha") {
                let ruta = PathBuf::from(w.widget_name().as_str());
                marcar(w, "cortado", cortados.contains(&ruta));
            }
        });
    }

    /// Un mensaje corto en la barra de estado durante unos segundos.
    fn avisar(&self, texto: &str) {
        let i = &self.i;
        if i.trabajos.get() > 0 {
            return;
        }
        i.trabajo.set_text(texto);
        if let Some(reloj) = i.aviso_reloj.take() {
            reloj.remove();
        }
        let e = self.clone();
        let reloj = glib::timeout_add_local_once(Duration::from_secs(3), move || {
            e.i.aviso_reloj.take();
            if e.i.trabajos.get() == 0 {
                e.i.trabajo.set_text("");
            }
        });
        i.aviso_reloj.replace(Some(reloj));
    }

    fn error(&self, texto: &str) {
        let etiqueta = gtk::Label::new(Some(texto));
        etiqueta.set_wrap(true);
        etiqueta.set_xalign(0.0);
        etiqueta.add_css_class("kaze-dialogo-texto");
        self.i.dialogos.informar("Algo no ha salido bien", &etiqueta);
    }

    /// Hace un trabajo largo (copiar, comprimir…) en otro hilo, con el aviso en la barra de estado.
    fn en_segundo_plano<T: Send + 'static>(
        &self,
        texto: &str,
        trabajo: impl FnOnce() -> T + Send + 'static,
        al_terminar: impl FnOnce(&Explorador, T) + 'static,
    ) {
        let i = &self.i;
        i.trabajos.set(i.trabajos.get() + 1);
        if let Some(reloj) = i.aviso_reloj.take() {
            reloj.remove();
        }
        i.trabajo.set_text(texto);
        i.girando.set_visible(true);
        i.girando.start();
        let (emisor, receptor) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = emisor.send_blocking(trabajo());
        });
        let e = self.clone();
        glib::spawn_future_local(async move {
            let Ok(resultado) = receptor.recv().await else { return };
            let quedan = e.i.trabajos.get().saturating_sub(1);
            e.i.trabajos.set(quedan);
            if quedan == 0 {
                e.i.girando.stop();
                e.i.girando.set_visible(false);
                e.i.trabajo.set_text("");
            }
            al_terminar(&e, resultado);
        });
    }

    // ───────────── Acciones ─────────────

    fn nueva_carpeta(&self) {
        match archivos::nueva_carpeta(&self.carpeta()) {
            Ok(ruta) => self.seleccionar_cuando_aparezca(vec![ruta], true),
            Err(error) => self.error(&format!("No se pudo crear la carpeta: {error}")),
        }
    }

    fn nuevo_documento(&self) {
        match archivos::nuevo_documento(&self.carpeta()) {
            Ok(ruta) => self.seleccionar_cuando_aparezca(vec![ruta], true),
            Err(error) => self.error(&format!("No se pudo crear el documento: {error}")),
        }
    }

    fn renombrar(&self) {
        let Ok([ruta]) = <[PathBuf; 1]>::try_from(self.seleccionados()) else { return };
        if self.en_papelera() {
            return;
        }
        let nombre = ruta.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        // Se marca el nombre sin la extensión, como en Windows
        let hasta = match nombre.rfind('.') {
            Some(punto) if punto > 0 && !ruta.is_dir() => nombre[..punto].chars().count() as i32,
            _ => -1,
        };
        let e = self.clone();
        self.i
            .dialogos
            .pedir_texto("Cambiar nombre", &nombre, hasta, "Cambiar nombre", move |nuevo| {
                let nueva = archivos::renombrar(&ruta, nuevo)?;
                e.seleccionar_cuando_aparezca(vec![nueva], false);
                Ok(())
            });
    }

    fn eliminar(&self) {
        let rutas = self.seleccionados();
        if rutas.is_empty() {
            return;
        }
        if self.en_papelera() {
            self.eliminar_para_siempre();
            return;
        }
        match archivos::a_la_papelera(&rutas) {
            Ok(()) => self.avisar(&if rutas.len() == 1 {
                "Enviado a la papelera".to_string()
            } else {
                format!("{} elementos enviados a la papelera", rutas.len())
            }),
            Err(error) => self.error(&error),
        }
    }

    fn eliminar_para_siempre(&self) {
        let rutas = self.seleccionados();
        if rutas.is_empty() {
            return;
        }
        let que = match rutas.as_slice() {
            [una] => format!("«{}»", una.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()),
            varias => formato::elementos(varias.len()),
        };
        let e = self.clone();
        let en_papelera = self.en_papelera();
        self.i.dialogos.confirmar(
            "¿Eliminar para siempre?",
            &format!("Se eliminará {que} y no se podrá recuperar."),
            "Eliminar",
            true,
            move || {
                let rutas = rutas.clone();
                e.en_segundo_plano(
                    "Eliminando…",
                    move || {
                        if en_papelera {
                            papelera::eliminar(&rutas)
                        } else {
                            rutas.iter().try_for_each(|r| papelera::borrar(r))
                        }
                    },
                    |e, resultado| {
                        if let Err(error) = resultado {
                            e.error(&error);
                        }
                    },
                );
            },
        );
    }

    fn restaurar(&self) {
        let rutas = self.seleccionados();
        if rutas.is_empty() {
            return;
        }
        match papelera::restaurar(&rutas) {
            Ok(restaurados) => self.avisar(&if restaurados.len() == 1 {
                "Restaurado a su sitio".to_string()
            } else {
                format!("{} elementos restaurados", restaurados.len())
            }),
            Err(error) => self.error(&error),
        }
    }

    fn vaciar_papelera(&self) {
        let e = self.clone();
        self.i.dialogos.confirmar(
            "¿Vaciar la papelera?",
            "Todo lo que hay en la papelera se eliminará para siempre.",
            "Vaciar papelera",
            true,
            move || {
                e.en_segundo_plano("Vaciando la papelera…", papelera::vaciar, |e, resultado| {
                    if let Err(error) = resultado {
                        e.error(&error);
                    }
                });
            },
        );
    }

    fn copiar(&self, cortar: bool) {
        let rutas = self.seleccionados();
        if rutas.is_empty() || self.en_papelera() {
            return;
        }
        portapapeles::poner(&rutas, cortar);
        self.pintar_cortados();
        self.avisar(&match (cortar, rutas.len()) {
            (true, 1) => "Cortado: pégalo donde quieras".to_string(),
            (true, n) => format!("{n} elementos cortados"),
            (false, 1) => "Copiado".to_string(),
            (false, n) => format!("{n} elementos copiados"),
        });
    }

    /// Pega lo copiado. `en`: dentro de qué carpeta (si no, en la actual).
    fn pegar(&self, en: Option<PathBuf>) {
        if self.en_papelera() {
            return;
        }
        let destino = en.unwrap_or_else(|| self.carpeta());
        let e = self.clone();
        glib::spawn_future_local(async move {
            let Some((rutas, cortar)) = portapapeles::leer().await else { return };
            if cortar {
                portapapeles::vaciar();
            }
            e.mover_o_copiar(rutas, destino, cortar);
        });
    }

    fn mover_o_copiar(&self, rutas: Vec<PathBuf>, destino: PathBuf, mover: bool) {
        let texto = match (mover, rutas.len()) {
            (true, 1) => "Moviendo…".to_string(),
            (true, n) => format!("Moviendo {n} elementos…"),
            (false, 1) => "Copiando…".to_string(),
            (false, n) => format!("Copiando {n} elementos…"),
        };
        let aqui = destino == self.carpeta();
        self.en_segundo_plano(
            &texto,
            move || archivos::pegar(&rutas, &destino, mover),
            move |e, resultado| match resultado {
                Ok(pegados) if aqui => e.seleccionar_cuando_aparezca(pegados, false),
                Ok(_) => {}
                Err(error) => e.error(&error),
            },
        );
    }

    fn comprimir(&self) {
        let rutas = self.seleccionados();
        if rutas.is_empty() {
            return;
        }
        let carpeta = self.carpeta();
        self.en_segundo_plano(
            "Comprimiendo…",
            move || comprimir::comprimir(&rutas, &carpeta),
            |e, resultado| match resultado {
                Ok(zip) => e.seleccionar_cuando_aparezca(vec![zip], false),
                Err(error) => e.error(&error),
            },
        );
    }

    fn extraer(&self) {
        let Ok([archivo]) = <[PathBuf; 1]>::try_from(self.seleccionados()) else { return };
        if !comprimir::es_comprimido(&archivo) {
            return;
        }
        self.en_segundo_plano(
            "Extrayendo…",
            move || comprimir::extraer(&archivo),
            |e, resultado| match resultado {
                Ok(carpeta) => e.seleccionar_cuando_aparezca(vec![carpeta], false),
                Err(error) => e.error(&error),
            },
        );
    }

    fn propiedades(&self) {
        let mut rutas = self.seleccionados();
        if rutas.is_empty() {
            // Sin nada seleccionado: las de la carpeta en la que estás
            rutas = vec![self.carpeta()];
        }
        let contenido = propiedades::contenido(&rutas);
        self.i.dialogos.informar("Propiedades", &contenido);
    }

    fn copiar_ruta(&self) {
        let texto = self
            .seleccionados()
            .iter()
            .map(|r| r.to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        if let Some(pantalla) = gdk::Display::default() {
            pantalla.clipboard().set_text(&texto);
            self.avisar("Ruta copiada");
        }
    }

    fn mostrar_ocultos(&self, mostrar: bool) {
        let mut ajustes = self.i.ajustes.get();
        ajustes.ocultos = mostrar;
        self.i.ajustes.set(ajustes);
        ajustes.guardar();
        self.i.ocultos.set(mostrar);
        self.i.filtro.changed(gtk::FilterChange::Different);
    }

    // ───────────── Menús ─────────────

    fn click_derecho(&self, vista: &gtk::Widget, x: f64, y: f64) {
        let entradas = match self.ruta_en(vista, x, y) {
            Some(ruta) => {
                if let Some(posicion) = self.posicion_de(&ruta)
                    && !self.i.seleccion.is_selected(posicion)
                {
                    self.i.seleccion.select_item(posicion, true);
                }
                self.entradas_seleccion()
            }
            None => {
                self.i.seleccion.unselect_all();
                self.entradas_carpeta()
            }
        };
        self.i.menu.mostrar_en(vista, x, y, entradas);
    }

    fn entradas_seleccion(&self) -> Vec<Entrada> {
        let e = self.clone();
        let accion = |texto: &str, icono: &'static str, f: fn(&Explorador)| {
            let e = e.clone();
            Entrada::accion(texto, Some(icono), move || f(&e))
        };
        let infos = self.infos_seleccionadas();
        let uno = infos.len() == 1;
        if self.en_papelera() {
            return vec![
                accion("Restaurar", "restaurar", Explorador::restaurar),
                accion("Eliminar para siempre", "eliminar", Explorador::eliminar_para_siempre).atajo("Supr"),
                Entrada::Separador,
                accion("Propiedades", "info", Explorador::propiedades).atajo("Alt+Intro"),
            ];
        }
        let una_carpeta = uno && infos.first().map(es_carpeta).unwrap_or(false);
        let un_comprimido = uno
            && infos
                .first()
                .and_then(ruta_de)
                .map(|r| comprimir::es_comprimido(&r))
                .unwrap_or(false);
        let mut entradas = vec![accion("Abrir", "abrir", Explorador::abrir_seleccion).atajo("Intro")];
        if una_carpeta {
            let ruta = infos.first().and_then(ruta_de);
            let app = self.i.app.clone();
            entradas.push(Entrada::accion("Abrir en una ventana nueva", Some("abrir"), move || {
                if let Some(ruta) = &ruta {
                    Explorador::nuevo(&app, Ubicacion::Carpeta(ruta.clone())).mostrar();
                }
            }));
        }
        entradas.extend([
            Entrada::Separador,
            accion("Cortar", "cortar", |e| e.copiar(true)).atajo("Ctrl+X"),
            accion("Copiar", "copiar", |e| e.copiar(false)).atajo("Ctrl+C"),
        ]);
        if una_carpeta && portapapeles::hay_archivos() {
            let destino = infos.first().and_then(ruta_de);
            let e = self.clone();
            entradas.push(
                Entrada::accion("Pegar dentro", Some("pegar"), move || e.pegar(destino.clone())),
            );
        }
        entradas.extend([
            Entrada::Separador,
            accion("Cambiar nombre", "renombrar", Explorador::renombrar).atajo("F2").desactivada_si(!uno),
            accion("Eliminar", "eliminar", Explorador::eliminar).atajo("Supr"),
            Entrada::Separador,
            accion("Comprimir en ZIP", "comprimir", Explorador::comprimir),
        ]);
        if un_comprimido {
            entradas.push(accion("Extraer aquí", "extraer", Explorador::extraer));
        }
        entradas.extend([
            Entrada::Separador,
            accion("Copiar ruta", "copiar_ruta", Explorador::copiar_ruta),
            accion("Propiedades", "info", Explorador::propiedades).atajo("Alt+Intro"),
        ]);
        entradas
    }

    fn entradas_carpeta(&self) -> Vec<Entrada> {
        let e = self.clone();
        let accion = |texto: &str, icono: &'static str, f: fn(&Explorador)| {
            let e = e.clone();
            Entrada::accion(texto, Some(icono), move || f(&e))
        };
        if self.en_papelera() {
            return vec![
                accion("Vaciar papelera", "eliminar", Explorador::vaciar_papelera)
                    .desactivada_si(self.i.ordenada.n_items() == 0),
                Entrada::Separador,
                accion("Actualizar", "actualizar", Explorador::actualizar).atajo("F5"),
            ];
        }
        let carpeta = self.carpeta();
        vec![
            Entrada::submenu("Ver", Some("ver"), self.entradas_ver()),
            Entrada::submenu("Ordenar por", Some("ordenar"), self.entradas_ordenar()),
            accion("Actualizar", "actualizar", Explorador::actualizar).atajo("F5"),
            Entrada::Separador,
            accion("Pegar", "pegar", |e| e.pegar(None))
                .atajo("Ctrl+V")
                .desactivada_si(!portapapeles::hay_archivos()),
            Entrada::Separador,
            Entrada::submenu(
                "Nuevo",
                Some("nuevo"),
                vec![
                    accion("Carpeta", "carpeta_nueva", Explorador::nueva_carpeta).atajo("Ctrl+Mayús+N"),
                    accion("Documento de texto", "documento", Explorador::nuevo_documento),
                ],
            ),
            Entrada::Separador,
            Entrada::accion("Abrir terminal aquí", Some("terminal"), move || sistema::terminal_en(&carpeta)),
            accion("Propiedades", "info", Explorador::propiedades).atajo("Alt+Intro"),
        ]
    }

    fn entradas_ver(&self) -> Vec<Entrada> {
        let ajustes = self.i.ajustes.get();
        let opcion = |texto: &str, vista: Vista, tamano: Option<Tamano>| {
            let e = self.clone();
            let elegida = ajustes.vista == vista && (vista == Vista::Lista || tamano == Some(ajustes.tamano));
            Entrada::accion(texto, None, move || e.cambiar_vista(vista, tamano)).marcada(Marca::Punto, elegida)
        };
        let e = self.clone();
        vec![
            opcion("Iconos grandes", Vista::Iconos, Some(Tamano::Grandes)),
            opcion("Iconos medianos", Vista::Iconos, Some(Tamano::Medianos)),
            opcion("Iconos pequeños", Vista::Iconos, Some(Tamano::Pequenos)),
            opcion("Lista con detalles", Vista::Lista, None),
            Entrada::Separador,
            Entrada::accion("Mostrar archivos ocultos", None, move || {
                let mostrar = !e.i.ajustes.get().ocultos;
                e.mostrar_ocultos(mostrar);
            })
            .atajo("Ctrl+H")
            .marcada(Marca::Check, ajustes.ocultos),
        ]
    }

    fn entradas_ordenar(&self) -> Vec<Entrada> {
        let i = &self.i;
        let ordenacion = i.columnas.sorter().and_downcast::<gtk::ColumnViewSorter>();
        let actual = ordenacion.as_ref().and_then(|o| o.primary_sort_column());
        let sentido = ordenacion
            .as_ref()
            .map(|o| o.primary_sort_order())
            .unwrap_or(gtk::SortType::Ascending);
        let por = |texto: &str, columna: &gtk::ColumnViewColumn| {
            let e = self.clone();
            let c = columna.clone();
            let elegida = actual.as_ref() == Some(columna);
            Entrada::accion(texto, None, move || e.i.columnas.sort_by_column(Some(&c), sentido))
                .marcada(Marca::Punto, elegida)
        };
        let sentido_entrada = |texto: &str, nuevo: gtk::SortType| {
            let e = self.clone();
            let c = actual.clone();
            Entrada::accion(texto, None, move || e.i.columnas.sort_by_column(c.as_ref(), nuevo))
                .marcada(Marca::Punto, sentido == nuevo)
        };
        vec![
            por("Nombre", &i.col_nombre),
            por("Fecha de modificación", &i.col_fecha),
            por("Tipo", &i.col_tipo),
            por("Tamaño", &i.col_tamano),
            Entrada::Separador,
            sentido_entrada("Ascendente", gtk::SortType::Ascending),
            sentido_entrada("Descendente", gtk::SortType::Descending),
        ]
    }

    // ───────────── Teclado ─────────────

    fn tecla(&self, tecla: gdk::Key, estado: gdk::ModifierType) -> glib::Propagation {
        if self.i.dialogos.abierto() || self.i.menu.abierto() {
            return glib::Propagation::Proceed;
        }
        let ctrl = estado.contains(gdk::ModifierType::CONTROL_MASK);
        let alt = estado.contains(gdk::ModifierType::ALT_MASK);
        let mayus = estado.contains(gdk::ModifierType::SHIFT_MASK);
        let tecla = tecla.to_lower();
        match tecla {
            gdk::Key::Left if alt => self.atras(),
            gdk::Key::Right if alt => self.adelante(),
            gdk::Key::Up if alt => self.subir(),
            gdk::Key::BackSpace => self.atras(),
            gdk::Key::F5 => self.actualizar(),
            gdk::Key::F2 => self.renombrar(),
            gdk::Key::Delete | gdk::Key::KP_Delete if mayus => self.eliminar_para_siempre(),
            gdk::Key::Delete | gdk::Key::KP_Delete => self.eliminar(),
            gdk::Key::Return | gdk::Key::KP_Enter if alt => self.propiedades(),
            gdk::Key::Escape => {
                if self.i.busqueda.borrow().is_empty() {
                    self.i.seleccion.unselect_all();
                } else {
                    self.i.buscador.set_text("");
                }
            }
            gdk::Key::l if ctrl => self.editar_ruta(),
            gdk::Key::d if alt => self.editar_ruta(),
            gdk::Key::f if ctrl => {
                self.i.buscador.grab_focus();
            }
            gdk::Key::F3 => {
                self.i.buscador.grab_focus();
            }
            gdk::Key::a if ctrl => {
                self.i.seleccion.select_all();
            }
            gdk::Key::c if ctrl => self.copiar(false),
            gdk::Key::x if ctrl => self.copiar(true),
            gdk::Key::v if ctrl => self.pegar(None),
            gdk::Key::n if ctrl && mayus => self.nueva_carpeta(),
            gdk::Key::n if ctrl => Explorador::nuevo(&self.i.app, self.i.ubicacion.borrow().clone()).mostrar(),
            gdk::Key::w if ctrl => self.i.ventana.close(),
            gdk::Key::h if ctrl => self.mostrar_ocultos(!self.i.ajustes.get().ocultos),
            gdk::Key::_1 if ctrl => self.cambiar_vista(Vista::Iconos, None),
            gdk::Key::_2 if ctrl => self.cambiar_vista(Vista::Lista, None),
            gdk::Key::Menu => {
                let vista: gtk::Widget = match self.i.ajustes.get().vista {
                    Vista::Iconos => self.i.rejilla.clone().upcast(),
                    Vista::Lista => self.i.columnas.clone().upcast(),
                };
                let entradas = if self.seleccionados().is_empty() {
                    self.entradas_carpeta()
                } else {
                    self.entradas_seleccion()
                };
                self.i.menu.mostrar_en(&vista, 40.0, 40.0, entradas);
            }
            _ => {
                // Escribir una letra salta al primer archivo que empiece por ella (como en Windows)
                if !ctrl
                    && !alt
                    && let Some(letra) = tecla.to_unicode().filter(|c| c.is_alphanumeric())
                {
                    self.saltar_a(letra);
                    return glib::Propagation::Stop;
                }
                return glib::Propagation::Proceed;
            }
        }
        glib::Propagation::Stop
    }

    fn saltar_a(&self, letra: char) {
        let letra = letra.to_lowercase().to_string();
        let total = self.i.ordenada.n_items();
        let desde = {
            let bits = self.i.seleccion.selection();
            if bits.size() > 0 { bits.nth(0) + 1 } else { 0 }
        };
        let encontrada = (0..total).map(|k| (desde + k) % total.max(1)).find(|&p| {
            self.info_en(p)
                .map(|i| nombre(&i).to_lowercase().starts_with(&letra))
                .unwrap_or(false)
        });
        if let Some(p) = encontrada
            && let Some(ruta) = self.info_en(p).and_then(|i| ruta_de(&i))
        {
            self.seleccionar_rutas(&[ruta]);
        }
    }

    // ───────────── Arrastrar y soltar ─────────────

    /// Se pueden arrastrar archivos desde la vista de iconos (a carpetas, al lateral, a otras apps).
    fn arrastrar_desde(&self, ficha: &gtk::Box) {
        let origen = gtk::DragSource::new();
        origen.set_actions(gdk::DragAction::COPY | gdk::DragAction::MOVE);
        let e = self.clone();
        let ficha_debil = ficha.downgrade();
        origen.connect_prepare(move |origen, _, _| {
            let ficha = ficha_debil.upgrade()?;
            let ruta = PathBuf::from(ficha.widget_name().as_str());
            let mut rutas = e.seleccionados();
            if !rutas.contains(&ruta) {
                if let Some(p) = e.posicion_de(&ruta) {
                    e.i.seleccion.select_item(p, true);
                }
                rutas = vec![ruta];
            }
            if let Some(imagen) = ficha.first_child() {
                origen.set_icon(Some(&gtk::WidgetPaintable::new(Some(&imagen))), 24, 24);
            }
            let archivos: Vec<gio::File> = rutas.iter().map(gio::File::for_path).collect();
            Some(gdk::ContentProvider::for_value(&gdk::FileList::from_array(&archivos).to_value()))
        });
        ficha.add_controller(origen);
    }

    /// Se pueden soltar archivos en `widget`: en la carpeta `destino`, o si es None,
    /// en la ficha (si es una carpeta) o en la carpeta que estás viendo.
    fn soltar_en(&self, widget: &impl IsA<gtk::Widget>, destino: Option<PathBuf>) {
        let objetivo = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY | gdk::DragAction::MOVE);
        let widget_debil = widget.as_ref().downgrade();
        let destino_fijo = destino.clone();
        let e = self.clone();
        let carpeta_destino = move || -> Option<PathBuf> {
            if let Some(d) = &destino_fijo {
                return Some(d.clone());
            }
            let w = widget_debil.upgrade()?;
            if w.has_css_class("archivo-ficha") {
                // Solo las carpetas aceptan archivos
                return w.has_css_class("es-carpeta").then(|| PathBuf::from(w.widget_name().as_str()));
            }
            (!e.en_papelera()).then(|| e.carpeta())
        };
        let carpeta_destino = Rc::new(carpeta_destino);
        let accion = |objetivo: &gtk::DropTarget| {
            if objetivo.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                gdk::DragAction::COPY
            } else {
                gdk::DragAction::MOVE
            }
        };
        let destino_entrar = carpeta_destino.clone();
        objetivo.connect_enter(move |objetivo, _, _| {
            if destino_entrar().is_some() { accion(objetivo) } else { gdk::DragAction::empty() }
        });
        let destino_mover = carpeta_destino.clone();
        objetivo.connect_motion(move |objetivo, _, _| {
            if destino_mover().is_some() { accion(objetivo) } else { gdk::DragAction::empty() }
        });
        let e = self.clone();
        objetivo.connect_drop(move |objetivo, valor, _, _| {
            let Some(destino) = carpeta_destino() else { return false };
            let Ok(lista) = valor.get::<gdk::FileList>() else { return false };
            let rutas: Vec<PathBuf> = lista
                .files()
                .iter()
                .filter_map(|f| f.path())
                // Ni dentro de sí misma ni donde ya está
                .filter(|r| r != &destino && r.parent() != Some(destino.as_path()))
                .collect();
            if rutas.is_empty() {
                return false;
            }
            let mover = accion(objetivo) == gdk::DragAction::MOVE;
            e.mover_o_copiar(rutas, destino, mover);
            true
        });
        widget.add_controller(objetivo);
    }
}

// ───────────── Piezas ─────────────

/// Botón de la barra de comandos con icono y texto (y flechita si despliega un menú).
fn boton_con_texto(icono: &str, texto: &str, desplegable: bool) -> gtk::Button {
    let caja = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    caja.append(&iconos::imagen(icono, 16));
    caja.append(&gtk::Label::new(Some(texto)));
    if desplegable {
        let flecha = gtk::Label::new(Some("▾"));
        flecha.add_css_class("comando-flecha");
        caja.append(&flecha);
    }
    let boton = gtk::Button::builder().child(&caja).build();
    boton.add_css_class("comando");
    boton
}

fn separador() -> gtk::Box {
    let raya = gtk::Box::new(gtk::Orientation::Vertical, 0);
    raya.add_css_class("comandos-separador");
    raya
}

/// Las columnas de la vista de lista: Nombre, Fecha de modificación, Tipo y Tamaño.
/// Cada una sabe ordenar; al pulsar su título se ordena por ella.
fn crear_columnas() -> (
    gtk::ColumnView,
    gtk::ColumnViewColumn,
    gtk::ColumnViewColumn,
    gtk::ColumnViewColumn,
    gtk::ColumnViewColumn,
) {
    let vista = gtk::ColumnView::builder()
        .enable_rubberband(true)
        .show_row_separators(false)
        .show_column_separators(false)
        .reorderable(false)
        .build();
    vista.add_css_class("archivo-lista");

    // Nombre: icono pequeño y nombre
    let fabrica = gtk::SignalListItemFactory::new();
    fabrica.connect_setup(|_, objeto| {
        let Some(item) = objeto.downcast_ref::<gtk::ListItem>() else { return };
        let caja = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        caja.add_css_class("archivo-celda");
        let imagen = gtk::Image::new();
        imagen.set_pixel_size(18);
        let etiqueta = gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .hexpand(true)
            .build();
        caja.append(&imagen);
        caja.append(&etiqueta);
        item.set_child(Some(&caja));
    });
    fabrica.connect_bind(|_, objeto| {
        let Some(item) = objeto.downcast_ref::<gtk::ListItem>() else { return };
        let (Some(caja), Some(info)) = (item.child().and_downcast::<gtk::Box>(), item.item().and_then(|o| info(&o)))
        else {
            return;
        };
        caja.set_widget_name(&ruta_de(&info).map(|r| r.to_string_lossy().to_string()).unwrap_or_default());
        if let (Some(imagen), Some(etiqueta)) = (
            caja.first_child().and_downcast::<gtk::Image>(),
            caja.last_child().and_downcast::<gtk::Label>(),
        ) {
            match info.icon() {
                Some(icono) => imagen.set_from_gicon(&icono),
                None => imagen.set_icon_name(Some("text-x-generic")),
            }
            etiqueta.set_text(&nombre(&info));
        }
    });
    let ordenar_nombre = gtk::CustomSorter::new(|a, b| {
        let (Some(a), Some(b)) = (info(a), info(b)) else { return gtk::Ordering::Equal };
        formato::comparar_nombres(&nombre(&a), &nombre(&b)).into()
    });
    let nombre_col = gtk::ColumnViewColumn::builder()
        .title("Nombre")
        .factory(&fabrica)
        .expand(true)
        .resizable(true)
        .sorter(&ordenar_nombre)
        .build();

    let columna_texto = |titulo: &str, texto: fn(&gio::FileInfo) -> String, derecha: bool| {
        let fabrica = gtk::SignalListItemFactory::new();
        fabrica.connect_setup(move |_, objeto| {
            let Some(item) = objeto.downcast_ref::<gtk::ListItem>() else { return };
            let etiqueta = gtk::Label::builder()
                .xalign(if derecha { 1.0 } else { 0.0 })
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .margin_end(if derecha { 14 } else { 0 })
                .build();
            etiqueta.add_css_class("archivo-celda");
            etiqueta.add_css_class("celda-suave");
            item.set_child(Some(&etiqueta));
        });
        fabrica.connect_bind(move |_, objeto| {
            let Some(item) = objeto.downcast_ref::<gtk::ListItem>() else { return };
            if let (Some(etiqueta), Some(info)) =
                (item.child().and_downcast::<gtk::Label>(), item.item().and_then(|o| info(&o)))
            {
                etiqueta.set_text(&texto(&info));
                etiqueta.set_widget_name(&ruta_de(&info).map(|r| r.to_string_lossy().to_string()).unwrap_or_default());
            }
        });
        gtk::ColumnViewColumn::builder()
            .title(titulo)
            .factory(&fabrica)
            .resizable(true)
            .fixed_width(if derecha { 110 } else { 180 })
            .build()
    };

    let fecha = columna_texto(
        "Fecha de modificación",
        |info| info.modification_date_time().map(|f| formato::fecha(&f)).unwrap_or_default(),
        false,
    );
    fecha.set_sorter(Some(&gtk::CustomSorter::new(|a, b| {
        let (Some(a), Some(b)) = (info(a), info(b)) else { return gtk::Ordering::Equal };
        let f = |i: &gio::FileInfo| i.modification_date_time().map(|d| d.to_unix()).unwrap_or(0);
        f(&a).cmp(&f(&b)).into()
    })));
    let tipo = columna_texto("Tipo", tipo_legible, false);
    tipo.set_sorter(Some(&gtk::CustomSorter::new(|a, b| {
        let (Some(a), Some(b)) = (info(a), info(b)) else { return gtk::Ordering::Equal };
        tipo_legible(&a)
            .cmp(&tipo_legible(&b))
            .then_with(|| formato::comparar_nombres(&nombre(&a), &nombre(&b)))
            .into()
    })));
    let tamano = columna_texto(
        "Tamaño",
        |info| if es_carpeta(info) { String::new() } else { formato::tamano(info.size().max(0) as u64) },
        true,
    );
    tamano.set_sorter(Some(&gtk::CustomSorter::new(|a, b| {
        let (Some(a), Some(b)) = (info(a), info(b)) else { return gtk::Ordering::Equal };
        a.size().cmp(&b.size()).into()
    })));

    for columna in [&nombre_col, &fecha, &tipo, &tamano] {
        vista.append_column(columna);
    }
    (vista, nombre_col, fecha, tipo, tamano)
}
