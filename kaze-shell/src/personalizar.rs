//! Configuración de Kaze (la abre "Personalizar" del escritorio y "Configuración"
//! del menú inicio): fondo de pantalla, colores (modo claro u oscuro) y pantalla,
//! como en los ajustes de Windows. Es una ventana normal de Kaze, hecha por nosotros.
//!
//! - Fondo: los de Kaze y los del sistema, tus imágenes (Imágenes, Descargas,
//!   Escritorio) y colores lisos. Se aplica al momento, con un fundido.
//! - Colores: modo oscuro o claro. Cambia todo Kaze a la vez (barra, menús, apps…).
//! - Pantalla: escala (100 %, 125 %…) y resolución; si no confirmas la resolución en
//!   15 segundos, vuelve a la anterior (por si la pantalla se queda en negro). En modo
//!   desarrollo, también pantalla completa.
//! - Ratón y touchpad: velocidad, tocar para hacer clic, desplazamiento natural…
//! - Barra de tareas: iconos en el centro o a la izquierda, tamaño, segundos en el reloj.
//! - Ventanas: barras de título que pone Kaze (botones como Windows o Mac, alto,
//!   título centrado) y sombras.
//!
//! Todo lo de apariencia se guarda en `~/.config/kaze/apariencia.json` y se aplica al
//! momento en todas partes (la shell, las apps de Kaze y el compositor).

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::{gdk, glib, prelude::*};
use kaze_ipc::{
    Acento, AlineacionBarra, AltoTitulo, Apariencia, BotonesVentana, Entrada, Fondo, InfoPantalla, Modo, Orden,
    TamanoBarra,
};

use kaze_ui::{miniaturas, sistema, tema::Tema};

use crate::ipc::Canal;

/// Miniaturas del fondo de Kaze, oscuro y claro (los de verdad van dentro del compositor).
const MINI_KAZE: &[u8] = include_bytes!("../recursos/fondo-mini.jpg");
const MINI_KAZE_CLARO: &[u8] = include_bytes!("../recursos/fondo-claro-mini.jpg");

/// La miniatura del fondo de Kaze que toca con el tema elegido.
pub(crate) fn mini_kaze(tema: Tema) -> Option<gdk::Texture> {
    gdk::Texture::from_bytes(&glib::Bytes::from_static(mini_kaze_bytes(tema))).ok()
}

/// La miniatura del fondo de Kaze (JPG), para quien la quiera (la pantalla de bloqueo).
pub(crate) fn mini_kaze_bytes(tema: Tema) -> &'static [u8] {
    match tema {
        Tema::Oscuro => MINI_KAZE,
        Tema::Claro => MINI_KAZE_CLARO,
    }
}
/// Segundos para confirmar una resolución nueva.
const SEGUNDOS_CONFIRMAR: u32 = 15;
/// Tamaño de las miniaturas de fondos.
const FICHA: (i32, i32) = (168, 95);

/// Colores lisos para elegir: (nombre, rojo, verde, azul).
pub(crate) const COLORES: &[(&str, u8, u8, u8)] = &[
    ("Negro Kaze", 0x0e, 0x0e, 0x10),
    ("Grafito", 0x1e, 0x1f, 0x24),
    ("Pizarra", 0x2b, 0x2d, 0x33),
    ("Acero", 0x3a, 0x3f, 0x4b),
    ("Azul noche", 0x1c, 0x27, 0x3f),
    ("Petróleo", 0x1f, 0x3a, 0x46),
    ("Bosque", 0x24, 0x3b, 0x31),
    ("Tierra", 0x45, 0x37, 0x2b),
    ("Granate", 0x4f, 0x25, 0x31),
    ("Violeta", 0x35, 0x2b, 0x52),
    ("Niebla", 0x6e, 0x6f, 0x78),
    ("Nube", 0xd5, 0xd6, 0xdc),
];

#[derive(Clone, Copy, PartialEq)]
pub enum Pagina {
    Cuenta,
    Fondo,
    Colores,
    Pantalla,
    Grafica,
    Juegos,
    Sonido,
    Raton,
    Barra,
    Ventanas,
    Widgets,
    Notificaciones,
    Bloqueo,
    Energia,
    Autoarranque,
    Actualizaciones,
}

#[derive(Clone)]
pub struct Personalizar {
    i: Rc<Interior>,
}

struct Interior {
    app: gtk::Application,
    canal: Canal,
    partes: RefCell<Option<Partes>>,
    info: RefCell<Option<InfoPantalla>>,
    /// Confirmando un cambio de pantalla: la orden que lo deshace y el reloj de la cuenta atrás
    confirmando: RefCell<Option<(Orden, glib::SourceId)>>,
    quedan: Cell<u32>,
    /// Mientras pintamos lo que nos cuenta el compositor, los interruptores no mandan órdenes
    pintando: Cell<bool>,
}

/// Las piezas de la ventana que hay que ir actualizando.
struct Partes {
    ventana: gtk::Window,
    pila: gtk::Stack,
    lateral: Vec<(Pagina, gtk::Button)>,
    vista_previa: gtk::Picture,
    color_previa: gtk::DrawingArea,
    color_elegido: Rc<Cell<(f64, f64, f64)>>,
    fondos_kaze: gtk::Grid,
    tus_imagenes: gtk::Grid,
    titulo_tus_imagenes: gtk::Label,
    colores: gtk::Box,
    fichas: RefCell<Vec<(Fondo, gtk::Button)>>,
    temas: Vec<(Tema, gtk::Button)>,
    resolucion: gtk::Label,
    modos: gtk::ListBox,
    confirmar: gtk::Revealer,
    texto_confirmar: gtk::Label,
    fila_completa: gtk::Box,
    completa: gtk::Switch,
    nota_ventana: gtk::Label,
    escalas: Vec<(f64, gtk::Button)>,
    /// Los botones de frecuencia (60 Hz, 144 Hz…) y su título; se ocultan si solo hay una
    frecuencias: gtk::Box,
    titulo_frecuencias: gtk::Label,
    /// Con varias pantallas: el dibujo para colocarlas y elegir qué hacer con ellas
    monitores: crate::monitores::Monitores,
    nota_raton: gtk::Label,
    /// Pone al día la página de Juegos con lo que cuenta el compositor
    juegos: crate::juegos::AlDia,
    grafica: crate::juegos::AlDia,
}

impl Personalizar {
    pub fn nuevo(app: &gtk::Application, canal: Canal) -> Self {
        Personalizar {
            i: Rc::new(Interior {
                app: app.clone(),
                canal,
                partes: RefCell::new(None),
                info: RefCell::new(None),
                confirmando: RefCell::new(None),
                quedan: Cell::new(0),
                pintando: Cell::new(false),
            }),
        }
    }

    /// Abre la ventana en esa página (o la trae al frente si ya está abierta).
    pub fn mostrar(&self, pagina: Pagina) {
        crate::vigia::paso("abrir Configuración");
        if self.i.partes.borrow().is_none() {
            let partes = self.construir();
            self.i.partes.replace(Some(partes));
            // Si cambia el tema (aquí o desde otra parte), la miniatura del fondo de Kaze cambia
            let yo = self.clone();
            kaze_ui::tema::al_cambiar(move |_| {
                yo.rellenar_fondos();
                yo.pintar_info();
                yo.pintar_tema();
            });
        }
        self.pintar_tema();
        self.rellenar_fondos();
        self.pintar_info();
        self.ir_a(pagina);
        if let Some(partes) = self.i.partes.borrow().as_ref() {
            partes.ventana.present();
        }
        // Si estaba minimizada (o se había quedado fuera de la pantalla), vuelve
        let abierta = crate::ventanas::abiertas()
            .into_iter()
            .find(|v| crate::ventanas::es_de_la_shell(&v.app_id) && v.titulo == "Configuración");
        if let Some(ventana) = abierta {
            self.i.canal.enviar(&Orden::ActivarVentana { id: ventana.id });
        }
    }

    /// El compositor nos cuenta cómo está la pantalla y qué fondo hay.
    pub fn actualizar(&self, info: InfoPantalla) {
        self.i.info.replace(Some(info));
        self.pintar_info();
    }

    fn ir_a(&self, pagina: Pagina) {
        let partes = self.i.partes.borrow();
        let Some(partes) = partes.as_ref() else { return };
        partes.pila.set_visible_child_name(match pagina {
            Pagina::Cuenta => "cuenta",
            Pagina::Fondo => "fondo",
            Pagina::Colores => "colores",
            Pagina::Pantalla => "pantalla",
            Pagina::Grafica => "grafica",
            Pagina::Juegos => "juegos",
            Pagina::Sonido => "sonido",
            Pagina::Raton => "raton",
            Pagina::Barra => "barra",
            Pagina::Ventanas => "ventanas",
            Pagina::Widgets => "widgets",
            Pagina::Notificaciones => "notificaciones",
            Pagina::Bloqueo => "bloqueo",
            Pagina::Energia => "energia",
            Pagina::Autoarranque => "autoarranque",
            Pagina::Actualizaciones => "actualizaciones",
        });
        for (cual, boton) in &partes.lateral {
            if *cual == pagina {
                boton.add_css_class("activo");
            } else {
                boton.remove_css_class("activo");
            }
        }
    }

    // ───────────── Construcción de la ventana ─────────────

    fn construir(&self) -> Partes {
        let ventana = gtk::Window::builder()
            .application(&self.i.app)
            .title("Configuración")
            .default_width(880)
            .default_height(620)
            .hide_on_close(true)
            .build();
        ventana.add_css_class("kaze-app");
        ventana.set_titlebar(Some(&kaze_ui::ventana::barra_titulo(
            &ventana,
            "Configuración",
            Some(kaze_ui::iconos::imagen_app("configuracion", 16)),
        )));

        let pila = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(150)
            .hexpand(true)
            .build();

        // Página Fondo
        let vista_previa = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Cover)
            .can_shrink(true)
            .build();
        let color_elegido = Rc::new(Cell::new((0.0, 0.0, 0.0)));
        let color_previa = gtk::DrawingArea::new();
        let color_dibujo = color_elegido.clone();
        color_previa.set_draw_func(move |_, cairo, ancho, alto| {
            let (r, g, b) = color_dibujo.get();
            cairo.set_source_rgb(r, g, b);
            cairo.rectangle(0.0, 0.0, ancho as f64, alto as f64);
            let _ = cairo.fill();
        });
        let marco_previa = gtk::Overlay::new();
        marco_previa.add_css_class("vista-previa");
        marco_previa.set_overflow(gtk::Overflow::Hidden);
        marco_previa.set_size_request(384, 216);
        marco_previa.set_halign(gtk::Align::Start);
        marco_previa.set_child(Some(&color_previa));
        marco_previa.add_overlay(&vista_previa);

        let fondos_kaze = rejilla();
        let tus_imagenes = rejilla();
        let titulo_tus_imagenes = subtitulo("Tus imágenes");
        let colores = gtk::Box::new(gtk::Orientation::Horizontal, 10);

        let pagina_fondo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        pagina_fondo.add_css_class("ajustes-pagina");
        pagina_fondo.append(&titulo("Fondo de pantalla"));
        pagina_fondo.append(&marco_previa);
        pagina_fondo.append(&subtitulo("Fondos"));
        pagina_fondo.append(&fondos_kaze);
        pagina_fondo.append(&titulo_tus_imagenes);
        pagina_fondo.append(&tus_imagenes);
        pagina_fondo.append(&subtitulo("Colores"));
        pagina_fondo.append(&colores);
        pila.add_named(&desplazable(&pagina_fondo), Some("fondo"));

        // Página Colores: modo oscuro o claro
        let pagina_colores = gtk::Box::new(gtk::Orientation::Vertical, 0);
        pagina_colores.add_css_class("ajustes-pagina");
        pagina_colores.append(&titulo("Colores"));
        pagina_colores.append(&subtitulo("Elige tu modo"));
        let explicacion = gtk::Label::new(Some(
            "Cambia el color de la barra de tareas, los menús, las ventanas de Kaze y el fondo de Kaze.",
        ));
        explicacion.add_css_class("ajustes-nota");
        explicacion.set_xalign(0.0);
        explicacion.set_wrap(true);
        explicacion.set_margin_bottom(14);
        pagina_colores.append(&explicacion);
        let fila_temas = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        let mut temas = Vec::new();
        for (tema, nombre) in [(Tema::Oscuro, "Oscuro"), (Tema::Claro, "Claro")] {
            let tarjeta = self.tarjeta_tema(tema, nombre);
            fila_temas.append(&tarjeta);
            temas.push((tema, tarjeta));
        }
        pagina_colores.append(&fila_temas);
        pagina_colores.append(&subtitulo("Color de énfasis"));
        let explicacion_acento = gtk::Label::new(Some(
            "Botones activos, selecciones, interruptores y la rayita de la ventana activa.",
        ));
        explicacion_acento.add_css_class("ajustes-nota");
        explicacion_acento.set_xalign(0.0);
        explicacion_acento.set_margin_bottom(10);
        pagina_colores.append(&explicacion_acento);
        pagina_colores.append(&fila_acentos());
        pila.add_named(&desplazable(&pagina_colores), Some("colores"));

        // Páginas Barra de tareas y Ventanas
        pila.add_named(&desplazable(&pagina_barra()), Some("barra"));
        pila.add_named(&desplazable(&pagina_ventanas()), Some("ventanas"));

        // Página Pantalla
        let resolucion = gtk::Label::new(None);
        resolucion.add_css_class("ajustes-dato");
        let modos = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .activate_on_single_click(true)
            .build();
        modos.add_css_class("lista-modos");
        let (confirmar, texto_confirmar) = self.barra_confirmar();
        let completa = gtk::Switch::builder().valign(gtk::Align::Center).build();
        let fila_completa = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        fila_completa.add_css_class("ajustes-tarjeta");
        let textos_completa = gtk::Box::new(gtk::Orientation::Vertical, 2);
        textos_completa.set_hexpand(true);
        let nombre_completa = gtk::Label::new(Some("Pantalla completa"));
        nombre_completa.set_halign(gtk::Align::Start);
        let detalle_completa = gtk::Label::new(Some("La ventana de Kaze ocupa toda la pantalla, como un sistema de verdad."));
        detalle_completa.add_css_class("ajustes-nota");
        detalle_completa.set_halign(gtk::Align::Start);
        textos_completa.append(&nombre_completa);
        textos_completa.append(&detalle_completa);
        fila_completa.append(&textos_completa);
        fila_completa.append(&completa);
        let nota_ventana = gtk::Label::new(Some(
            "Kaze está en modo desarrollo: su «pantalla» es la ventana donde corre. \
             Cambiar la resolución cambia el tamaño de esa ventana.",
        ));
        nota_ventana.add_css_class("ajustes-nota");
        nota_ventana.set_wrap(true);
        nota_ventana.set_xalign(0.0);
        nota_ventana.set_margin_top(14);

        let fila_resolucion = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        fila_resolucion.add_css_class("ajustes-tarjeta");
        let etiqueta_resolucion = gtk::Label::new(Some("Resolución de pantalla"));
        etiqueta_resolucion.set_hexpand(true);
        etiqueta_resolucion.set_halign(gtk::Align::Start);
        fila_resolucion.append(&etiqueta_resolucion);
        fila_resolucion.append(&resolucion);

        // Escala: lo grande que se ve todo (como en Windows)
        let fila_escalas = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        fila_escalas.add_css_class("ajustes-opciones");
        let mut escalas = Vec::new();
        for escala in kaze_ipc::ESCALAS {
            let texto = format!("{} %", (escala * 100.0).round());
            let boton = gtk::Button::with_label(&texto);
            boton.add_css_class("ajustes-opcion");
            let yo = self.clone();
            boton.connect_clicked(move |_| {
                if !yo.i.pintando.get() {
                    yo.i.canal.enviar(&Orden::CambiarEscala { escala });
                }
            });
            fila_escalas.append(&boton);
            escalas.push((escala, boton));
        }
        let nota_escala = gtk::Label::new(Some(
            "Hace más grandes el texto, las apps y todo lo demás. En pantallas 2K y 4K, prueba 125 % o 150 %.",
        ));
        nota_escala.add_css_class("ajustes-nota");
        nota_escala.set_wrap(true);
        nota_escala.set_xalign(0.0);
        nota_escala.set_margin_top(8);

        let (al_elegir, al_colocar, al_cambiar) = (self.clone(), self.clone(), self.clone());
        let monitores = crate::monitores::Monitores::nuevos(
            move |_| al_elegir.pintar_info(),
            move |posiciones, principal| al_colocar.i.canal.enviar(&Orden::ColocarPantallas { posiciones, principal }),
            move |modo| al_cambiar.elegir_modo_pantallas(modo),
        );
        let nota_monitores = gtk::Label::new(Some(
            "Arrastra las pantallas para ponerlas como las tienes en la mesa: por donde se tocan pasa el ratón.              Pulsa una para cambiar su resolución y su frecuencia. También con Windows+P.",
        ));
        nota_monitores.add_css_class("ajustes-nota");
        nota_monitores.set_wrap(true);
        nota_monitores.set_xalign(0.0);
        nota_monitores.set_margin_bottom(4);
        monitores.caja.prepend(&nota_monitores);
        monitores.caja.prepend(&subtitulo("Varias pantallas"));

        let pagina_pantalla = gtk::Box::new(gtk::Orientation::Vertical, 0);
        pagina_pantalla.add_css_class("ajustes-pagina");
        pagina_pantalla.append(&titulo("Pantalla"));
        pagina_pantalla.append(&confirmar);
        pagina_pantalla.append(&monitores.caja);
        pagina_pantalla.append(&subtitulo("Escala"));
        pagina_pantalla.append(&fila_escalas);
        pagina_pantalla.append(&nota_escala);
        pagina_pantalla.append(&subtitulo("Resolución"));
        pagina_pantalla.append(&fila_resolucion);
        let titulo_frecuencias = subtitulo("Frecuencia");
        let frecuencias = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        frecuencias.add_css_class("ajustes-opciones");
        pagina_pantalla.append(&titulo_frecuencias);
        pagina_pantalla.append(&frecuencias);
        pagina_pantalla.append(&subtitulo("Elige una resolución"));
        pagina_pantalla.append(&modos);
        pagina_pantalla.append(&subtitulo("Modo desarrollo"));
        pagina_pantalla.append(&fila_completa);
        pagina_pantalla.append(&nota_ventana);
        pila.add_named(&desplazable(&pagina_pantalla), Some("pantalla"));

        // Página Ratón y touchpad
        let (pagina_raton, nota_raton) = self.pagina_raton();
        pila.add_named(&desplazable(&pagina_raton), Some("raton"));

        // Página Widgets: "Colocar" aparta todas las ventanas para que se vea el
        // escritorio; al terminar de colocar, vuelven
        let canal_colocar = self.i.canal.clone();
        let canal_terminar = self.i.canal.clone();
        crate::widgets::ajustes::al_terminar_edicion(move || canal_terminar.enviar(&Orden::VerEscritorio { ver: false }));
        let pagina_widgets = crate::widgets::pagina::crear(move || {
            crate::widgets::ajustes::apartar_ventanas();
            canal_colocar.enviar(&Orden::VerEscritorio { ver: true });
        });
        pila.add_named(&desplazable(&pagina_widgets), Some("widgets"));
        pila.add_named(&desplazable(&crate::avisos::pagina::crear(crate::avisos::principales())), Some("notificaciones"));
        pila.add_named(&desplazable(&crate::bloqueo::pagina::crear(self.i.canal.clone())), Some("bloqueo"));
        pila.add_named(&desplazable(&crate::energia::pagina::crear()), Some("energia"));
        pila.add_named(&desplazable(&crate::autoarranque::pagina::crear()), Some("autoarranque"));
        pila.add_named(&desplazable(&crate::cuenta::crear(&ventana)), Some("cuenta"));
        let (pagina_grafica, grafica) = crate::grafica::pagina(self.i.canal.clone());
        pila.add_named(&desplazable(&pagina_grafica), Some("grafica"));
        let (pagina_juegos, juegos) = crate::juegos::pagina(self.i.canal.clone());
        pila.add_named(&desplazable(&pagina_juegos), Some("juegos"));
        pila.add_named(&desplazable(&crate::sonido::pagina()), Some("sonido"));
        let pagina_actualizaciones = crate::actualizaciones::pagina();
        pagina_actualizaciones.append(&crate::informe::seccion());
        pila.add_named(&desplazable(&pagina_actualizaciones), Some("actualizaciones"));

        // Barra lateral
        let lateral_caja = gtk::Box::new(gtk::Orientation::Vertical, 2);
        lateral_caja.add_css_class("ajustes-lateral");
        let mut lateral = Vec::new();
        for (pagina, texto, icono) in [
            (Pagina::Cuenta, "Tu cuenta", "persona"),
            (Pagina::Fondo, "Fondo de pantalla", "fondo"),
            (Pagina::Colores, "Colores", "tema"),
            (Pagina::Pantalla, "Pantalla", "pantalla"),
            (Pagina::Grafica, "Gráfica", "chip"),
            (Pagina::Juegos, "Juegos", "mando"),
            (Pagina::Sonido, "Sonido", "volumen_2"),
            (Pagina::Raton, "Ratón y touchpad", "raton"),
            (Pagina::Barra, "Barra de tareas", "barra_tareas"),
            (Pagina::Ventanas, "Ventanas", "ventana"),
            (Pagina::Widgets, "Widgets", "widgets"),
            (Pagina::Notificaciones, "Notificaciones", "campana"),
            (Pagina::Bloqueo, "Pantalla de bloqueo", "candado"),
            (Pagina::Energia, "Energía", "enchufe"),
            (Pagina::Autoarranque, "Apps al iniciar sesión", "cohete"),
            (Pagina::Actualizaciones, "Actualizaciones", "actualizar"),
        ] {
            let fila = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            fila.append(&kaze_ui::iconos::imagen(icono, 16));
            fila.append(&gtk::Label::new(Some(texto)));
            let boton = gtk::Button::builder().child(&fila).build();
            let yo = self.clone();
            boton.connect_clicked(move |_| yo.ir_a(pagina));
            lateral_caja.append(&boton);
            lateral.push((pagina, boton));
        }

        // Abajo del todo: volver a ver la Bienvenida (en modo prueba: no crea cuentas)
        let hueco = gtk::Box::new(gtk::Orientation::Vertical, 0);
        hueco.set_vexpand(true);
        lateral_caja.append(&hueco);
        let fila = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        fila.append(&kaze_ui::iconos::imagen("inicio", 16));
        fila.append(&gtk::Label::new(Some("Bienvenida de Kaze")));
        let bienvenida = gtk::Button::builder()
            .child(&fila)
            .tooltip_text("Vuelve a ver la Bienvenida (sin tocar tu cuenta ni el sistema)")
            .build();
        let (app, para_ocultar) = (self.i.app.clone(), ventana.downgrade());
        bienvenida.connect_clicked(move |_| {
            if let Some(ventana) = para_ocultar.upgrade() {
                ventana.set_visible(false);
            }
            app.activate_action("bienvenida", None);
        });
        lateral_caja.append(&bienvenida);

        let todo = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        todo.append(&lateral_caja);
        todo.append(&pila);
        ventana.set_child(Some(&todo));

        // Elegir resolución
        let yo = self.clone();
        modos.connect_row_activated(move |_, fila| {
            let modo = fila.widget_name().split_once('x').and_then(|(a, b)| {
                Some(Modo {
                    ancho: a.parse().ok()?,
                    alto: b.parse().ok()?,
                })
            });
            if let Some(modo) = modo {
                yo.elegir_modo(modo);
            }
        });
        // Pantalla completa
        let yo = self.clone();
        completa.connect_active_notify(move |interruptor| {
            if !yo.i.pintando.get() {
                yo.i.canal.enviar(&Orden::PantallaCompleta {
                    activar: interruptor.is_active(),
                });
            }
        });

        Partes {
            ventana,
            pila,
            lateral,
            vista_previa,
            color_previa,
            color_elegido,
            fondos_kaze,
            tus_imagenes,
            titulo_tus_imagenes,
            colores,
            fichas: RefCell::new(Vec::new()),
            temas,
            resolucion,
            modos,
            confirmar,
            texto_confirmar,
            fila_completa,
            completa,
            nota_ventana,
            escalas,
            frecuencias,
            titulo_frecuencias,
            monitores,
            nota_raton,
            juegos,
            grafica,
        }
    }

    /// La página de ratón y touchpad. Cada cambio se manda al momento al compositor
    /// (que lo guarda en `~/.config/kaze/entrada.json` y lo aplica).
    fn pagina_raton(&self) -> (gtk::Box, gtk::Label) {
        let entrada = Rc::new(RefCell::new(entrada_guardada()));
        let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
        pagina.add_css_class("ajustes-pagina");
        pagina.append(&titulo("Ratón y touchpad"));

        let nota = gtk::Label::new(Some(
            "Kaze está en modo desarrollo: el ratón lo maneja tu escritorio actual. \
             Estos ajustes se guardan y se aplicarán en la sesión real de Kaze.",
        ));
        nota.add_css_class("ajustes-nota");
        nota.set_wrap(true);
        nota.set_xalign(0.0);
        nota.set_margin_bottom(10);
        pagina.append(&nota);

        // Cada ajuste: cómo se lee y cómo se cambia dentro de `Entrada`
        let mandar = {
            let yo = self.clone();
            let entrada = entrada.clone();
            Rc::new(move || {
                yo.i.canal.enviar(&Orden::CambiarEntrada {
                    entrada: entrada.borrow().clone(),
                });
            })
        };
        let deslizador = |nombre: &str, valor: f64, cambiar: fn(&mut Entrada, f64)| {
            let (fila, escala) = fila_deslizador(nombre, valor);
            let (entrada, mandar) = (entrada.clone(), mandar.clone());
            escala.connect_value_changed(move |escala| {
                cambiar(&mut entrada.borrow_mut(), escala.value());
                mandar();
            });
            fila
        };
        let interruptor = |nombre: &str, detalle: &str, valor: bool, cambiar: fn(&mut Entrada, bool)| {
            let (fila, boton) = fila_interruptor(nombre, detalle, valor);
            let (entrada, mandar) = (entrada.clone(), mandar.clone());
            boton.connect_active_notify(move |boton| {
                cambiar(&mut entrada.borrow_mut(), boton.is_active());
                mandar();
            });
            fila
        };
        let actual = entrada.borrow().clone();

        pagina.append(&subtitulo("Ratón"));
        pagina.append(&deslizador("Velocidad del puntero", actual.velocidad_raton, |e, v| e.velocidad_raton = v));
        pagina.append(&interruptor(
            "Mejorar la precisión del puntero",
            "El puntero va más lejos si mueves el ratón deprisa. Desactívalo para jugar.",
            actual.aceleracion_raton,
            |e, v| e.aceleracion_raton = v,
        ));
        pagina.append(&interruptor(
            "Desplazamiento natural",
            "La rueda mueve el contenido al revés, como en un móvil.",
            actual.natural_raton,
            |e, v| e.natural_raton = v,
        ));
        pagina.append(&interruptor(
            "Botón principal a la derecha",
            "Para zurdos: se intercambian los botones izquierdo y derecho.",
            actual.zurdo,
            |e, v| e.zurdo = v,
        ));

        pagina.append(&subtitulo("Touchpad"));
        pagina.append(&deslizador("Velocidad del puntero", actual.velocidad_touchpad, |e, v| e.velocidad_touchpad = v));
        pagina.append(&interruptor(
            "Tocar para hacer clic",
            "Un toque con un dedo es un clic; con dos, el clic derecho.",
            actual.toque_para_clic,
            |e, v| e.toque_para_clic = v,
        ));
        pagina.append(&interruptor(
            "Desplazamiento natural",
            "Desliza dos dedos y el contenido se mueve con ellos, como en un móvil.",
            actual.natural_touchpad,
            |e, v| e.natural_touchpad = v,
        ));
        pagina.append(&interruptor(
            "Desactivar mientras escribes",
            "Evita clics sin querer con la palma de la mano.",
            actual.ignorar_al_escribir,
            |e, v| e.ignorar_al_escribir = v,
        ));
        (pagina, nota)
    }

    /// Una tarjeta para elegir modo: un escritorio en miniatura con ese tema.
    fn tarjeta_tema(&self, tema: Tema, nombre: &str) -> gtk::Button {
        let fondo = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Cover)
            .can_shrink(true)
            .build();
        if let Some(mini) = mini_kaze(tema) {
            fondo.set_paintable(Some(&mini));
        }
        // Una ventanita y la barra de tareas, con los colores de ese modo
        let dibujo = gtk::DrawingArea::new();
        dibujo.set_draw_func(move |_, cairo, ancho, alto| {
            let (ancho, alto) = (ancho as f64, alto as f64);
            let (ventana, cabecera, texto, barra) = match tema {
                Tema::Oscuro => ((0.11, 0.11, 0.12), (0.09, 0.09, 0.10), (0.92, 0.92, 0.94), (0.06, 0.06, 0.07)),
                Tema::Claro => ((0.97, 0.97, 0.98), (0.93, 0.93, 0.95), (0.11, 0.11, 0.13), (0.94, 0.94, 0.96)),
            };
            redondeado_en(cairo, ancho * 0.18, alto * 0.16, ancho * 0.58, alto * 0.56, 5.0);
            cairo.set_source_rgb(ventana.0, ventana.1, ventana.2);
            let _ = cairo.fill();
            redondeado_en(cairo, ancho * 0.18, alto * 0.16, ancho * 0.58, alto * 0.11, 5.0);
            cairo.set_source_rgb(cabecera.0, cabecera.1, cabecera.2);
            let _ = cairo.fill();
            cairo.set_source_rgba(texto.0, texto.1, texto.2, 0.55);
            for (fila, largo) in [(0.36, 0.34), (0.45, 0.42), (0.54, 0.26)] {
                redondeado_en(cairo, ancho * 0.24, alto * fila, ancho * largo, alto * 0.035, 2.0);
                let _ = cairo.fill();
            }
            cairo.rectangle(0.0, alto * 0.86, ancho, alto * 0.14);
            cairo.set_source_rgba(barra.0, barra.1, barra.2, 0.92);
            let _ = cairo.fill();
            cairo.set_source_rgba(texto.0, texto.1, texto.2, 0.8);
            for x in [0.44, 0.5, 0.56] {
                redondeado_en(cairo, ancho * x - 4.0, alto * 0.93 - 4.0, 8.0, 8.0, 2.0);
                let _ = cairo.fill();
            }
        });
        let hueco = gtk::Box::new(gtk::Orientation::Vertical, 0);
        hueco.set_size_request(236, 133);
        let marco = gtk::Overlay::new();
        marco.add_css_class("ficha-marco");
        marco.set_overflow(gtk::Overflow::Hidden);
        marco.set_child(Some(&hueco));
        marco.add_overlay(&fondo);
        marco.add_overlay(&dibujo);

        let caja = gtk::Box::new(gtk::Orientation::Vertical, 10);
        caja.append(&marco);
        let etiqueta = gtk::Label::new(Some(nombre));
        etiqueta.set_halign(gtk::Align::Start);
        caja.append(&etiqueta);
        let boton = gtk::Button::builder().child(&caja).build();
        boton.add_css_class("tema-tarjeta");
        let yo = self.clone();
        boton.connect_clicked(move |_| {
            // Se guarda: todo Kaze (y el compositor) cambian a la vez
            kaze_ui::tema::guardar(tema);
            yo.pintar_tema();
        });
        boton
    }

    fn pintar_tema(&self) {
        let partes = self.i.partes.borrow();
        let Some(partes) = partes.as_ref() else { return };
        let actual = kaze_ui::tema::actual();
        for (tema, boton) in &partes.temas {
            if *tema == actual {
                boton.add_css_class("elegido");
            } else {
                boton.remove_css_class("elegido");
            }
        }
    }

    fn barra_confirmar(&self) -> (gtk::Revealer, gtk::Label) {
        let caja = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        caja.add_css_class("confirmar");
        let texto = gtk::Label::new(None);
        texto.set_hexpand(true);
        texto.set_xalign(0.0);
        texto.set_wrap(true);
        let mantener = gtk::Button::with_label("Mantener cambios");
        mantener.add_css_class("boton-principal");
        let revertir = gtk::Button::with_label("Revertir");
        revertir.add_css_class("boton-secundario");
        caja.append(&texto);
        caja.append(&revertir);
        caja.append(&mantener);

        let yo = self.clone();
        mantener.connect_clicked(move |_| yo.terminar_confirmacion(false));
        let yo = self.clone();
        revertir.connect_clicked(move |_| yo.terminar_confirmacion(true));

        let revelador = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideDown)
            .child(&caja)
            .build();
        (revelador, texto)
    }

    // ───────────── Fondo ─────────────

    /// Rellena las miniaturas: fondos de Kaze y del sistema, tus imágenes y colores.
    fn rellenar_fondos(&self) {
        let partes = self.i.partes.borrow();
        let Some(partes) = partes.as_ref() else { return };
        for rejilla in [&partes.fondos_kaze, &partes.tus_imagenes] {
            while let Some(hijo) = rejilla.first_child() {
                rejilla.remove(&hijo);
            }
        }
        while let Some(hijo) = partes.colores.first_child() {
            partes.colores.remove(&hijo);
        }
        let mut fichas = Vec::new();

        // El de Kaze primero (en su versión clara u oscura)
        let kaze = mini_kaze(kaze_ui::tema::actual());
        let mut fondos = vec![(Fondo::Kaze, "Kaze".to_string(), None, kaze)];
        fondos.extend(
            fondos_del_sistema()
                .into_iter()
                .map(|(nombre, ruta)| (imagen(&ruta), nombre, Some(ruta), None)),
        );
        for (indice, (fondo, nombre, ruta, textura)) in fondos.into_iter().enumerate() {
            let boton = self.ficha_imagen(&fondo, &nombre, ruta, textura);
            partes.fondos_kaze.attach(&boton, (indice % 3) as i32, (indice / 3) as i32, 1, 1);
            fichas.push((fondo, boton));
        }

        let tuyas = tus_imagenes();
        partes.titulo_tus_imagenes.set_visible(!tuyas.is_empty());
        for (indice, ruta) in tuyas.into_iter().enumerate() {
            let fondo = imagen(&ruta);
            let nombre = ruta.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let boton = self.ficha_imagen(&fondo, &nombre, Some(ruta), None);
            partes.tus_imagenes.attach(&boton, (indice % 3) as i32, (indice / 3) as i32, 1, 1);
            fichas.push((fondo, boton));
        }

        for &(nombre, rojo, verde, azul) in COLORES {
            let fondo = Fondo::Color { rojo, verde, azul };
            let muestra = gtk::DrawingArea::new();
            muestra.set_size_request(46, 46);
            let (r, g, b) = (rojo as f64 / 255.0, verde as f64 / 255.0, azul as f64 / 255.0);
            muestra.set_draw_func(move |_, cairo, ancho, alto| {
                redondeado(cairo, ancho as f64, alto as f64, 8.0);
                cairo.set_source_rgb(r, g, b);
                let _ = cairo.fill_preserve();
                cairo.set_source_rgba(1.0, 1.0, 1.0, 0.10);
                cairo.set_line_width(1.0);
                let _ = cairo.stroke();
            });
            let boton = gtk::Button::builder().child(&muestra).tooltip_text(nombre).build();
            boton.add_css_class("ficha");
            let yo = self.clone();
            let elegido = fondo.clone();
            boton.connect_clicked(move |_| yo.elegir_fondo(elegido.clone()));
            partes.colores.append(&boton);
            fichas.push((fondo, boton));
        }
        partes.fichas.replace(fichas);
    }

    fn ficha_imagen(&self, fondo: &Fondo, nombre: &str, ruta: Option<PathBuf>, textura: Option<gdk::Texture>) -> gtk::Button {
        let foto = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Cover)
            .can_shrink(true)
            .build();
        if let Some(textura) = textura {
            foto.set_paintable(Some(&textura));
        } else if let Some(ruta) = ruta {
            let debil = foto.downgrade();
            miniaturas::pedir(ruta, FICHA.0 * 2, FICHA.1 * 2, move |textura| {
                if let Some(foto) = debil.upgrade() {
                    foto.set_paintable(Some(&textura));
                }
            });
        }
        // El tamaño lo marca una caja vacía; la foto va encima y se recorta a ese tamaño
        let hueco = gtk::Box::new(gtk::Orientation::Vertical, 0);
        hueco.set_size_request(FICHA.0, FICHA.1);
        let marco = gtk::Overlay::new();
        marco.add_css_class("ficha-marco");
        marco.set_overflow(gtk::Overflow::Hidden);
        marco.set_child(Some(&hueco));
        marco.add_overlay(&foto);
        let boton = gtk::Button::builder().child(&marco).tooltip_text(nombre).build();
        boton.add_css_class("ficha");
        let yo = self.clone();
        let elegido = fondo.clone();
        boton.connect_clicked(move |_| yo.elegir_fondo(elegido.clone()));
        boton
    }

    fn elegir_fondo(&self, fondo: Fondo) {
        self.i.canal.enviar(&Orden::CambiarFondo { fondo: fondo.clone() });
        // Lo marcamos ya, sin esperar a que el compositor lo confirme
        if let Some(info) = self.i.info.borrow_mut().as_mut() {
            info.fondo = fondo;
        }
        self.pintar_info();
    }

    // ───────────── Pantalla ─────────────

    /// La pantalla sobre la que se está trabajando (la elegida en el dibujo) y sus datos.
    fn monitor_elegido(&self) -> Option<kaze_ipc::InfoMonitor> {
        let partes = self.i.partes.borrow();
        let elegida = partes.as_ref()?.monitores.elegida()?;
        self.i.info.borrow().as_ref()?.monitores.iter().find(|m| m.nombre == elegida).cloned()
    }

    fn elegir_modo(&self, modo: Modo) {
        let elegido = self.monitor_elegido();
        let pantalla = elegido.as_ref().map(|m| m.nombre.clone());
        let actual = match &elegido {
            Some(monitor) => monitor.actual,
            None => match self.i.info.borrow().as_ref() {
                Some(info) => info.actual,
                None => return,
            },
        };
        if modo == actual {
            return;
        }
        self.cambiar_con_confirmacion(
            Orden::CambiarResolucion { modo, pantalla: pantalla.clone() },
            Orden::CambiarResolucion { modo: actual, pantalla },
        );
    }

    /// Ampliar, duplicar o usar solo una pantalla (si no se confirma, se deshace:
    /// por si la pantalla elegida no se ve).
    fn elegir_modo_pantallas(&self, modo: kaze_ipc::ModoPantallas) {
        let Some(actual) = self.i.info.borrow().as_ref().map(|i| i.modo_pantallas.clone()) else { return };
        if modo == actual {
            return;
        }
        self.cambiar_con_confirmacion(Orden::ModoPantallas { modo }, Orden::ModoPantallas { modo: actual });
    }

    /// Manda un cambio de pantalla y empieza la cuenta atrás para confirmarlo; si
    /// se acaba el tiempo, se manda `deshacer`.
    fn cambiar_con_confirmacion(&self, cambio: Orden, deshacer: Orden) {
        // Si ya estábamos confirmando otro cambio, se vuelve al punto de partida de aquel
        let deshacer = match self.i.confirmando.take() {
            Some((anterior, reloj)) => {
                reloj.remove();
                if std::mem::discriminant(&anterior) == std::mem::discriminant(&deshacer) { anterior } else { deshacer }
            }
            None => deshacer,
        };
        self.i.canal.enviar(&cambio);
        self.i.quedan.set(SEGUNDOS_CONFIRMAR);
        let yo = self.clone();
        let reloj = glib::timeout_add_seconds_local(1, move || {
            let quedan = yo.i.quedan.get().saturating_sub(1);
            yo.i.quedan.set(quedan);
            if quedan == 0 {
                // Se acabó el tiempo: volvemos a como estaba
                if let Some((deshacer, _)) = yo.i.confirmando.take() {
                    yo.i.canal.enviar(&deshacer);
                }
                yo.pintar_confirmacion();
                return glib::ControlFlow::Break;
            }
            yo.pintar_confirmacion();
            glib::ControlFlow::Continue
        });
        self.i.confirmando.replace(Some((deshacer, reloj)));
        self.pintar_confirmacion();
    }

    fn terminar_confirmacion(&self, revertir: bool) {
        if let Some((deshacer, reloj)) = self.i.confirmando.take() {
            reloj.remove();
            if revertir {
                self.i.canal.enviar(&deshacer);
            }
        }
        self.pintar_confirmacion();
    }

    fn pintar_confirmacion(&self) {
        let partes = self.i.partes.borrow();
        let Some(partes) = partes.as_ref() else { return };
        let confirmando = self.i.confirmando.borrow().is_some();
        partes.confirmar.set_reveal_child(confirmando);
        if confirmando {
            partes.texto_confirmar.set_text(&format!(
                "¿Se ve bien? Si no confirmas, en {} s vuelve a como estaba.",
                self.i.quedan.get()
            ));
        }
    }

    // ───────────── Pintar lo que cuenta el compositor ─────────────

    fn pintar_info(&self) {
        let partes = self.i.partes.borrow();
        let (Some(partes), Some(info)) = (partes.as_ref(), self.i.info.borrow().clone()) else { return };
        self.i.pintando.set(true);

        // Fondo elegido: su ficha marcada y la vista previa
        for (fondo, boton) in partes.fichas.borrow().iter() {
            if *fondo == info.fondo {
                boton.add_css_class("elegido");
            } else {
                boton.remove_css_class("elegido");
            }
        }
        match &info.fondo {
            Fondo::Kaze => {
                if let Some(textura) = mini_kaze(kaze_ui::tema::actual()) {
                    partes.vista_previa.set_paintable(Some(&textura));
                }
                partes.vista_previa.set_visible(true);
            }
            Fondo::Imagen { ruta } => {
                partes.vista_previa.set_visible(true);
                let debil = partes.vista_previa.downgrade();
                miniaturas::pedir(PathBuf::from(ruta), 768, 432, move |textura| {
                    if let Some(foto) = debil.upgrade() {
                        foto.set_paintable(Some(&textura));
                    }
                });
            }
            Fondo::Color { rojo, verde, azul } => {
                partes
                    .color_elegido
                    .set((*rojo as f64 / 255.0, *verde as f64 / 255.0, *azul as f64 / 255.0));
                partes.color_previa.queue_draw();
                partes.vista_previa.set_visible(false);
            }
        }

        // Varias pantallas: el dibujo, y a partir de aquí todo es de la elegida en él
        partes.monitores.pintar(&info.monitores, &info.modo_pantallas);
        (partes.juegos)(&info);
        (partes.grafica)(&info);
        let elegido = partes.monitores.elegida().and_then(|n| info.monitores.iter().find(|m| m.nombre == n).cloned());
        let pantalla = elegido.as_ref().map(|m| m.nombre.clone());
        let (actual, modos, frecuencia, frecuencias) = match &elegido {
            Some(m) => (m.actual, m.modos.clone(), m.frecuencia, m.frecuencias.clone()),
            None => (info.actual, info.modos.clone(), info.frecuencia, info.frecuencias.clone()),
        };

        // Resoluciones
        partes.resolucion.set_text(&format!("{} × {}", actual.ancho, actual.alto));
        while let Some(fila) = partes.modos.first_child() {
            partes.modos.remove(&fila);
        }
        let recomendada = modos.first().copied();
        for modo in &modos {
            let caja = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let texto = gtk::Label::new(Some(&format!("{} × {}", modo.ancho, modo.alto)));
            caja.append(&texto);
            if Some(*modo) == recomendada {
                let nota = gtk::Label::new(Some("(recomendada)"));
                nota.add_css_class("ajustes-nota");
                caja.append(&nota);
            }
            let hueco = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            hueco.set_hexpand(true);
            caja.append(&hueco);
            if *modo == actual {
                texto.add_css_class("modo-elegido");
                let check = gtk::Label::new(Some("✓"));
                check.add_css_class("modo-elegido");
                caja.append(&check);
            }
            let fila = gtk::ListBoxRow::builder().child(&caja).build();
            fila.set_widget_name(&format!("{}x{}", modo.ancho, modo.alto));
            partes.modos.append(&fila);
        }

        // Frecuencia: las que admite el monitor con esta resolución
        while let Some(boton) = partes.frecuencias.first_child() {
            partes.frecuencias.remove(&boton);
        }
        let varias = frecuencias.len() > 1;
        partes.frecuencias.set_visible(varias);
        partes.titulo_frecuencias.set_visible(varias);
        for hz in frecuencias.iter().copied().filter(|_| varias) {
            let boton = gtk::Button::with_label(&format!("{hz} Hz"));
            boton.add_css_class("ajustes-opcion");
            if hz == frecuencia {
                boton.add_css_class("elegida");
            }
            let (canal, pantalla) = (self.i.canal.clone(), pantalla.clone());
            boton.connect_clicked(move |_| canal.enviar(&Orden::CambiarFrecuencia { hz, pantalla: pantalla.clone() }));
            partes.frecuencias.append(&boton);
        }

        // Escala
        for (escala, boton) in &partes.escalas {
            if (escala - info.escala).abs() < 0.01 {
                boton.add_css_class("elegida");
            } else {
                boton.remove_css_class("elegida");
            }
        }
        partes.nota_raton.set_visible(info.en_ventana);

        // Pantalla completa (solo en modo desarrollo)
        partes.completa.set_active(info.pantalla_completa);
        partes.fila_completa.set_visible(info.en_ventana);
        partes.nota_ventana.set_visible(info.en_ventana);
        self.i.pintando.set(false);
    }
}

// ───────────── Barra de tareas, ventanas y color de énfasis ─────────────

/// La página de la barra de tareas.
fn pagina_barra() -> gtk::Box {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("ajustes-pagina");
    pagina.append(&titulo("Barra de tareas"));
    pagina.append(&subtitulo("Aspecto"));
    pagina.append(&fila_eleccion(
        "Alineación",
        "Dónde van el botón de inicio y las apps abiertas.",
        vec![(AlineacionBarra::Centro, "Centro"), (AlineacionBarra::Izquierda, "Izquierda")],
        |a| a.barra.alineacion,
        |a, v| a.barra.alineacion = v,
    ));
    pagina.append(&fila_eleccion(
        "Tamaño",
        "El alto de la barra y lo grandes que se ven los iconos.",
        vec![
            (TamanoBarra::Pequena, "Pequeña"),
            (TamanoBarra::Normal, "Normal"),
            (TamanoBarra::Grande, "Grande"),
        ],
        |a| a.barra.tamano,
        |a, v| a.barra.tamano = v,
    ));
    pagina.append(&subtitulo("Reloj"));
    pagina.append(&fila_interruptor_apariencia(
        "Mostrar los segundos",
        "El reloj de la barra enseña también los segundos.",
        |a| a.barra.segundos,
        |a, v| a.barra.segundos = v,
    ));
    pagina
}

/// La página de las ventanas: barras de título que pone Kaze y sombras.
fn pagina_ventanas() -> gtk::Box {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("ajustes-pagina");
    pagina.append(&titulo("Ventanas"));
    let nota = gtk::Label::new(Some(
        "Kaze pone su propia barra de título a las apps que no traen una bonita (Spotify, \
         Discord, las de KDE, las antiguas de X11…), y también a las apps de Kaze. Las que \
         dibujan la suya con pestañas (Chrome, Firefox, VS Code) se quedan con la suya.",
    ));
    nota.add_css_class("ajustes-nota");
    nota.set_wrap(true);
    nota.set_xalign(0.0);
    nota.set_margin_bottom(10);
    pagina.append(&nota);
    pagina.append(&subtitulo("Barra de título"));
    pagina.append(&fila_eleccion(
        "Botones",
        "Minimizar, maximizar y cerrar.",
        vec![
            (BotonesVentana::Windows, "A la derecha (Windows)"),
            (BotonesVentana::Mac, "Círculos a la izquierda (Mac)"),
        ],
        |a| a.ventanas.botones,
        |a, v| a.ventanas.botones = v,
    ));
    pagina.append(&fila_eleccion(
        "Alto",
        "Lo alta que es la barra de título.",
        vec![
            (AltoTitulo::Compacta, "Compacta"),
            (AltoTitulo::Normal, "Normal"),
            (AltoTitulo::Grande, "Grande"),
        ],
        |a| a.ventanas.alto,
        |a, v| a.ventanas.alto = v,
    ));
    pagina.append(&fila_interruptor_apariencia(
        "Título centrado",
        "El nombre de la ventana en el centro de la barra, en lugar de a la izquierda.",
        |a| a.ventanas.titulo_centrado,
        |a, v| a.ventanas.titulo_centrado = v,
    ));
    pagina.append(&subtitulo("Efectos"));
    pagina.append(&fila_interruptor_apariencia(
        "Marcar la ventana activa",
        "Una raya fina de tu color de énfasis encima de la ventana que estás usando.",
        |a| a.ventanas.raya_activa,
        |a, v| a.ventanas.raya_activa = v,
    ));
    pagina.append(&fila_interruptor_apariencia(
        "Sombras",
        "Una sombra suave alrededor de las ventanas, para distinguirlas mejor.",
        |a| a.ventanas.sombras,
        |a, v| a.ventanas.sombras = v,
    ));
    pagina
}

/// Una tarjeta con un nombre, una explicación y varias opciones (la elegida, resaltada).
/// Cada clic se guarda al momento; y si la opción cambia desde otro sitio, se resalta sola.
fn fila_eleccion<T: Copy + PartialEq + 'static>(
    nombre: &str,
    detalle: &str,
    opciones: Vec<(T, &str)>,
    leer: fn(&Apariencia) -> T,
    poner: fn(&mut Apariencia, T),
) -> gtk::Box {
    let fila = gtk::Box::new(gtk::Orientation::Vertical, 8);
    fila.add_css_class("ajustes-tarjeta");
    let nombre_etiqueta = gtk::Label::new(Some(nombre));
    nombre_etiqueta.set_halign(gtk::Align::Start);
    let explicacion = gtk::Label::new(Some(detalle));
    explicacion.add_css_class("ajustes-nota");
    explicacion.set_halign(gtk::Align::Start);
    explicacion.set_wrap(true);
    explicacion.set_xalign(0.0);
    let botones = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    botones.add_css_class("ajustes-opciones");
    let mut lista = Vec::new();
    for (valor, texto) in opciones {
        let boton = gtk::Button::with_label(texto);
        boton.add_css_class("ajustes-opcion");
        boton.connect_clicked(move |_| kaze_ui::tema::cambiar(|a| poner(a, valor)));
        botones.append(&boton);
        lista.push((valor, boton));
    }
    let resaltar = move |apariencia: &Apariencia| {
        let elegida = leer(apariencia);
        for (valor, boton) in &lista {
            if *valor == elegida {
                boton.add_css_class("elegida");
            } else {
                boton.remove_css_class("elegida");
            }
        }
    };
    resaltar(&kaze_ui::tema::apariencia_actual());
    kaze_ui::tema::al_cambiar_apariencia(resaltar);
    fila.append(&nombre_etiqueta);
    fila.append(&explicacion);
    fila.append(&botones);
    fila
}

/// Como `fila_interruptor`, pero guardando en la apariencia.
fn fila_interruptor_apariencia(
    nombre: &str,
    detalle: &str,
    leer: fn(&Apariencia) -> bool,
    poner: fn(&mut Apariencia, bool),
) -> gtk::Box {
    let (fila, interruptor) = fila_interruptor(nombre, detalle, leer(&kaze_ui::tema::apariencia_actual()));
    interruptor.connect_active_notify(move |interruptor| {
        let activo = interruptor.is_active();
        if leer(&kaze_ui::tema::apariencia_actual()) != activo {
            kaze_ui::tema::cambiar(|a| poner(a, activo));
        }
    });
    let debil = interruptor.downgrade();
    kaze_ui::tema::al_cambiar_apariencia(move |apariencia| {
        if let Some(interruptor) = debil.upgrade()
            && interruptor.is_active() != leer(apariencia)
        {
            interruptor.set_active(leer(apariencia));
        }
    });
    fila
}

/// Los colores de énfasis: un círculo de cada, con un anillo en el elegido.
pub(crate) fn fila_acentos() -> gtk::Box {
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let mut muestras = Vec::new();
    for acento in Acento::TODOS {
        let dibujo = gtk::DrawingArea::new();
        dibujo.set_content_width(34);
        dibujo.set_content_height(34);
        let elegido = Rc::new(Cell::new(false));
        let elegido_dibujo = elegido.clone();
        dibujo.set_draw_func(move |_, cairo, ancho, alto| {
            let tema = kaze_ui::tema::actual();
            let (r, g, b) = acento.rgb(tema);
            let (cx, cy) = (ancho as f64 / 2.0, alto as f64 / 2.0);
            cairo.set_source_rgb(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
            cairo.arc(cx, cy, 11.0, 0.0, std::f64::consts::TAU);
            let _ = cairo.fill();
            if elegido_dibujo.get() {
                // Un anillo alrededor y una marca blanca/negra en el centro
                cairo.set_line_width(2.0);
                cairo.arc(cx, cy, 15.5, 0.0, std::f64::consts::TAU);
                let _ = cairo.stroke();
                let (tr, tg, tb) = Acento::rgb_texto(tema);
                cairo.set_source_rgb(tr as f64 / 255.0, tg as f64 / 255.0, tb as f64 / 255.0);
                cairo.set_line_width(2.0);
                cairo.move_to(cx - 4.5, cy + 0.5);
                cairo.line_to(cx - 1.0, cy + 4.0);
                cairo.line_to(cx + 5.0, cy - 3.5);
                let _ = cairo.stroke();
            }
        });
        let boton = gtk::Button::builder().child(&dibujo).tooltip_text(acento.nombre()).build();
        boton.add_css_class("muestra-acento");
        boton.connect_clicked(move |_| kaze_ui::tema::cambiar(|a| a.acento = acento));
        fila.append(&boton);
        muestras.push((acento, elegido, dibujo));
    }
    let marcar = move |apariencia: &Apariencia| {
        for (acento, elegido, dibujo) in &muestras {
            elegido.set(*acento == apariencia.acento);
            // También al cambiar de tema: los colores son otros
            dibujo.queue_draw();
        }
    };
    marcar(&kaze_ui::tema::apariencia_actual());
    kaze_ui::tema::al_cambiar_apariencia(marcar);
    fila
}

// ───────────── Piezas ─────────────

/// Los ajustes de ratón y touchpad guardados (los mismos que lee el compositor).
fn entrada_guardada() -> Entrada {
    std::fs::read_to_string(sistema::carpeta_config().join("entrada.json"))
        .ok()
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default()
}

/// Una tarjeta con un nombre, una explicación y un interruptor.
pub(crate) fn fila_interruptor(nombre: &str, detalle: &str, activo: bool) -> (gtk::Box, gtk::Switch) {
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    fila.add_css_class("ajustes-tarjeta");
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_hexpand(true);
    let titulo = gtk::Label::new(Some(nombre));
    titulo.set_halign(gtk::Align::Start);
    let explicacion = gtk::Label::new(Some(detalle));
    explicacion.add_css_class("ajustes-nota");
    explicacion.set_halign(gtk::Align::Start);
    explicacion.set_wrap(true);
    explicacion.set_xalign(0.0);
    textos.append(&titulo);
    textos.append(&explicacion);
    let interruptor = gtk::Switch::builder().valign(gtk::Align::Center).active(activo).build();
    fila.append(&textos);
    fila.append(&interruptor);
    (fila, interruptor)
}

/// Una tarjeta con un deslizador de "Lento" a "Rápido" (de -1 a 1).
fn fila_deslizador(nombre: &str, valor: f64) -> (gtk::Box, gtk::Scale) {
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    fila.add_css_class("ajustes-tarjeta");
    let titulo = gtk::Label::new(Some(nombre));
    titulo.set_halign(gtk::Align::Start);
    titulo.set_hexpand(true);
    let lento = gtk::Label::new(Some("Lento"));
    lento.add_css_class("ajustes-nota");
    let rapido = gtk::Label::new(Some("Rápido"));
    rapido.add_css_class("ajustes-nota");
    let escala = gtk::Scale::with_range(gtk::Orientation::Horizontal, -1.0, 1.0, 0.05);
    escala.set_draw_value(false);
    escala.set_value(valor);
    escala.set_size_request(220, -1);
    fila.append(&titulo);
    fila.append(&lento);
    fila.append(&escala);
    fila.append(&rapido);
    (fila, escala)
}

fn titulo(texto: &str) -> gtk::Label {
    let etiqueta = gtk::Label::new(Some(texto));
    etiqueta.add_css_class("ajustes-h1");
    etiqueta.set_halign(gtk::Align::Start);
    etiqueta
}

fn subtitulo(texto: &str) -> gtk::Label {
    let etiqueta = gtk::Label::new(Some(texto));
    etiqueta.add_css_class("ajustes-h2");
    etiqueta.set_halign(gtk::Align::Start);
    etiqueta
}

fn rejilla() -> gtk::Grid {
    gtk::Grid::builder().column_spacing(10).row_spacing(10).build()
}

fn desplazable(hijo: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(hijo)
        .vexpand(true)
        .build()
}

pub(crate) fn redondeado(cairo: &gtk::cairo::Context, ancho: f64, alto: f64, radio: f64) {
    let pi = std::f64::consts::PI;
    cairo.new_sub_path();
    cairo.arc(ancho - radio, radio, radio, -pi / 2.0, 0.0);
    cairo.arc(ancho - radio, alto - radio, radio, 0.0, pi / 2.0);
    cairo.arc(radio, alto - radio, radio, pi / 2.0, pi);
    cairo.arc(radio, radio, radio, pi, 3.0 * pi / 2.0);
    cairo.close_path();
}

fn redondeado_en(cairo: &gtk::cairo::Context, x: f64, y: f64, ancho: f64, alto: f64, radio: f64) {
    cairo.save().ok();
    cairo.translate(x, y);
    redondeado(cairo, ancho, alto, radio);
    cairo.restore().ok();
}

fn imagen(ruta: &Path) -> Fondo {
    Fondo::Imagen {
        ruta: ruta.to_string_lossy().to_string(),
    }
}

// ───────────── Buscar fondos ─────────────

/// Fondos que trae el sistema (los de KDE, Fedora…). En la caja de desarrollo,
/// los de Kaze OS están en /run/host.
pub(crate) fn fondos_del_sistema() -> Vec<(String, PathBuf)> {
    let mut fondos: Vec<(String, PathBuf)> = Vec::new();
    let mut vistos = std::collections::HashSet::new();
    let raices = ["/usr/share", "/run/host/usr/share"];
    for raiz in raices {
        // Estilo KDE: /usr/share/wallpapers/<Nombre>/contents/images/<tamaño>.png
        if let Ok(carpetas) = std::fs::read_dir(Path::new(raiz).join("wallpapers")) {
            let mut carpetas: Vec<PathBuf> = carpetas.flatten().map(|e| e.path()).collect();
            carpetas.sort();
            for carpeta in carpetas {
                let nombre = carpeta.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                // El de Kaze ya sale el primero
                if nombre == "KazeOS" || !vistos.insert(nombre.clone()) {
                    continue;
                }
                if let Some(mejor) = mayor_imagen(&carpeta.join("contents/images")) {
                    fondos.push((nombre, mejor));
                } else if carpeta.is_file() && miniaturas::es_imagen(&carpeta) {
                    fondos.push((nombre, carpeta));
                }
            }
        }
        // Estilo GNOME/Fedora: /usr/share/backgrounds/**/*.png|jpg
        let mut pendientes = vec![(Path::new(raiz).join("backgrounds"), 0)];
        while let Some((carpeta, nivel)) = pendientes.pop() {
            let Ok(entradas) = std::fs::read_dir(&carpeta) else { continue };
            for entrada in entradas.flatten() {
                let ruta = entrada.path();
                if ruta.is_dir() && nivel < 3 {
                    pendientes.push((ruta, nivel + 1));
                } else if miniaturas::es_imagen(&ruta) {
                    let nombre = ruta.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    if vistos.insert(nombre.clone()) {
                        fondos.push((nombre, ruta));
                    }
                }
            }
        }
    }
    fondos.truncate(30);
    fondos
}

/// La imagen más grande de una carpeta (los temas de KDE traen varios tamaños).
fn mayor_imagen(carpeta: &Path) -> Option<PathBuf> {
    let entradas = std::fs::read_dir(carpeta).ok()?;
    entradas
        .flatten()
        .map(|e| e.path())
        .filter(|r| miniaturas::es_imagen(r))
        .max_by_key(|r| {
            // "3840x2160.png" → 3840 * 2160
            r.file_stem()
                .and_then(|n| n.to_str())
                .and_then(|n| n.split_once('x'))
                .and_then(|(a, b)| Some(a.parse::<u64>().ok()? * b.parse::<u64>().ok()?))
                .unwrap_or(0)
        })
}

/// Imágenes tuyas: Imágenes, Descargas y Escritorio (las más nuevas primero).
fn tus_imagenes() -> Vec<PathBuf> {
    let casa = sistema::casa();
    let mut carpetas: Vec<PathBuf> = ["PICTURES", "DOWNLOAD", "DESKTOP"]
        .iter()
        .filter_map(|tipo| sistema::carpeta_usuario(tipo))
        .collect();
    for nombre in ["Imágenes", "Pictures", "Descargas", "Downloads", "Escritorio", "Desktop"] {
        let carpeta = casa.join(nombre);
        if !carpetas.contains(&carpeta) {
            carpetas.push(carpeta);
        }
    }
    let mut imagenes: Vec<(std::time::SystemTime, PathBuf)> = carpetas
        .iter()
        .filter_map(|c| std::fs::read_dir(c).ok())
        .flat_map(|entradas| entradas.flatten())
        .map(|e| e.path())
        .filter(|r| miniaturas::es_imagen(r))
        .filter_map(|r| Some((std::fs::metadata(&r).ok()?.modified().ok()?, r)))
        .collect();
    imagenes.sort_by_key(|(fecha, _)| std::cmp::Reverse(*fecha));
    imagenes.dedup_by(|a, b| a.1 == b.1);
    imagenes.into_iter().take(18).map(|(_, r)| r).collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn elige_la_imagen_mas_grande() {
        let carpeta = std::env::temp_dir().join(format!("kaze-fondos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&carpeta);
        std::fs::create_dir_all(&carpeta).unwrap();
        for nombre in ["1920x1080.png", "3840x2160.png", "1280x720.jpg", "leeme.txt"] {
            std::fs::write(carpeta.join(nombre), "").unwrap();
        }
        assert_eq!(mayor_imagen(&carpeta), Some(carpeta.join("3840x2160.png")));
        std::fs::remove_dir_all(carpeta).unwrap();
    }
}
