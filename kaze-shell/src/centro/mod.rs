//! El centro de control (como los "ajustes rápidos" de Windows 11): Wi-Fi, Bluetooth,
//! modo avión, modo oscuro, ahorro de energía, volumen, brillo, batería y apagar.
//!
//! Se abre con los iconos de la derecha de la barra (red, sonido, batería) o con
//! Windows+A (Ctrl+Alt+A en desarrollo). Las flechas llevan a su página: lista de
//! redes, dispositivos bluetooth, salidas de sonido y opciones de apagado.

pub(crate) mod servicios;

use std::{
    cell::{Cell, RefCell},
    future::Future,
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::{gdk, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kaze_ipc::{Orden, Tema};
use kaze_ui::iconos;

use crate::{
    ipc::Canal,
    personalizar::{Pagina, Personalizar},
};
use servicios as s;

/// Lo que tarda en esconderse (debe coincidir con la transición del CSS).
const TIEMPO_CIERRE: Duration = Duration::from_millis(180);
/// Cada cuántos segundos se mira cómo está todo, con el centro abierto y cerrado.
const REPASO_ABIERTO: u32 = 2;
const REPASO_CERRADO: u32 = 5;
/// Tras mover tú el volumen, durante este tiempo no lo pisamos con lo que diga el sistema.
const RESPETAR_TOQUE: Duration = Duration::from_millis(1500);
/// Segundos buscando dispositivos bluetooth nuevos.
const BUSQUEDA_BT: u32 = 12;

/// Cómo está todo (lo último que hemos leído del sistema).
#[derive(Default)]
struct Estado {
    red: s::Red,
    bluetooth: s::Bluetooth,
    volumen: s::Volumen,
    /// (hay antenas, modo avión activado)
    avion: (bool, bool),
    perfil: Option<String>,
    brillo: Option<(String, u32, u32)>,
    bateria: Option<s::Bateria>,
}

#[derive(Clone)]
pub struct Centro {
    i: Rc<Interior>,
}

struct Interior {
    ventana: gtk::ApplicationWindow,
    panel: gtk::Box,
    paginas: gtk::Stack,
    canal: Canal,
    personalizar: Personalizar,
    activo_alguna_vez: Cell<bool>,

    // En la barra de tareas
    bandeja: gtk::Button,
    iconos_bandeja: gtk::Box,
    /// La página principal (para añadirle secciones, como los USB)
    cuerpo: gtk::Box,
    bandeja_red: gtk::Image,
    bandeja_volumen: gtk::Image,
    bandeja_bateria: gtk::Image,

    // Página principal
    wifi: Mosaico,
    bluetooth: Mosaico,
    avion: Mosaico,
    oscuro: Mosaico,
    ahorro: Mosaico,
    brillo: Deslizador,
    volumen: Deslizador,
    bateria: gtk::Box,
    bateria_icono: gtk::Image,
    bateria_texto: gtk::Label,

    // Página de Wi-Fi
    wifi_interruptor: gtk::Switch,
    wifi_lista: gtk::ListBox,
    wifi_aviso: gtk::Label,
    wifi_ocupado: Cell<bool>,

    // Página de Bluetooth
    bt_interruptor: gtk::Switch,
    bt_lista: gtk::ListBox,
    bt_aviso: gtk::Label,
    bt_buscar: gtk::Button,
    bt_ocupado: Cell<bool>,
    bt_buscando: Cell<bool>,

    // Página de sonido
    salidas: gtk::ListBox,
    entradas: gtk::ListBox,
    microfono: Deslizador,

    // Página de apagar
    apagar_aviso: gtk::Label,

    estado: RefCell<Estado>,
    refrescando: Cell<bool>,
    /// Estamos moviendo interruptores y deslizadores desde el código (no es el usuario)
    bloqueo: Cell<bool>,
    toque_volumen: Cell<Option<Instant>>,
    envio_volumen: Rc<Envio<f64>>,
    envio_microfono: Rc<Envio<f64>>,
    envio_brillo: Rc<Envio<u32>>,
}

impl Centro {
    pub fn nuevo(app: &gtk::Application, canal: Canal, personalizar: Personalizar) -> Self {
        let ventana = gtk::ApplicationWindow::new(app);
        ventana.add_css_class("centro-ventana");
        ventana.init_layer_shell();
        ventana.set_layer(Layer::Overlay);
        ventana.set_namespace(Some("kaze-centro"));
        // Abajo a la derecha, justo encima de los iconos de la barra
        ventana.set_anchor(Edge::Bottom, true);
        ventana.set_anchor(Edge::Right, true);
        ventana.set_keyboard_mode(KeyboardMode::Exclusive);

        let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
        panel.add_css_class("centro-panel");
        let paginas = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::SlideLeftRight)
            .transition_duration(200)
            .vhomogeneous(false)
            .build();
        panel.append(&paginas);
        ventana.set_child(Some(&panel));

        // La bandeja de la barra: red, volumen y batería
        let bandeja_red = iconos::imagen("red_no", 16);
        let bandeja_volumen = iconos::imagen("volumen_mute", 16);
        let bandeja_bateria = iconos::imagen("bateria_4", 16);
        bandeja_bateria.set_visible(false);
        let iconos_bandeja = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        iconos_bandeja.set_valign(gtk::Align::Center);
        iconos_bandeja.append(&bandeja_red);
        iconos_bandeja.append(&bandeja_volumen);
        iconos_bandeja.append(&bandeja_bateria);
        let bandeja = gtk::Button::builder().child(&iconos_bandeja).build();
        bandeja.add_css_class("bandeja");

        // ── Página principal ──
        let wifi = Mosaico::nuevo("wifi_0", "Wi-Fi", true);
        let bluetooth = Mosaico::nuevo("bluetooth", "Bluetooth", true);
        let avion = Mosaico::nuevo("avion", "Modo avión", false);
        let oscuro = Mosaico::nuevo("luna", "Modo oscuro", false);
        let ahorro = Mosaico::nuevo("hoja", "Ahorro de energía", false);
        ahorro.caja.set_visible(false);
        let mosaicos = gtk::FlowBox::builder()
            .max_children_per_line(3)
            .min_children_per_line(3)
            .homogeneous(true)
            .column_spacing(12)
            .row_spacing(14)
            .selection_mode(gtk::SelectionMode::None)
            .build();
        mosaicos.add_css_class("centro-mosaicos");
        for mosaico in [&wifi, &bluetooth, &avion, &oscuro, &ahorro] {
            mosaicos.append(&mosaico.caja);
            // El hueco de la cuadrícula se esconde junto con el mosaico
            if let Some(hueco) = mosaico.caja.parent() {
                mosaico.caja.bind_property("visible", &hueco, "visible").sync_create().build();
                hueco.set_focusable(false);
            }
        }

        let brillo = Deslizador::nuevo("brillo", "Brillo", false);
        brillo.fila.set_visible(false);
        let volumen = Deslizador::nuevo("volumen_2", "Silenciar", true);
        let deslizadores = gtk::Box::new(gtk::Orientation::Vertical, 4);
        deslizadores.add_css_class("centro-deslizadores");
        deslizadores.append(&brillo.fila);
        deslizadores.append(&volumen.fila);

        let principal = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let cuerpo = gtk::Box::new(gtk::Orientation::Vertical, 18);
        cuerpo.add_css_class("centro-cuerpo");
        cuerpo.append(&mosaicos);
        cuerpo.append(&deslizadores);
        principal.append(&cuerpo);

        // El pie: batería a la izquierda; configuración y apagar a la derecha
        let pie = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        pie.add_css_class("centro-pie");
        let bateria_icono = iconos::imagen("bateria_4", 16);
        let bateria_texto = gtk::Label::new(None);
        let bateria = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        bateria.add_css_class("centro-bateria");
        bateria.append(&bateria_icono);
        bateria.append(&bateria_texto);
        bateria.set_visible(false);
        pie.append(&bateria);
        let espacio = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        espacio.set_hexpand(true);
        pie.append(&espacio);
        let configuracion = iconos::boton("configuracion", "Configuración");
        let apagar = iconos::boton("apagar", "Inicio/Apagado");
        pie.append(&configuracion);
        pie.append(&apagar);
        principal.append(&pie);
        paginas.add_named(&principal, Some("principal"));

        // ── Página de Wi-Fi ──
        let wifi_interruptor = gtk::Switch::builder().valign(gtk::Align::Center).build();
        let wifi_lista = lista();
        let wifi_aviso = aviso();
        let wifi_actualizar = iconos::boton("actualizar", "Buscar redes");
        let (pagina_wifi, wifi_volver) =
            subpagina("Wi-Fi", &[wifi_actualizar.upcast_ref(), wifi_interruptor.upcast_ref()], &wifi_aviso, &wifi_lista);
        paginas.add_named(&pagina_wifi, Some("wifi"));

        // ── Página de Bluetooth ──
        let bt_interruptor = gtk::Switch::builder().valign(gtk::Align::Center).build();
        let bt_lista = lista();
        let bt_aviso = aviso();
        let (pagina_bt, bt_volver) = subpagina("Bluetooth", &[bt_interruptor.upcast_ref()], &bt_aviso, &bt_lista);
        let bt_buscar = gtk::Button::with_label("Buscar dispositivos");
        bt_buscar.add_css_class("boton-secundario");
        bt_buscar.add_css_class("centro-boton-pie");
        pagina_bt.append(&bt_buscar);
        paginas.add_named(&pagina_bt, Some("bluetooth"));

        // ── Página de sonido ──
        let salidas = lista();
        let entradas = lista();
        let microfono = Deslizador::nuevo("microfono", "Silenciar micrófono", false);
        let sonido = gtk::Box::new(gtk::Orientation::Vertical, 0);
        // El volumen de cada app que está sonando
        sonido.append(&titulo_seccion("Aplicaciones"));
        let mezclador = crate::sonido::mezclador();
        mezclador.add_css_class("centro-mezclador");
        sonido.append(&mezclador);
        sonido.append(&titulo_seccion("Salida"));
        sonido.append(&salidas);
        sonido.append(&titulo_seccion("Entrada"));
        microfono.fila.add_css_class("centro-microfono");
        sonido.append(&microfono.fila);
        sonido.append(&entradas);
        let mas_sonido = gtk::Button::with_label("Más opciones de sonido");
        mas_sonido.add_css_class("boton-secundario");
        mas_sonido.add_css_class("centro-boton-pie");
        let (pagina_sonido, sonido_volver) = subpagina("Sonido", &[], &aviso(), &sonido);
        pagina_sonido.append(&mas_sonido);
        paginas.add_named(&pagina_sonido, Some("sonido"));

        // ── Página de apagar ──
        let opciones = lista();
        let mut acciones = vec![
            ("bloquear", "candado", "Bloquear"),
            ("suspend", "luna", "Suspender"),
            ("reboot", "reiniciar", "Reiniciar"),
            ("poweroff", "apagar", "Apagar"),
            ("salir", "cerrar_sesion", "Cerrar sesión"),
        ];
        // Con un Windows en el equipo: reiniciar directamente en él
        if hay_windows() {
            acciones.insert(3, ("windows", "ventana", "Reiniciar en Windows"));
        }
        for (clave, icono, nombre) in acciones {
            let fila = gtk::Box::new(gtk::Orientation::Horizontal, 14);
            fila.add_css_class("centro-fila-cabeza");
            fila.append(&iconos::imagen(icono, 18));
            fila.append(&gtk::Label::new(Some(nombre)));
            let hijo = gtk::ListBoxRow::builder().child(&fila).build();
            hijo.set_widget_name(clave);
            opciones.append(&hijo);
        }
        let apagar_aviso = aviso();
        let (pagina_apagar, apagar_volver) = subpagina("Inicio/Apagado", &[], &apagar_aviso, &opciones);
        paginas.add_named(&pagina_apagar, Some("apagar"));

        let centro = Centro {
            i: Rc::new(Interior {
                ventana,
                panel,
                paginas,
                canal,
                personalizar,
                activo_alguna_vez: Cell::new(false),
                bandeja,
                iconos_bandeja,
                cuerpo,
                bandeja_red,
                bandeja_volumen,
                bandeja_bateria,
                wifi,
                bluetooth,
                avion,
                oscuro,
                ahorro,
                brillo,
                volumen,
                bateria,
                bateria_icono,
                bateria_texto,
                wifi_interruptor,
                wifi_lista,
                wifi_aviso,
                wifi_ocupado: Cell::new(false),
                bt_interruptor,
                bt_lista,
                bt_aviso,
                bt_buscar,
                bt_ocupado: Cell::new(false),
                bt_buscando: Cell::new(false),
                salidas,
                entradas,
                microfono,
                apagar_aviso,
                estado: RefCell::new(Estado::default()),
                refrescando: Cell::new(false),
                bloqueo: Cell::new(false),
                toque_volumen: Cell::new(None),
                envio_volumen: Rc::default(),
                envio_microfono: Rc::default(),
                envio_brillo: Rc::default(),
            }),
        };

        centro.conectar_principal(&configuracion, &apagar);
        centro.conectar_wifi(&wifi_actualizar);
        centro.conectar_bluetooth();
        centro.conectar_sonido();
        mas_sonido.connect_clicked({
            let yo = centro.clone();
            move |_| {
                yo.cerrar();
                yo.i.personalizar.mostrar(Pagina::Sonido);
            }
        });
        centro.conectar_apagar(&opciones);
        for volver in [wifi_volver, bt_volver, sonido_volver, apagar_volver] {
            let yo = centro.clone();
            volver.connect_clicked(move |_| yo.ir("principal"));
        }
        centro.conectar_ventana();
        centro.vigilar();
        centro
    }

    /// Los iconos de la barra de tareas (abren y cierran el centro).
    pub fn bandeja(&self) -> gtk::Button {
        self.i.bandeja.clone()
    }

    /// Los USB conectados: su sección arriba del todo y su icono en la bandeja.
    pub fn anadir_unidades(&self, unidades: &crate::unidades::Unidades) {
        let seccion = unidades.seccion();
        self.i.cuerpo.prepend(&seccion);
        self.i.iconos_bandeja.prepend(&unidades.icono_bandeja());
        let yo = self.clone();
        seccion.connect_visible_notify(move |_| yo.ajustar_tamano());
    }

    pub fn alternar(&self) {
        if self.i.ventana.is_visible() && self.i.panel.has_css_class("abierto") {
            self.cerrar();
        } else {
            self.abrir();
        }
    }

    fn abrir(&self) {
        self.i.activo_alguna_vez.set(false);
        self.i.paginas.set_transition_type(gtk::StackTransitionType::None);
        self.i.paginas.set_visible_child_name("principal");
        self.i.paginas.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
        self.i.apagar_aviso.set_visible(false);
        self.pintar();
        self.ajustar_tamano();
        self.i.ventana.present();
        self.i.bandeja.add_css_class("abierta");
        let panel = self.i.panel.clone();
        glib::timeout_add_local_once(Duration::from_millis(16), move || panel.add_css_class("abierto"));
        let yo = self.clone();
        glib::spawn_future_local(async move { yo.refrescar(true).await });
    }

    pub fn cerrar(&self) {
        if !self.i.panel.has_css_class("abierto") {
            return;
        }
        self.i.panel.remove_css_class("abierto");
        self.i.bandeja.remove_css_class("abierta");
        let ventana = self.i.ventana.clone();
        let panel = self.i.panel.clone();
        glib::timeout_add_local_once(TIEMPO_CIERRE, move || {
            if !panel.has_css_class("abierto") {
                ventana.set_visible(false);
            }
        });
    }

    fn abierto(&self) -> bool {
        self.i.panel.has_css_class("abierto")
    }

    /// Cambia de página (y carga lo que haga falta en ella).
    fn ir(&self, pagina: &str) {
        self.i.paginas.set_visible_child_name(pagina);
        // Si la página nueva es más pequeña, la ventana encoge al acabar el deslizamiento
        // (encoger antes aplastaría a la página que se va)
        self.ajustar_tras_desplegar();
        let yo = self.clone();
        match pagina {
            "wifi" => glib::spawn_future_local(async move {
                yo.recargar_wifi(false).await;
                yo.recargar_wifi(true).await;
            }),
            "bluetooth" => glib::spawn_future_local(async move {
                yo.recargar_bt().await;
                if yo.i.estado.borrow().bluetooth.encendido {
                    yo.buscar_bt().await;
                }
            }),
            "sonido" => glib::spawn_future_local(async move { yo.recargar_audio().await }),
            _ => return,
        };
    }

    /// La ventana se ajusta a lo que haya en la página (GTK solo la agranda por sí solo).
    fn ajustar_tamano(&self) {
        self.i.ventana.set_default_size(-1, -1);
    }

    /// Cuando termina una animación (desplegar una fila, cambiar de página), la ventana
    /// se ajusta a lo que haya.
    fn ajustar_tras_desplegar(&self) {
        let yo = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(230), move || yo.ajustar_tamano());
    }

    fn pagina(&self) -> String {
        self.i.paginas.visible_child_name().map(|n| n.to_string()).unwrap_or_default()
    }

    // ───────────────────────── Conexiones ─────────────────────────

    fn conectar_ventana(&self) {
        // Esc: volver a la página principal, o cerrar si ya estamos en ella
        let yo = self.clone();
        let teclas = gtk::EventControllerKey::new();
        teclas.set_propagation_phase(gtk::PropagationPhase::Capture);
        teclas.connect_key_pressed(move |_, tecla, _, _| {
            if tecla != gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            if yo.pagina() == "principal" {
                yo.cerrar();
            } else {
                yo.ir("principal");
            }
            glib::Propagation::Stop
        });
        self.i.ventana.add_controller(teclas);

        // Si pierde el teclado (clic fuera): cerrar
        let yo = self.clone();
        self.i.ventana.connect_is_active_notify(move |ventana| {
            if ventana.is_active() {
                yo.i.activo_alguna_vez.set(true);
            } else if yo.i.activo_alguna_vez.get() && ventana.is_visible() {
                yo.cerrar();
            }
        });

        // La bandeja: clic abre; la rueda sube y baja el volumen (como en Windows)
        let yo = self.clone();
        self.i.bandeja.connect_clicked(move |_| yo.alternar());
        let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let yo = self.clone();
        rueda.connect_scroll(move |_, _, dy| {
            let actual = yo.i.estado.borrow().volumen;
            if actual.disponible {
                let nivel = ((actual.nivel * 100.0).round() - dy.signum() * 5.0).clamp(0.0, 100.0) / 100.0;
                yo.cambiar_volumen(nivel);
            }
            glib::Propagation::Stop
        });
        self.i.bandeja.add_controller(rueda);

        // Si el tema cambia (aquí o desde Configuración), el mosaico de modo oscuro también
        let yo = self.clone();
        kaze_ui::tema::al_cambiar(move |_| yo.pintar());
    }

    fn conectar_principal(&self, configuracion: &gtk::Button, apagar: &gtk::Button) {
        // Wi-Fi: encender/apagar, y la flecha lleva a la lista de redes
        let yo = self.clone();
        self.i.wifi.boton.connect_clicked(move |_| {
            let red = yo.i.estado.borrow().red.clone();
            if red.hay_wifi() {
                yo.accion(s::encender_wifi(!red.wifi_encendido));
            }
        });
        let yo = self.clone();
        self.i.wifi.flecha.as_ref().unwrap().connect_clicked(move |_| yo.ir("wifi"));

        let yo = self.clone();
        self.i.bluetooth.boton.connect_clicked(move |_| {
            let bt = yo.i.estado.borrow().bluetooth.clone();
            if bt.disponible {
                yo.accion(s::encender_bluetooth(!bt.encendido));
            }
        });
        let yo = self.clone();
        self.i.bluetooth.flecha.as_ref().unwrap().connect_clicked(move |_| yo.ir("bluetooth"));

        let yo = self.clone();
        self.i.avion.boton.connect_clicked(move |_| {
            let (hay, activo) = yo.i.estado.borrow().avion;
            if hay {
                yo.accion(s::poner_avion(!activo));
            }
        });

        self.i.oscuro.boton.connect_clicked(|_| {
            let nuevo = if kaze_ui::tema::actual() == Tema::Oscuro { Tema::Claro } else { Tema::Oscuro };
            kaze_ui::tema::guardar(nuevo);
        });

        let yo = self.clone();
        self.i.ahorro.boton.connect_clicked(move |_| {
            let ahorrando = yo.i.estado.borrow().perfil.as_deref() == Some("power-saver");
            let perfil = if ahorrando { "balanced" } else { "power-saver" };
            yo.accion(async move { s::poner_perfil(perfil).await });
        });

        // Volumen: el deslizador, el botón de silencio y la flecha a la página de sonido
        let yo = self.clone();
        self.i.volumen.escala.connect_value_changed(move |escala| {
            if !yo.i.bloqueo.get() {
                yo.cambiar_volumen(escala.value() / 100.0);
            }
        });
        let yo = self.clone();
        self.i.volumen.boton.connect_clicked(move |_| {
            let actual = yo.i.estado.borrow().volumen;
            if actual.disponible {
                yo.i.estado.borrow_mut().volumen.silencio = !actual.silencio;
                yo.i.toque_volumen.set(Some(Instant::now()));
                yo.pintar();
                yo.accion(s::poner_silencio(s::SALIDA, !actual.silencio));
            }
        });
        let yo = self.clone();
        self.i.volumen.flecha.as_ref().unwrap().connect_clicked(move |_| yo.ir("sonido"));

        // Brillo
        let yo = self.clone();
        self.i.brillo.escala.connect_value_changed(move |escala| {
            if yo.i.bloqueo.get() {
                return;
            }
            let Some((nombre, _, maximo)) = yo.i.estado.borrow().brillo.clone() else { return };
            // Nunca del todo a 0: la pantalla se quedaría negra
            let valor = ((escala.value() / 100.0) * maximo as f64).round().max(1.0) as u32;
            if let Some(brillo) = yo.i.estado.borrow_mut().brillo.as_mut() {
                brillo.1 = valor;
            }
            yo.i.envio_brillo.pedir(valor, move |valor| {
                let nombre = nombre.clone();
                async move {
                    let _ = s::poner_brillo(&nombre, valor).await;
                }
            });
        });

        let yo = self.clone();
        configuracion.connect_clicked(move |_| {
            yo.cerrar();
            yo.i.personalizar.mostrar(Pagina::Colores);
        });
        let yo = self.clone();
        apagar.connect_clicked(move |_| yo.ir("apagar"));
    }

    fn conectar_wifi(&self, actualizar: &gtk::Button) {
        let yo = self.clone();
        self.i.wifi_interruptor.connect_active_notify(move |interruptor| {
            if yo.i.bloqueo.get() {
                return;
            }
            let encender = interruptor.is_active();
            let yo = yo.clone();
            glib::spawn_future_local(async move {
                let _ = s::encender_wifi(encender).await;
                yo.refrescar(true).await;
                yo.recargar_wifi(encender).await;
            });
        });
        let yo = self.clone();
        actualizar.connect_clicked(move |_| {
            let yo = yo.clone();
            glib::spawn_future_local(async move { yo.recargar_wifi(true).await });
        });
        // Clic en una red: se despliegan sus opciones (y se pliegan las demás)
        let yo = self.clone();
        self.i.wifi_lista.connect_row_activated(move |lista, fila| {
            desplegar(lista, fila);
            yo.ajustar_tras_desplegar();
        });
    }

    fn conectar_bluetooth(&self) {
        let yo = self.clone();
        self.i.bt_interruptor.connect_active_notify(move |interruptor| {
            if yo.i.bloqueo.get() {
                return;
            }
            let encender = interruptor.is_active();
            let yo = yo.clone();
            glib::spawn_future_local(async move {
                let _ = s::encender_bluetooth(encender).await;
                yo.refrescar(true).await;
                yo.recargar_bt().await;
                if encender {
                    yo.buscar_bt().await;
                }
            });
        });
        let yo = self.clone();
        self.i.bt_buscar.connect_clicked(move |_| {
            let yo = yo.clone();
            glib::spawn_future_local(async move { yo.buscar_bt().await });
        });
        let yo = self.clone();
        self.i.bt_lista.connect_row_activated(move |lista, fila| {
            desplegar(lista, fila);
            yo.ajustar_tras_desplegar();
        });
    }

    fn conectar_sonido(&self) {
        let yo = self.clone();
        self.i.microfono.escala.connect_value_changed(move |escala| {
            if yo.i.bloqueo.get() {
                return;
            }
            yo.i.envio_microfono.pedir(escala.value() / 100.0, |nivel| async move {
                let _ = s::poner_volumen(s::ENTRADA, nivel).await;
            });
        });
        let yo = self.clone();
        self.i.microfono.boton.connect_clicked(move |_| {
            let yo = yo.clone();
            glib::spawn_future_local(async move {
                let actual = s::leer_volumen(s::ENTRADA).await;
                let _ = s::poner_silencio(s::ENTRADA, !actual.silencio).await;
                yo.recargar_audio().await;
            });
        });
        // Elegir por dónde suena (o por dónde se escucha)
        for lista in [&self.i.salidas, &self.i.entradas] {
            let yo = self.clone();
            lista.connect_row_activated(move |_, fila| {
                let Ok(id) = fila.widget_name().parse::<u32>() else { return };
                let yo = yo.clone();
                glib::spawn_future_local(async move {
                    let _ = s::elegir_audio(id).await;
                    yo.recargar_audio().await;
                    yo.refrescar(false).await;
                });
            });
        }
    }

    fn conectar_apagar(&self, opciones: &gtk::ListBox) {
        let yo = self.clone();
        opciones.connect_row_activated(move |_, fila| {
            let clave = fila.widget_name().to_string();
            if clave == "salir" {
                yo.i.canal.enviar(&Orden::CerrarSesion);
                return;
            }
            if clave == "bloquear" {
                yo.cerrar();
                yo.i.canal.enviar(&Orden::Bloquear);
                return;
            }
            if clave == "windows" {
                // El próximo arranque, Windows (lo hace kaze-windows.service) y a reiniciar
                let _ = std::process::Command::new("systemctl")
                    .args(["start", "--no-block", "kaze-windows.service"])
                    .spawn()
                    .map(|mut hijo| std::thread::spawn(move || hijo.wait()));
                yo.cerrar();
                return;
            }
            let yo = yo.clone();
            glib::spawn_future_local(async move {
                if let Err(error) = s::sistema(&clave).await {
                    yo.i.apagar_aviso.set_text(&format!("No se ha podido: {error}"));
                    yo.i.apagar_aviso.set_visible(true);
                } else {
                    yo.cerrar();
                }
            });
        });
    }

    // ───────────────────────── Estado ─────────────────────────

    /// Mira cómo está todo cada pocos segundos (más a menudo con el centro abierto).
    fn vigilar(&self) {
        let yo = self.clone();
        glib::spawn_future_local(async move {
            loop {
                let abierto = yo.abierto();
                yo.refrescar(abierto).await;
                // Con una página abierta, su lista también se mantiene al día
                if abierto {
                    match yo.pagina().as_str() {
                        "wifi" => yo.recargar_wifi(false).await,
                        "bluetooth" if !yo.i.bt_buscando.get() => yo.recargar_bt().await,
                        _ => {}
                    }
                }
                let espera = if yo.abierto() { REPASO_ABIERTO } else { REPASO_CERRADO };
                glib::timeout_future_seconds(espera).await;
            }
        });
    }

    /// Lee el estado del sistema. `completo`: también lo que solo sale con el centro abierto.
    async fn refrescar(&self, completo: bool) {
        if self.i.refrescando.replace(true) {
            return;
        }
        let red = s::leer_red().await;
        let volumen = s::leer_volumen(s::SALIDA).await;
        let extra = if completo {
            Some((s::leer_bluetooth().await, s::leer_avion().await, s::leer_perfil().await))
        } else {
            None
        };
        {
            let mut estado = self.i.estado.borrow_mut();
            estado.red = red;
            // Si acabas de mover el volumen, no lo pisamos con un valor viejo
            let tocado = self.i.toque_volumen.get().is_some_and(|t| t.elapsed() < RESPETAR_TOQUE);
            if !tocado && !self.i.envio_volumen.enviando.get() {
                estado.volumen = volumen;
            } else {
                estado.volumen.disponible = volumen.disponible;
            }
            estado.bateria = s::leer_bateria();
            estado.brillo = s::leer_brillo();
            if let Some((bluetooth, avion, perfil)) = extra {
                estado.bluetooth = bluetooth;
                estado.avion = avion;
                estado.perfil = perfil;
            }
        }
        self.i.refrescando.set(false);
        self.pintar();
    }

    /// Hace algo en el sistema y, al terminar, vuelve a mirar cómo ha quedado todo.
    fn accion(&self, tarea: impl Future<Output = Result<String, String>> + 'static) {
        let yo = self.clone();
        glib::spawn_future_local(async move {
            if let Err(error) = tarea.await {
                eprintln!("Kaze: centro de control: {error}");
            }
            yo.refrescar(true).await;
        });
    }

    fn cambiar_volumen(&self, nivel: f64) {
        self.i.toque_volumen.set(Some(Instant::now()));
        let silenciado = {
            let mut estado = self.i.estado.borrow_mut();
            let silenciado = estado.volumen.silencio && nivel > 0.0;
            estado.volumen.nivel = nivel;
            // Al subir el volumen, se quita el silencio (como en Windows)
            if silenciado {
                estado.volumen.silencio = false;
            }
            silenciado
        };
        self.pintar();
        self.i.envio_volumen.pedir(nivel, move |nivel| async move {
            if silenciado {
                let _ = s::poner_silencio(s::SALIDA, false).await;
            }
            let _ = s::poner_volumen(s::SALIDA, nivel).await;
        });
    }

    // ───────────────────────── Pintar ─────────────────────────

    /// Pone la barra y la página principal tal como está el estado.
    fn pintar(&self) {
        let i = &self.i;
        let estado = i.estado.borrow();
        i.bloqueo.set(true);

        // La bandeja de la barra
        iconos::poner(&i.bandeja_red, &estado.red.icono());
        iconos::poner(&i.bandeja_volumen, &estado.volumen.icono());
        if let Some(bateria) = estado.bateria {
            iconos::poner(&i.bandeja_bateria, &bateria.icono());
        }
        i.bandeja_bateria.set_visible(estado.bateria.is_some());
        let mut ayuda = vec![estado.red.descripcion()];
        if estado.volumen.disponible {
            let silencio = if estado.volumen.silencio { " (silenciado)" } else { "" };
            ayuda.push(format!("Volumen: {} %{silencio}", estado.volumen.porcentaje()));
        }
        if let Some(bateria) = estado.bateria {
            ayuda.push(bateria.descripcion());
        }
        i.bandeja.set_tooltip_text(Some(&ayuda.join("\n")));

        // Wi-Fi (o el cable, si no hay tarjeta wifi)
        let red = &estado.red;
        if red.hay_wifi() {
            let nombre = red.wifi.clone().unwrap_or_else(|| "Wi-Fi".into());
            let icono = if red.wifi_encendido { red.icono() } else { "wifi_no".into() };
            let icono = if icono == "ethernet" { "wifi_0".into() } else { icono };
            i.wifi.poner(red.wifi_encendido, &icono, &nombre, true, true);
        } else if red.cable {
            i.wifi.poner(true, "ethernet", "Ethernet", false, false);
        } else {
            let nombre = if red.disponible { "Sin conexión" } else { "Red" };
            i.wifi.poner(false, "red_no", nombre, false, false);
        }
        i.wifi_interruptor.set_active(red.wifi_encendido);
        i.wifi_interruptor.set_sensitive(red.hay_wifi());

        // Bluetooth
        let bt = &estado.bluetooth;
        let nombre_bt = bt.conectados.first().cloned().unwrap_or_else(|| "Bluetooth".into());
        // Hasta saber si hay adaptador, sale apagado (mejor que encenderse y apagarse después)
        i.bluetooth.poner(bt.encendido, "bluetooth", &nombre_bt, bt.disponible, bt.disponible);
        i.bt_interruptor.set_active(bt.encendido);
        i.bt_interruptor.set_sensitive(bt.disponible);
        i.bt_buscar.set_sensitive(bt.encendido && !i.bt_buscando.get());

        // Modo avión, modo oscuro y ahorro de energía
        let (hay_antenas, avion) = estado.avion;
        i.avion.poner(avion, "avion", "Modo avión", hay_antenas, false);
        let oscuro = kaze_ui::tema::actual() == Tema::Oscuro;
        i.oscuro.poner(oscuro, "luna", "Modo oscuro", true, false);
        i.ahorro.caja.set_visible(estado.perfil.is_some());
        i.ahorro.poner(estado.perfil.as_deref() == Some("power-saver"), "hoja", "Ahorro de energía", true, false);

        // Volumen
        let volumen = estado.volumen;
        iconos::poner(&i.volumen.icono, &volumen.icono());
        i.volumen.boton.set_tooltip_text(Some(if volumen.silencio { "Activar sonido" } else { "Silenciar" }));
        i.volumen.escala.set_sensitive(volumen.disponible);
        i.volumen.boton.set_sensitive(volumen.disponible);
        let tocando = i.toque_volumen.get().is_some_and(|t| t.elapsed() < RESPETAR_TOQUE);
        if !tocando || (i.volumen.escala.value() - volumen.nivel * 100.0).abs() > 0.5 {
            i.volumen.escala.set_value(volumen.nivel * 100.0);
        }
        i.volumen.porcentaje.set_text(&if volumen.disponible { volumen.porcentaje().to_string() } else { "–".into() });

        // Brillo (solo en portátiles)
        i.brillo.fila.set_visible(estado.brillo.is_some());
        if let Some((_, actual, maximo)) = &estado.brillo
            && !i.envio_brillo.enviando.get()
        {
            let porcentaje = *actual as f64 * 100.0 / *maximo as f64;
            i.brillo.escala.set_value(porcentaje);
            i.brillo.porcentaje.set_text(&format!("{}", porcentaje.round()));
        }

        // Batería
        i.bateria.set_visible(estado.bateria.is_some());
        if let Some(bateria) = estado.bateria {
            iconos::poner(&i.bateria_icono, &bateria.icono());
            let texto = if bateria.cargando && bateria.porcentaje < 100 {
                format!("{} % · cargando", bateria.porcentaje)
            } else {
                format!("{} %", bateria.porcentaje)
            };
            i.bateria_texto.set_text(&texto);
        }

        i.bloqueo.set(false);
    }

    // ───────────────────────── Wi-Fi ─────────────────────────

    /// Vuelve a pintar la lista de redes. Con `buscar`, la tarjeta mira otra vez.
    async fn recargar_wifi(&self, buscar: bool) {
        let red = self.i.estado.borrow().red.clone();
        if !red.hay_wifi() {
            vaciar(&self.i.wifi_lista);
            let texto = if red.disponible {
                "No se ha encontrado ninguna tarjeta wifi."
            } else {
                "No se puede hablar con el gestor de red (NetworkManager)."
            };
            mostrar_aviso(&self.i.wifi_aviso, Some(texto));
            return;
        }
        if !red.wifi_encendido {
            vaciar(&self.i.wifi_lista);
            mostrar_aviso(&self.i.wifi_aviso, Some("El Wi-Fi está desactivado."));
            return;
        }
        if self.i.wifi_lista.first_child().is_none() {
            mostrar_aviso(&self.i.wifi_aviso, Some("Buscando redes…"));
        }
        let redes = s::redes_wifi(buscar).await;
        // Si estás escribiendo una contraseña o conectando, no te movemos la lista
        if self.i.wifi_ocupado.get() || desplegada(&self.i.wifi_lista) {
            return;
        }
        if redes.is_empty() {
            mostrar_aviso(&self.i.wifi_aviso, Some(if buscar { "No se encuentra ninguna red." } else { "Buscando redes…" }));
        } else {
            mostrar_aviso(&self.i.wifi_aviso, None);
        }
        vaciar(&self.i.wifi_lista);
        for red in redes {
            self.i.wifi_lista.append(&self.fila_wifi(red));
        }
        self.ajustar_tamano();
    }

    fn fila_wifi(&self, red: s::RedWifi) -> gtk::ListBoxRow {
        let detalle = match (red.conectada, red.conocida, red.segura) {
            (true, _, true) => "Conectado, segura",
            (true, _, false) => "Conectado, abierta",
            (false, true, _) => "Guardada",
            (false, false, true) => "Segura",
            (false, false, false) => "Abierta",
        };
        let icono = format!("wifi_{}", s::nivel_senal(red.senal));
        let fila = Fila::nueva(&icono, &red.nombre, detalle, red.segura.then_some("candado"));
        if red.conectada {
            fila.fila.add_css_class("conectada");
        }

        // La contraseña: solo se pide si hace falta
        let contrasena = gtk::PasswordEntry::builder()
            .placeholder_text("Contraseña de la red")
            .show_peek_icon(true)
            .hexpand(true)
            .build();
        contrasena.add_css_class("kaze-entrada");
        contrasena.set_visible(red.segura && !red.conocida && !red.conectada);
        fila.acciones.append(&contrasena);

        let botones = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        botones.set_halign(gtk::Align::End);
        fila.acciones.append(&botones);

        if red.conocida || red.conectada {
            let olvidar = gtk::Button::with_label("Olvidar");
            olvidar.add_css_class("boton-secundario");
            let yo = self.clone();
            let nombre = red.nombre.clone();
            olvidar.connect_clicked(move |_| {
                let yo = yo.clone();
                let nombre = nombre.clone();
                glib::spawn_future_local(async move {
                    let _ = s::olvidar_wifi(&nombre).await;
                    yo.refrescar(true).await;
                    yo.recargar_wifi(false).await;
                });
            });
            botones.append(&olvidar);
        }

        let principal = gtk::Button::with_label(if red.conectada { "Desconectar" } else { "Conectar" });
        principal.add_css_class(if red.conectada { "boton-secundario" } else { "boton-principal" });
        botones.append(&principal);

        let yo = self.clone();
        let detalle = fila.detalle.clone();
        let acciones = fila.acciones.clone();
        let entrada = contrasena.clone();
        let conectar = Rc::new(move || {
            if red.conectada {
                let Some(dispositivo) = yo.i.estado.borrow().red.dispositivo_wifi.clone() else { return };
                let yo = yo.clone();
                glib::spawn_future_local(async move {
                    let _ = s::desconectar_wifi(&dispositivo).await;
                    yo.refrescar(true).await;
                    yo.recargar_wifi(false).await;
                });
                return;
            }
            let clave = entrada.text().to_string();
            if entrada.is_visible() && clave.chars().count() < 8 {
                detalle.set_text("La contraseña tiene que tener al menos 8 caracteres");
                detalle.add_css_class("error");
                entrada.grab_focus();
                return;
            }
            let clave = entrada.is_visible().then_some(clave);
            yo.i.wifi_ocupado.set(true);
            detalle.remove_css_class("error");
            detalle.set_text("Conectando…");
            acciones.set_sensitive(false);
            let (yo, detalle, acciones, entrada, nombre, conocida) =
                (yo.clone(), detalle.clone(), acciones.clone(), entrada.clone(), red.nombre.clone(), red.conocida);
            glib::spawn_future_local(async move {
                let resultado = s::conectar_wifi(&nombre, clave.as_deref(), conocida).await;
                yo.i.wifi_ocupado.set(false);
                acciones.set_sensitive(true);
                match resultado {
                    Ok(_) => {
                        yo.refrescar(true).await;
                        cerrar_desplegadas(&yo.i.wifi_lista);
                        yo.recargar_wifi(false).await;
                    }
                    Err(error) => {
                        detalle.add_css_class("error");
                        if s::falta_contrasena(&error) {
                            detalle.set_text("La contraseña no es correcta");
                            entrada.set_visible(true);
                            entrada.set_text("");
                            entrada.grab_focus();
                        } else {
                            eprintln!("Kaze: wifi: {error}");
                            detalle.set_text("No se ha podido conectar");
                        }
                    }
                }
            });
        });
        let conectar_boton = conectar.clone();
        principal.connect_clicked(move |_| conectar_boton());
        contrasena.connect_activate(move |_| conectar());
        fila.fila
    }

    // ───────────────────────── Bluetooth ─────────────────────────

    async fn recargar_bt(&self) {
        let bt = self.i.estado.borrow().bluetooth.clone();
        if !bt.disponible {
            vaciar(&self.i.bt_lista);
            mostrar_aviso(&self.i.bt_aviso, Some("No se ha encontrado ningún adaptador bluetooth."));
            return;
        }
        if !bt.encendido {
            vaciar(&self.i.bt_lista);
            mostrar_aviso(&self.i.bt_aviso, Some("El Bluetooth está desactivado."));
            return;
        }
        let dispositivos = s::dispositivos_bt().await;
        if self.i.bt_ocupado.get() || desplegada(&self.i.bt_lista) {
            return;
        }
        if dispositivos.is_empty() {
            let texto = if self.i.bt_buscando.get() { "Buscando dispositivos…" } else { "No hay dispositivos cerca." };
            mostrar_aviso(&self.i.bt_aviso, Some(texto));
        } else {
            mostrar_aviso(&self.i.bt_aviso, None);
        }
        vaciar(&self.i.bt_lista);
        for dispositivo in dispositivos {
            self.i.bt_lista.append(&self.fila_bt(dispositivo));
        }
        self.ajustar_tamano();
    }

    async fn buscar_bt(&self) {
        if self.i.bt_buscando.replace(true) {
            return;
        }
        self.i.bt_buscar.set_sensitive(false);
        self.i.bt_buscar.set_label("Buscando…");
        // Mientras busca, la lista se va llenando
        let yo = self.clone();
        let busqueda = glib::spawn_future_local(async move { s::buscar_bt(BUSQUEDA_BT).await });
        for _ in 0..BUSQUEDA_BT / 2 {
            glib::timeout_future_seconds(2).await;
            self.recargar_bt().await;
        }
        let _ = busqueda.await;
        yo.i.bt_buscando.set(false);
        yo.i.bt_buscar.set_label("Buscar dispositivos");
        yo.i.bt_buscar.set_sensitive(yo.i.estado.borrow().bluetooth.encendido);
        yo.recargar_bt().await;
    }

    fn fila_bt(&self, dispositivo: s::DispositivoBt) -> gtk::ListBoxRow {
        let detalle = match (dispositivo.conectado, dispositivo.emparejado, dispositivo.bateria) {
            (true, _, Some(bateria)) => format!("Conectado · {bateria} % de batería"),
            (true, _, None) => "Conectado".into(),
            (false, true, _) => "Emparejado".into(),
            (false, false, _) => "Disponible para emparejar".into(),
        };
        let fila = Fila::nueva(dispositivo.icono(), &dispositivo.nombre, &detalle, None);
        if dispositivo.conectado {
            fila.fila.add_css_class("conectada");
        }
        let botones = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        botones.set_halign(gtk::Align::End);
        fila.acciones.append(&botones);

        if dispositivo.emparejado {
            let olvidar = gtk::Button::with_label("Olvidar");
            olvidar.add_css_class("boton-secundario");
            let yo = self.clone();
            let direccion = dispositivo.direccion.clone();
            olvidar.connect_clicked(move |_| {
                let yo = yo.clone();
                let direccion = direccion.clone();
                glib::spawn_future_local(async move {
                    let _ = s::olvidar_bt(&direccion).await;
                    yo.refrescar(true).await;
                    yo.recargar_bt().await;
                });
            });
            botones.append(&olvidar);
        }
        let texto = match (dispositivo.conectado, dispositivo.emparejado) {
            (true, _) => "Desconectar",
            (false, true) => "Conectar",
            (false, false) => "Emparejar",
        };
        let principal = gtk::Button::with_label(texto);
        principal.add_css_class(if dispositivo.conectado { "boton-secundario" } else { "boton-principal" });
        botones.append(&principal);

        let yo = self.clone();
        let detalle_etiqueta = fila.detalle.clone();
        let acciones = fila.acciones.clone();
        principal.connect_clicked(move |_| {
            yo.i.bt_ocupado.set(true);
            acciones.set_sensitive(false);
            detalle_etiqueta.remove_css_class("error");
            detalle_etiqueta.set_text(match (dispositivo.conectado, dispositivo.emparejado) {
                (true, _) => "Desconectando…",
                (false, true) => "Conectando…",
                (false, false) => "Emparejando…",
            });
            let (yo, detalle_etiqueta, acciones, dispositivo) =
                (yo.clone(), detalle_etiqueta.clone(), acciones.clone(), dispositivo.clone());
            glib::spawn_future_local(async move {
                let resultado = if dispositivo.conectado {
                    s::desconectar_bt(&dispositivo.direccion).await
                } else {
                    s::conectar_bt(&dispositivo).await
                };
                yo.i.bt_ocupado.set(false);
                acciones.set_sensitive(true);
                match resultado {
                    Ok(_) => {
                        yo.refrescar(true).await;
                        cerrar_desplegadas(&yo.i.bt_lista);
                        yo.recargar_bt().await;
                    }
                    Err(error) => {
                        eprintln!("Kaze: bluetooth: {error}");
                        detalle_etiqueta.add_css_class("error");
                        detalle_etiqueta.set_text(if dispositivo.emparejado {
                            "No se ha podido conectar"
                        } else {
                            "No se ha podido emparejar"
                        });
                    }
                }
            });
        });
        fila.fila
    }

    // ───────────────────────── Sonido ─────────────────────────

    async fn recargar_audio(&self) {
        let (salidas, entradas) = s::dispositivos_audio().await;
        let microfono = s::leer_volumen(s::ENTRADA).await;
        for (lista, dispositivos, vacio, es_entrada) in [
            (&self.i.salidas, &salidas, "No hay ninguna salida de sonido.", false),
            (&self.i.entradas, &entradas, "No hay ningún micrófono.", true),
        ] {
            vaciar(lista);
            if dispositivos.is_empty() {
                let aviso = aviso();
                aviso.set_text(vacio);
                aviso.set_visible(true);
                let fila = gtk::ListBoxRow::builder().child(&aviso).activatable(false).selectable(false).build();
                lista.append(&fila);
            }
            for dispositivo in dispositivos {
                let es_auricular = ["head", "auricular", "airpods", "buds", "wh-", "wf-"]
                    .iter()
                    .any(|p| dispositivo.nombre.to_lowercase().contains(p));
                let icono = if es_entrada {
                    "microfono"
                } else if es_auricular {
                    "auriculares"
                } else {
                    "volumen_2"
                };
                let fila = gtk::Box::new(gtk::Orientation::Horizontal, 14);
                fila.add_css_class("centro-fila-cabeza");
                fila.append(&iconos::imagen(icono, 18));
                let nombre = gtk::Label::builder()
                    .label(dispositivo.nombre.as_str())
                    .xalign(0.0)
                    .hexpand(true)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .build();
                fila.append(&nombre);
                let marca = iconos::imagen("marca", 16);
                marca.set_opacity(if dispositivo.predeterminado { 1.0 } else { 0.0 });
                fila.append(&marca);
                let hijo = gtk::ListBoxRow::builder().child(&fila).build();
                hijo.set_widget_name(&dispositivo.id.to_string());
                if dispositivo.predeterminado {
                    hijo.add_css_class("conectada");
                }
                lista.append(&hijo);
            }
        }
        self.ajustar_tamano();
        self.i.bloqueo.set(true);
        self.i.microfono.fila.set_sensitive(microfono.disponible);
        self.i.microfono.escala.set_value(microfono.nivel * 100.0);
        self.i.microfono.porcentaje.set_text(&microfono.porcentaje().to_string());
        iconos::poner(
            &self.i.microfono.icono,
            if microfono.silencio || !microfono.disponible { "volumen_mute" } else { "microfono" },
        );
        self.i.bloqueo.set(false);
    }
}

// ───────────────────────── Piezas ─────────────────────────

/// Uno de los botones grandes (Wi-Fi, Bluetooth…): una pastilla que se enciende y
/// apaga, con su nombre debajo. Algunos tienen una flecha que lleva a su página.
#[derive(Clone)]
struct Mosaico {
    caja: gtk::Box,
    pastilla: gtk::Box,
    boton: gtk::Button,
    flecha: Option<gtk::Button>,
    icono: gtk::Image,
    nombre: gtk::Label,
}

impl Mosaico {
    fn nuevo(icono: &str, nombre: &str, con_flecha: bool) -> Self {
        let caja = gtk::Box::new(gtk::Orientation::Vertical, 6);
        caja.add_css_class("mosaico");
        let pastilla = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        pastilla.add_css_class("mosaico-pastilla");
        let imagen = iconos::imagen(icono, 18);
        let contenido = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        contenido.set_halign(gtk::Align::Center);
        contenido.append(&imagen);
        let boton = gtk::Button::builder().child(&contenido).hexpand(true).tooltip_text(nombre).build();
        boton.add_css_class("mosaico-boton");
        pastilla.append(&boton);
        let flecha = con_flecha.then(|| {
            let flecha = gtk::Button::builder().child(&iconos::envuelto("chevron", 14)).build();
            flecha.add_css_class("mosaico-flecha");
            flecha.set_tooltip_text(Some(&format!("Opciones de {nombre}")));
            pastilla.append(&flecha);
            flecha
        });
        let etiqueta = gtk::Label::builder()
            .label(nombre)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(12)
            .build();
        etiqueta.add_css_class("mosaico-nombre");
        caja.append(&pastilla);
        caja.append(&etiqueta);
        Mosaico {
            caja,
            pastilla,
            boton,
            flecha,
            icono: imagen,
            nombre: etiqueta,
        }
    }

    fn poner(&self, activo: bool, icono: &str, nombre: &str, disponible: bool, flecha: bool) {
        iconos::poner(&self.icono, icono);
        self.nombre.set_text(nombre);
        if activo {
            self.pastilla.add_css_class("activo");
            self.pastilla.add_css_class("sobre-acento");
        } else {
            self.pastilla.remove_css_class("activo");
            self.pastilla.remove_css_class("sobre-acento");
        }
        self.caja.set_sensitive(disponible);
        self.caja.set_tooltip_text((!disponible).then_some("No disponible en este equipo"));
        if let Some(boton) = &self.flecha {
            boton.set_visible(flecha);
        }
        if flecha {
            self.pastilla.remove_css_class("sin-flecha");
        } else {
            self.pastilla.add_css_class("sin-flecha");
        }
    }
}

/// Un deslizador con su icono (que también es un botón) y el número.
#[derive(Clone)]
struct Deslizador {
    fila: gtk::Box,
    boton: gtk::Button,
    icono: gtk::Image,
    escala: gtk::Scale,
    porcentaje: gtk::Label,
    flecha: Option<gtk::Button>,
}

impl Deslizador {
    fn nuevo(icono: &str, ayuda: &str, con_flecha: bool) -> Self {
        let fila = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        fila.add_css_class("deslizador");
        let imagen = iconos::imagen(icono, 18);
        let contenido = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        contenido.append(&imagen);
        let boton = gtk::Button::builder().child(&contenido).tooltip_text(ayuda).build();
        boton.add_css_class("kaze-boton-icono");
        boton.add_css_class("deslizador-icono");
        let escala = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        escala.set_hexpand(true);
        escala.set_draw_value(false);
        escala.set_increments(2.0, 10.0);
        let porcentaje = gtk::Label::new(Some("0"));
        porcentaje.add_css_class("deslizador-valor");
        porcentaje.set_width_chars(3);
        porcentaje.set_xalign(1.0);
        let actualizar = porcentaje.clone();
        escala.connect_value_changed(move |escala| actualizar.set_text(&escala.value().round().to_string()));
        fila.append(&boton);
        fila.append(&escala);
        fila.append(&porcentaje);
        let flecha = con_flecha.then(|| {
            let flecha = iconos::boton("chevron", "Salida de sonido");
            fila.append(&flecha);
            flecha
        });
        Deslizador {
            fila,
            boton,
            icono: imagen,
            escala,
            porcentaje,
            flecha,
        }
    }
}

/// Una fila de una lista (red, dispositivo…) que al pulsarla despliega sus botones.
struct Fila {
    fila: gtk::ListBoxRow,
    detalle: gtk::Label,
    acciones: gtk::Box,
}

impl Fila {
    fn nueva(icono: &str, titulo: &str, detalle: &str, extra: Option<&str>) -> Self {
        let caja = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let cabeza = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        cabeza.add_css_class("centro-fila-cabeza");
        cabeza.append(&iconos::imagen(icono, 18));
        let textos = gtk::Box::new(gtk::Orientation::Vertical, 1);
        textos.set_hexpand(true);
        textos.set_valign(gtk::Align::Center);
        let nombre = gtk::Label::builder()
            .label(titulo)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        nombre.add_css_class("centro-fila-nombre");
        let detalle = gtk::Label::builder()
            .label(detalle)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        detalle.add_css_class("centro-fila-detalle");
        textos.append(&nombre);
        textos.append(&detalle);
        cabeza.append(&textos);
        if let Some(extra) = extra {
            let imagen = iconos::imagen(extra, 14);
            imagen.add_css_class("centro-fila-extra");
            cabeza.append(&imagen);
        }
        caja.append(&cabeza);

        let acciones = gtk::Box::new(gtk::Orientation::Vertical, 10);
        acciones.add_css_class("centro-fila-acciones");
        let revelador = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideDown)
            .transition_duration(160)
            .child(&acciones)
            .build();
        caja.append(&revelador);
        let fila = gtk::ListBoxRow::builder().child(&caja).build();
        Fila { fila, detalle, acciones }
    }
}

/// El revelador (las opciones desplegables) de una fila, si tiene.
fn revelador(fila: &gtk::ListBoxRow) -> Option<gtk::Revealer> {
    fila.child()?.last_child()?.downcast::<gtk::Revealer>().ok()
}

/// Despliega las opciones de una fila y pliega las de las demás.
fn desplegar(lista: &gtk::ListBox, elegida: &gtk::ListBoxRow) {
    let mut hijo = lista.first_child();
    while let Some(fila) = hijo.and_then(|h| h.downcast::<gtk::ListBoxRow>().ok()) {
        if let Some(revelador) = revelador(&fila) {
            let abrir = fila == *elegida && !revelador.reveals_child();
            revelador.set_reveal_child(abrir);
            if abrir {
                fila.add_css_class("desplegada");
                // Si pide contraseña, el cursor ya está en ella
                let mut dentro = revelador.child().and_then(|c| c.first_child());
                while let Some(widget) = dentro {
                    if widget.is::<gtk::PasswordEntry>() && widget.is_visible() {
                        widget.grab_focus();
                    }
                    dentro = widget.next_sibling();
                }
            } else {
                fila.remove_css_class("desplegada");
            }
        }
        hijo = fila.next_sibling();
    }
}

fn desplegada(lista: &gtk::ListBox) -> bool {
    let mut hijo = lista.first_child();
    while let Some(fila) = hijo.and_then(|h| h.downcast::<gtk::ListBoxRow>().ok()) {
        if revelador(&fila).is_some_and(|r| r.reveals_child()) {
            return true;
        }
        hijo = fila.next_sibling();
    }
    false
}

fn cerrar_desplegadas(lista: &gtk::ListBox) {
    let mut hijo = lista.first_child();
    while let Some(fila) = hijo.and_then(|h| h.downcast::<gtk::ListBoxRow>().ok()) {
        if let Some(revelador) = revelador(&fila) {
            revelador.set_reveal_child(false);
        }
        fila.remove_css_class("desplegada");
        hijo = fila.next_sibling();
    }
}

fn vaciar(lista: &gtk::ListBox) {
    while let Some(hijo) = lista.first_child() {
        lista.remove(&hijo);
    }
}

fn lista() -> gtk::ListBox {
    let lista = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
    lista.add_css_class("centro-lista");
    lista
}

fn aviso() -> gtk::Label {
    let aviso = gtk::Label::builder().wrap(true).xalign(0.0).build();
    aviso.add_css_class("centro-aviso");
    aviso.set_visible(false);
    aviso
}

fn mostrar_aviso(aviso: &gtk::Label, texto: Option<&str>) {
    aviso.set_visible(texto.is_some());
    if let Some(texto) = texto {
        aviso.set_text(texto);
    }
}

fn titulo_seccion(texto: &str) -> gtk::Label {
    let titulo = gtk::Label::builder().label(texto).xalign(0.0).build();
    titulo.add_css_class("centro-seccion");
    titulo
}

/// Una página secundaria: flecha atrás, título y lo que vaya a la derecha;
/// debajo, el aviso y el contenido (con barra de desplazamiento si no cabe).
fn subpagina(
    titulo: &str,
    derecha: &[&gtk::Widget],
    aviso: &gtk::Label,
    contenido: &impl IsA<gtk::Widget>,
) -> (gtk::Box, gtk::Button) {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("centro-subpagina");
    let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    cabecera.add_css_class("centro-cabecera");
    let volver = iconos::boton("atras", "Volver");
    cabecera.append(&volver);
    let etiqueta = gtk::Label::builder().label(titulo).xalign(0.0).hexpand(true).build();
    etiqueta.add_css_class("centro-titulo");
    cabecera.append(&etiqueta);
    for widget in derecha {
        cabecera.append(*widget);
    }
    pagina.append(&cabecera);
    pagina.append(aviso);
    let desplazable = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(340)
        .min_content_height(120)
        .child(contenido)
        .build();
    desplazable.add_css_class("centro-desplazable");
    pagina.append(&desplazable);
    (pagina, volver)
}

/// Para mandar valores que cambian muy deprisa (al arrastrar un deslizador) sin
/// saturar el sistema: se manda uno, y al terminar, solo el último que se haya pedido.
struct Envio<T: Copy> {
    pendiente: Cell<Option<T>>,
    enviando: Cell<bool>,
}

impl<T: Copy> Default for Envio<T> {
    fn default() -> Self {
        Envio {
            pendiente: Cell::new(None),
            enviando: Cell::new(false),
        }
    }
}

impl<T: Copy + 'static> Envio<T> {
    fn pedir<F, Fut>(self: &Rc<Self>, valor: T, mandar: F)
    where
        F: Fn(T) -> Fut + 'static,
        Fut: Future<Output = ()> + 'static,
    {
        self.pendiente.set(Some(valor));
        if self.enviando.replace(true) {
            return;
        }
        let yo = self.clone();
        glib::spawn_future_local(async move {
            while let Some(valor) = yo.pendiente.take() {
                mandar(valor).await;
            }
            yo.enviando.set(false);
        });
    }
}

/// ¿Hay un Windows en el orden de arranque del equipo? (se mira una vez)
fn hay_windows() -> bool {
    if !std::path::Path::new("/usr/libexec/kaze-reiniciar-en-windows").exists() {
        return false;
    }
    std::process::Command::new("efibootmgr")
        .output()
        .is_ok_and(|salida| String::from_utf8_lossy(&salida.stdout).contains("Windows Boot Manager"))
}
