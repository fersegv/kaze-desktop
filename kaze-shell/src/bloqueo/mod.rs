//! La pantalla de bloqueo (como la de Windows): primero la hora y la fecha en grande
//! sobre tu fondo; al pulsar una tecla o hacer clic, tu foto, tu nombre y la contraseña.
//!
//! - Se bloquea con Windows+L, desde el menú inicio o el centro de control, antes de
//!   suspender, con `loginctl lock-session` o tras un rato sin usar el equipo
//!   (Configuración → Pantalla de bloqueo).
//! - Quien bloquea de verdad es el compositor (no enseña ni deja tocar nada más);
//!   esta capa es solo lo que se ve. La contraseña se comprueba con PAM, igual que
//!   en la pantalla de inicio de sesión.
//! - Abajo: las notificaciones pendientes y los botones de suspender, reiniciar y apagar.

mod llavero;
mod logind;
mod pam;
pub mod pagina;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::{gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kaze_ipc::Orden;
use serde::{Deserialize, Serialize};

use crate::{centro::servicios, ipc::Canal};

/// Tras este rato sin tocar nada con la contraseña a la vista, vuelve a la hora.
const VOLVER_A_REPOSO: Duration = Duration::from_secs(30);

/// Ajustes del bloqueo (~/.config/kaze/bloqueo.json).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Ajustes {
    /// Bloquear tras estos minutos sin usar el equipo (None: nunca)
    pub minutos: Option<u32>,
}

fn archivo_ajustes() -> std::path::PathBuf {
    kaze_ui::sistema::carpeta_config().join("bloqueo.json")
}

pub fn leer_ajustes() -> Ajustes {
    std::fs::read_to_string(archivo_ajustes())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn guardar_ajustes(ajustes: &Ajustes) {
    let ruta = archivo_ajustes();
    if let Some(carpeta) = ruta.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    if let Ok(texto) = serde_json::to_string_pretty(ajustes) {
        let _ = std::fs::write(ruta, texto);
    }
}

/// Quien quiere saber si se bloquea (true) o desbloquea (false).
type AlBloquear = Rc<dyn Fn(bool)>;

#[derive(Clone)]
pub struct Bloqueo {
    i: Rc<Interior>,
}

struct Interior {
    ventana: gtk::ApplicationWindow,
    raiz: gtk::Overlay,
    pila: gtk::Stack,
    hora: gtk::Label,
    fecha: gtk::Label,
    difuminado: gtk::Picture,
    clave: gtk::PasswordEntry,
    entrar: gtk::Button,
    girando: gtk::Spinner,
    aviso: gtk::Label,
    mayusculas: gtk::Label,
    pendientes: gtk::Box,
    pendientes_texto: gtk::Label,
    canal: Canal,
    logind: RefCell<Option<logind::Logind>>,
    activo: Cell<bool>,
    comprobando: Cell<bool>,
    ultimo_toque: Cell<Instant>,
    /// Para saber cuántas notificaciones hay (lo pone main.rs)
    contar_avisos: RefCell<Option<Box<dyn Fn() -> usize>>>,
    /// Quien quiera enterarse de que se bloquea o desbloquea
    avisos: RefCell<Vec<AlBloquear>>,
}

impl Bloqueo {
    pub fn nuevo(app: &gtk::Application, canal: Canal) -> Self {
        let ventana = gtk::ApplicationWindow::new(app);
        ventana.add_css_class("bloqueo-ventana");
        ventana.init_layer_shell();
        ventana.set_layer(Layer::Overlay);
        // El compositor reconoce la pantalla de bloqueo por este nombre
        ventana.set_namespace(Some("kaze-bloqueo"));
        for borde in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            ventana.set_anchor(borde, true);
        }
        ventana.set_exclusive_zone(-1);
        ventana.set_keyboard_mode(KeyboardMode::Exclusive);

        let raiz = gtk::Overlay::new();
        raiz.add_css_class("bloqueo-raiz");
        // Detrás de todo, tu fondo difuminado (sale al pedir la contraseña, como en
        // Windows); encima, un velo oscuro para que se lea bien el texto blanco
        let difuminado = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Cover)
            .can_shrink(true)
            .hexpand(true)
            .vexpand(true)
            .build();
        difuminado.add_css_class("bloqueo-difuminado");
        raiz.set_child(Some(&difuminado));
        let velo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        velo.add_css_class("bloqueo-velo");
        velo.set_hexpand(true);
        velo.set_vexpand(true);
        raiz.add_overlay(&velo);

        // ── Reposo: la hora y la fecha ──
        let hora = gtk::Label::new(None);
        hora.add_css_class("bloqueo-hora");
        let fecha = gtk::Label::new(None);
        fecha.add_css_class("bloqueo-fecha");
        let reposo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        reposo.set_valign(gtk::Align::Start);
        reposo.set_halign(gtk::Align::Center);
        reposo.add_css_class("bloqueo-reposo");
        reposo.append(&hora);
        reposo.append(&fecha);
        let pista = gtk::Label::new(Some("Pulsa una tecla o haz clic para desbloquear"));
        pista.add_css_class("bloqueo-pista");
        pista.set_vexpand(true);
        pista.set_valign(gtk::Align::End);
        let caja_reposo = gtk::Box::new(gtk::Orientation::Vertical, 0);
        caja_reposo.append(&reposo);
        caja_reposo.append(&pista);

        // ── Entrar: tu foto, tu nombre y la contraseña, justo en el centro ──
        let entrar_caja = gtk::Box::new(gtk::Orientation::Vertical, 0);
        entrar_caja.set_halign(gtk::Align::Center);
        entrar_caja.set_valign(gtk::Align::Center);
        entrar_caja.add_css_class("bloqueo-entrar");
        // (un hueco arriba igual al de los avisos de abajo: así lo que se ve queda centrado)
        let hueco = gtk::Box::new(gtk::Orientation::Vertical, 0);
        hueco.add_css_class("bloqueo-estado");
        entrar_caja.append(&hueco);
        let foto = avatar();
        foto.set_halign(gtk::Align::Center);
        entrar_caja.append(&foto);
        let nombre = gtk::Label::new(Some(&nombre_completo()));
        nombre.add_css_class("bloqueo-nombre");
        entrar_caja.append(&nombre);

        // La contraseña, con la flecha dentro de la misma caja
        let clave = gtk::PasswordEntry::builder()
            .placeholder_text("Contraseña")
            .show_peek_icon(true)
            .hexpand(true)
            .build();
        clave.add_css_class("bloqueo-clave");
        let entrar = gtk::Button::builder()
            .child(&kaze_ui::iconos::imagen("adelante", 16))
            .tooltip_text("Entrar")
            .valign(gtk::Align::Center)
            .build();
        entrar.add_css_class("bloqueo-entrar-boton");
        entrar.add_css_class("sobre-acento");
        let fila_clave = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        fila_clave.add_css_class("bloqueo-fila-clave");
        fila_clave.set_halign(gtk::Align::Center);
        fila_clave.append(&clave);
        fila_clave.append(&entrar);
        entrar_caja.append(&fila_clave);

        let girando = gtk::Spinner::new();
        girando.add_css_class("bloqueo-girando");
        girando.set_visible(false);
        let aviso = gtk::Label::new(None);
        aviso.add_css_class("bloqueo-aviso");
        aviso.set_wrap(true);
        aviso.set_max_width_chars(40);
        aviso.set_justify(gtk::Justification::Center);
        let mayusculas = gtk::Label::new(Some("Bloq Mayús está activado"));
        mayusculas.add_css_class("bloqueo-mayusculas");
        mayusculas.set_halign(gtk::Align::Center);
        mayusculas.set_visible(false);
        let estado = gtk::Box::new(gtk::Orientation::Vertical, 6);
        estado.add_css_class("bloqueo-estado");
        estado.append(&girando);
        estado.append(&aviso);
        estado.append(&mayusculas);
        entrar_caja.append(&estado);

        let volver = gtk::Label::new(Some("Esc para volver"));
        volver.add_css_class("bloqueo-pista");
        volver.set_valign(gtk::Align::End);
        volver.set_halign(gtk::Align::Center);
        let caja_entrar = gtk::Overlay::new();
        let lleno = gtk::Box::new(gtk::Orientation::Vertical, 0);
        lleno.set_hexpand(true);
        lleno.set_vexpand(true);
        caja_entrar.set_child(Some(&lleno));
        caja_entrar.add_overlay(&entrar_caja);
        caja_entrar.add_overlay(&volver);

        let pila = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(260)
            .build();
        pila.add_named(&caja_reposo, Some("reposo"));
        pila.add_named(&caja_entrar, Some("entrar"));
        raiz.add_overlay(&pila);

        // ── Abajo a la izquierda: notificaciones pendientes ──
        let pendientes = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        pendientes.add_css_class("bloqueo-pendientes");
        pendientes.set_halign(gtk::Align::Start);
        pendientes.set_valign(gtk::Align::End);
        pendientes.append(&kaze_ui::iconos::imagen("campana", 16));
        let pendientes_texto = gtk::Label::new(None);
        pendientes.append(&pendientes_texto);
        pendientes.set_visible(false);
        raiz.add_overlay(&pendientes);

        // ── Abajo a la derecha: suspender, reiniciar y apagar ──
        let energia = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        energia.add_css_class("bloqueo-energia");
        energia.set_halign(gtk::Align::End);
        energia.set_valign(gtk::Align::End);
        for (accion, icono, texto) in [("suspend", "luna", "Suspender"), ("reboot", "reiniciar", "Reiniciar"), ("poweroff", "apagar", "Apagar")] {
            let boton = kaze_ui::iconos::boton(icono, texto);
            boton.add_css_class("bloqueo-boton-energia");
            boton.connect_clicked(move |_| {
                glib::spawn_future_local(async move {
                    let _ = servicios::sistema(accion).await;
                });
            });
            energia.append(&boton);
        }
        raiz.add_overlay(&energia);

        ventana.set_child(Some(&raiz));

        let bloqueo = Bloqueo {
            i: Rc::new(Interior {
                ventana,
                raiz,
                pila,
                hora,
                fecha,
                difuminado,
                clave,
                entrar,
                girando,
                aviso,
                mayusculas,
                pendientes,
                pendientes_texto,
                canal,
                logind: RefCell::new(None),
                activo: Cell::new(false),
                comprobando: Cell::new(false),
                ultimo_toque: Cell::new(Instant::now()),
                contar_avisos: RefCell::new(None),
                avisos: RefCell::new(Vec::new()),
            }),
        };
        bloqueo.conectar();
        bloqueo
    }

    fn conectar(&self) {
        // Teclas: en reposo, cualquiera enseña la contraseña (y si es una letra, ya la
        // escribe); Esc vuelve a la hora
        let teclas = gtk::EventControllerKey::new();
        teclas.set_propagation_phase(gtk::PropagationPhase::Capture);
        let yo = self.clone();
        teclas.connect_key_pressed(move |_, tecla, _, _| {
            yo.i.ultimo_toque.set(Instant::now());
            yo.mirar_mayusculas();
            let es_modificador = matches!(
                tecla,
                gdk::Key::Shift_L
                    | gdk::Key::Shift_R
                    | gdk::Key::Control_L
                    | gdk::Key::Control_R
                    | gdk::Key::Alt_L
                    | gdk::Key::Alt_R
                    | gdk::Key::Super_L
                    | gdk::Key::Super_R
                    | gdk::Key::Caps_Lock
                    | gdk::Key::ISO_Level3_Shift
            );
            if yo.en_reposo() {
                if es_modificador {
                    return glib::Propagation::Stop;
                }
                yo.ir_a_entrar();
                if let Some(letra) = tecla.to_unicode().filter(|c| !c.is_control() && !c.is_whitespace()) {
                    yo.i.clave.set_text(&letra.to_string());
                    yo.i.clave.set_position(-1);
                }
                return glib::Propagation::Stop;
            }
            if tecla == gdk::Key::Escape && !yo.i.comprobando.get() {
                yo.ir_a_reposo();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.i.ventana.add_controller(teclas);

        let clic = gtk::GestureClick::new();
        let yo = self.clone();
        clic.connect_pressed(move |_, _, _, _| {
            yo.i.ultimo_toque.set(Instant::now());
            if yo.en_reposo() {
                yo.ir_a_entrar();
            }
        });
        self.i.raiz.add_controller(clic);

        let yo = self.clone();
        self.i.clave.connect_activate(move |_| yo.comprobar());
        let yo = self.clone();
        self.i.entrar.connect_clicked(move |_| yo.comprobar());
        let yo = self.clone();
        self.i.clave.connect_changed(move |_| {
            yo.i.ultimo_toque.set(Instant::now());
            if !yo.i.comprobando.get() {
                yo.i.aviso.set_label("");
            }
        });

        // La hora, cada segundo mientras está bloqueado; y si llevas rato sin escribir,
        // vuelve a la hora
        let yo = self.clone();
        glib::timeout_add_seconds_local(1, move || {
            if yo.i.activo.get() {
                yo.pintar_hora();
                if !yo.en_reposo() && !yo.i.comprobando.get() && yo.i.ultimo_toque.get().elapsed() > VOLVER_A_REPOSO {
                    yo.ir_a_reposo();
                }
            }
            glib::ControlFlow::Continue
        });

        // logind: bloquear antes de suspender y con loginctl lock-session
        let (canal, canal_despertar) = (self.i.canal.clone(), self.i.canal.clone());
        let logind = logind::Logind::conectar(
            move || canal.enviar(&Orden::Bloquear),
            // Al volver de suspender, la pantalla se enciende aunque no toques nada
            move || canal_despertar.enviar(&Orden::Despertar),
        );
        self.i.logind.replace(Some(logind));

        // El compositor necesita saber tras cuánto bloquear solo
        self.i.canal.enviar(&Orden::AjustesBloqueo { minutos: leer_ajustes().minutos });
    }

    /// ¿Está la pantalla bloqueada?
    pub fn bloqueada(&self) -> bool {
        self.i.activo.get()
    }

    /// Para que la pantalla de bloqueo pueda decir cuántas notificaciones hay.
    pub fn contar_avisos_con(&self, contar: impl Fn() -> usize + 'static) {
        self.i.contar_avisos.replace(Some(Box::new(contar)));
    }

    /// Llama a esta función cada vez que se bloquee (true) o desbloquee (false).
    pub fn al_cambiar(&self, funcion: impl Fn(bool) + 'static) {
        self.i.avisos.borrow_mut().push(Rc::new(funcion));
    }

    fn avisar(&self, bloqueada: bool) {
        let avisos: Vec<AlBloquear> = self.i.avisos.borrow().clone();
        for aviso in avisos {
            aviso(bloqueada);
        }
    }

    /// El compositor ha bloqueado: enseñar la pantalla de bloqueo.
    pub fn mostrar(&self) {
        if self.i.activo.replace(true) {
            return;
        }
        self.avisar(true);
        if let Some(logind) = self.i.logind.borrow().as_ref() {
            logind.marcar_bloqueada(true);
        }
        self.i.comprobando.set(false);
        self.i.clave.set_text("");
        self.i.aviso.set_label("");
        self.i.girando.set_visible(false);
        self.i.girando.stop();
        self.i.clave.set_sensitive(true);
        self.i.pila.set_transition_type(gtk::StackTransitionType::None);
        self.i.pila.set_visible_child_name("reposo");
        self.i.pila.set_transition_type(gtk::StackTransitionType::Crossfade);
        self.i.raiz.remove_css_class("entrando");
        self.pintar_hora();
        self.pintar_pendientes();
        self.i.difuminado.set_paintable(fondo_difuminado().as_ref());
        self.i.ventana.present();
        let ventana = self.i.ventana.clone();
        glib::timeout_add_local_once(Duration::from_millis(16), move || ventana.add_css_class("visible"));
    }

    fn en_reposo(&self) -> bool {
        self.i.pila.visible_child_name().as_deref() == Some("reposo")
    }

    fn ir_a_entrar(&self) {
        self.i.pila.set_visible_child_name("entrar");
        self.i.raiz.add_css_class("entrando");
        self.i.clave.grab_focus();
        self.mirar_mayusculas();
    }

    fn ir_a_reposo(&self) {
        self.i.clave.set_text("");
        self.i.aviso.set_label("");
        self.i.pila.set_visible_child_name("reposo");
        self.i.raiz.remove_css_class("entrando");
        self.pintar_pendientes();
    }

    fn pintar_hora(&self) {
        let Ok(ahora) = glib::DateTime::now_local() else { return };
        let hora = ahora.format("%H:%M").map(|t| t.to_string()).unwrap_or_default();
        self.i.hora.set_label(&hora);
        let (ano, mes, dia) = (ahora.year(), ahora.month() as u32, ahora.day_of_month() as u32);
        let fecha = crate::widgets::fecha_larga(ano, mes, dia);
        let mut letras = fecha.chars();
        let fecha: String = letras.next().map(|c| c.to_uppercase().chain(letras).collect()).unwrap_or_default();
        self.i.fecha.set_label(&fecha);
    }

    fn pintar_pendientes(&self) {
        let cuantas = self.i.contar_avisos.borrow().as_ref().map(|f| f()).unwrap_or(0);
        self.i.pendientes.set_visible(cuantas > 0);
        self.i.pendientes_texto.set_label(&if cuantas == 1 {
            "1 notificación".to_string()
        } else {
            format!("{cuantas} notificaciones")
        });
    }

    fn mirar_mayusculas(&self) {
        let activado = gdk::Display::default()
            .and_then(|d| d.default_seat())
            .and_then(|s| s.keyboard())
            .is_some_and(|teclado| teclado.is_caps_locked());
        self.i.mayusculas.set_visible(activado);
    }

    /// Comprueba la contraseña escrita (en otro hilo: PAM puede tardar).
    fn comprobar(&self) {
        if self.i.comprobando.get() {
            return;
        }
        let clave = self.i.clave.text().to_string();
        if clave.is_empty() {
            return;
        }
        self.i.comprobando.set(true);
        self.i.clave.set_sensitive(false);
        self.i.aviso.set_label("");
        self.i.girando.set_visible(true);
        self.i.girando.start();
        let usuario = glib::user_name().to_string_lossy().to_string();
        let yo = self.clone();
        glib::spawn_future_local(async move {
            let para_llavero = clave.clone();
            let resultado = gio::spawn_blocking(move || pam::comprobar(&usuario, &clave))
                .await
                .unwrap_or_else(|_| Err(pam::Fallo::SinPam("se ha cerrado al comprobar".into())));
            yo.i.comprobando.set(false);
            yo.i.girando.stop();
            yo.i.girando.set_visible(false);
            yo.i.clave.set_sensitive(true);
            match resultado {
                Ok(()) => {
                    yo.desbloquear();
                    // Ya que tenemos tu contraseña: si el llavero está cerrado, se abre
                    llavero::abrir_si_hace_falta(para_llavero);
                }
                Err(pam::Fallo::Incorrecta) => {
                    yo.i.clave.set_text("");
                    yo.i.aviso.set_label("La contraseña no es correcta. Inténtalo de nuevo.");
                    yo.sacudir();
                    yo.i.clave.grab_focus();
                }
                Err(pam::Fallo::SinPam(motivo)) => {
                    yo.i.aviso.set_label(&format!(
                        "No se puede comprobar la contraseña ({motivo}). Si no puedes entrar, \
                         Ctrl+Alt+Retroceso cierra la sesión."
                    ));
                    yo.i.clave.grab_focus();
                }
            }
        });
    }

    /// La caja de la contraseña tiembla un momento (contraseña mal).
    fn sacudir(&self) {
        let caja = self.i.clave.parent();
        if let Some(caja) = caja {
            caja.add_css_class("error");
            glib::timeout_add_local_once(Duration::from_millis(450), move || caja.remove_css_class("error"));
        }
    }

    fn desbloquear(&self) {
        self.i.canal.enviar(&Orden::Desbloquear);
        self.i.activo.set(false);
        self.avisar(false);
        if let Some(logind) = self.i.logind.borrow().as_ref() {
            logind.marcar_bloqueada(false);
        }
        self.i.clave.set_text("");
        // Se desvanece sobre tu escritorio
        self.i.ventana.remove_css_class("visible");
        let ventana = self.i.ventana.clone();
        let yo = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(280), move || {
            if !yo.i.activo.get() {
                ventana.set_visible(false);
            }
        });
    }
}

/// Tu fondo de pantalla, muy difuminado (como el cristal esmerilado de Windows).
pub(crate) fn fondo_difuminado() -> Option<gdk::Texture> {
    let eleccion: kaze_ipc::Fondo = std::fs::read_to_string(kaze_ui::sistema::carpeta_config().join("fondo.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    difuminar(&eleccion)
}

/// Un fondo, muy difuminado. Se encoge muchísimo y se vuelve a agrandar: así sale
/// borroso y no cuesta nada. Un color liso no hace falta difuminarlo (`None`).
pub(crate) fn difuminar(fondo: &kaze_ipc::Fondo) -> Option<gdk::Texture> {
    use gtk::gdk_pixbuf::{InterpType, Pixbuf};
    let imagen = match fondo {
        kaze_ipc::Fondo::Kaze => {
            let bytes = glib::Bytes::from_static(crate::personalizar::mini_kaze_bytes(kaze_ui::tema::actual()));
            Pixbuf::from_stream(&gio::MemoryInputStream::from_bytes(&bytes), gio::Cancellable::NONE).ok()?
        }
        kaze_ipc::Fondo::Imagen { ruta } => Pixbuf::from_file_at_scale(ruta, 320, -1, true).ok()?,
        kaze_ipc::Fondo::Color { .. } => return None,
    };
    let alto = |ancho: i32| (imagen.height() * ancho / imagen.width().max(1)).max(1);
    let pequena = imagen.scale_simple(24, alto(24), InterpType::Hyper)?;
    let mediana = pequena.scale_simple(96, alto(96), InterpType::Bilinear)?;
    let pequena = mediana.scale_simple(48, alto(48), InterpType::Bilinear)?;
    let final_ = pequena.scale_simple(192, alto(192), InterpType::Bilinear)?;
    #[allow(deprecated)]
    Some(gdk::Texture::for_pixbuf(&final_))
}

/// Tu nombre (el completo si lo hay).
fn nombre_completo() -> String {
    let real = glib::real_name().to_string_lossy().to_string();
    if real.trim().is_empty() || real == "Unknown" {
        glib::user_name().to_string_lossy().to_string()
    } else {
        real
    }
}

/// Tu foto: ~/.face o la de AccountsService; si no hay, tu inicial en un círculo.
fn avatar() -> gtk::Widget {
    let usuario = glib::user_name().to_string_lossy().to_string();
    let candidatas = [
        kaze_ui::sistema::casa().join(".face"),
        std::path::PathBuf::from(format!("/var/lib/AccountsService/icons/{usuario}")),
    ];
    let marco = gtk::Overlay::new();
    marco.add_css_class("bloqueo-avatar");
    marco.set_overflow(gtk::Overflow::Hidden);
    marco.set_halign(gtk::Align::Center);
    marco.set_size_request(128, 128);
    let inicial = nombre_completo().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    let letra = gtk::Label::new(Some(&inicial));
    letra.add_css_class("bloqueo-inicial");
    marco.set_child(Some(&letra));
    if let Some(textura) = candidatas.iter().find_map(|ruta| gdk::Texture::from_filename(ruta).ok()) {
        let foto = gtk::Picture::for_paintable(&textura);
        foto.set_content_fit(gtk::ContentFit::Cover);
        marco.add_overlay(&foto);
    }
    marco.upcast()
}
