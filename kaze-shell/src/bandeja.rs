//! Las apps que siguen abiertas sin ventana (Steam, Discord, Spotify…): la
//! flechita de la barra de tareas, junto al wifi y el sonido.
//!
//! Estas apps se apuntan en un servicio del escritorio para decir "sigo aquí" y
//! ofrecer su menú. Kaze da ese servicio (se llama StatusNotifierWatcher y es el
//! mismo en todos los escritorios, así que las apps ya saben usarlo), las enseña
//! en un panel y con cada una deja abrir su ventana, usar su menú o cerrarla
//! del todo.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use gtk::{gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kaze_ui::{
    iconos,
    menu_contextual::{Entrada, Marca, MenuContextual},
};

use crate::{apps::App, iconos_apps, procesos, ventanas};

const SERVICIO: &str = "org.kde.StatusNotifierWatcher";
const RUTA: &str = "/StatusNotifierWatcher";
const ELEMENTO: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const INTERFAZ: &str = r#"<node>
  <interface name="org.kde.StatusNotifierWatcher">
    <method name="RegisterStatusNotifierItem">
      <arg type="s" name="service" direction="in"/>
    </method>
    <method name="RegisterStatusNotifierHost">
      <arg type="s" name="service" direction="in"/>
    </method>
    <property name="RegisteredStatusNotifierItems" type="as" access="read"/>
    <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
    <property name="ProtocolVersion" type="i" access="read"/>
    <signal name="StatusNotifierItemRegistered">
      <arg type="s" name="service"/>
    </signal>
    <signal name="StatusNotifierItemUnregistered">
      <arg type="s" name="service"/>
    </signal>
    <signal name="StatusNotifierHostRegistered"/>
  </interface>
</node>"#;

#[derive(Clone)]
pub struct Bandeja {
    i: Rc<Interior>,
}

struct Interior {
    /// La flechita de la barra
    boton: gtk::Button,
    ventana: gtk::ApplicationWindow,
    lista: gtk::Box,
    contextual: MenuContextual,
    conexion: RefCell<Option<gio::DBusConnection>>,
    elementos: RefCell<Vec<Elemento>>,
    activa_alguna_vez: Cell<bool>,
    /// El aviso de que una app ha dejado el bus
    bajas: RefCell<Option<gio::SignalSubscription>>,
}

/// Una app apuntada.
struct Elemento {
    /// Tal como se apuntó (y como se anuncia a los demás)
    clave: String,
    servicio: String,
    ruta: String,
    datos: Datos,
    /// La app instalada a la que corresponde, si se sabe
    app: Option<App>,
    pid: Option<u32>,
    /// Los avisos de cambios (al soltarlos, se dejan de recibir)
    _senales: Vec<gio::SignalSubscription>,
    fila: Option<gtk::Button>,
}

/// Lo que la app cuenta de sí misma.
#[derive(Default, Clone)]
struct Datos {
    id: String,
    titulo: String,
    icono: String,
    carpeta_iconos: String,
    imagen: Option<gdk::Texture>,
    menu: Option<String>,
}

/// Una entrada del menú de una app, tal como la manda.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Nodo {
    pub id: i32,
    pub texto: String,
    pub separador: bool,
    pub activa: bool,
    pub visible: bool,
    pub marcada: bool,
    pub hijos: Vec<Nodo>,
}

/// "service" tal como llega al apuntarse → (nombre en el bus, ruta del objeto).
/// Unas apps mandan su nombre y otras solo la ruta (y el nombre es el remitente).
pub fn separar(servicio: &str, remitente: &str) -> (String, String) {
    if servicio.starts_with('/') {
        (remitente.to_string(), servicio.to_string())
    } else {
        (servicio.to_string(), "/StatusNotifierItem".to_string())
    }
}

/// "_Abrir Steam" → "Abrir Steam" (la raya marca la letra del atajo; dos rayas son una de verdad).
pub fn sin_atajo(texto: &str) -> String {
    let mut limpio = String::with_capacity(texto.len());
    let mut letras = texto.chars().peekable();
    while let Some(letra) = letras.next() {
        if letra != '_' {
            limpio.push(letra);
        } else if letras.peek() == Some(&'_') {
            limpio.push('_');
            letras.next();
        }
    }
    limpio
}

/// Lee una entrada del menú (y las de dentro): (número, propiedades, hijos).
fn leer_nodo(valor: &glib::Variant) -> Option<Nodo> {
    if valor.n_children() != 3 {
        return None;
    }
    let id = valor.child_value(0).get::<i32>()?;
    let propiedades = valor.child_value(1).get::<HashMap<String, glib::Variant>>()?;
    let texto = |nombre: &str| propiedades.get(nombre).and_then(|valor| valor.str().map(str::to_string));
    let si = |nombre: &str, por_defecto: bool| propiedades.get(nombre).and_then(|valor| valor.get::<bool>()).unwrap_or(por_defecto);
    let lista = valor.child_value(2);
    let hijos = (0..lista.n_children())
        .filter_map(|indice| {
            let hijo = lista.child_value(indice);
            leer_nodo(&hijo.as_variant().unwrap_or(hijo))
        })
        .collect();
    Some(Nodo {
        id,
        texto: sin_atajo(&texto("label").unwrap_or_default()),
        separador: texto("type").as_deref() == Some("separator"),
        activa: si("enabled", true),
        visible: si("visible", true),
        marcada: propiedades.get("toggle-state").and_then(|valor| valor.get::<i32>()) == Some(1),
        hijos,
    })
}

/// La imagen más grande de las que manda una app en crudo: (ancho, alto, píxeles ARGB).
fn imagen_en_crudo(valor: &glib::Variant) -> Option<gdk::Texture> {
    let imagenes = valor.get::<Vec<(i32, i32, Vec<u8>)>>()?;
    let (ancho, alto, pixeles) = imagenes
        .into_iter()
        .filter(|(ancho, alto, pixeles)| *ancho > 0 && *alto > 0 && pixeles.len() >= (*ancho * *alto * 4) as usize)
        .max_by_key(|(ancho, _, _)| *ancho)?;
    let bytes = glib::Bytes::from_owned(pixeles);
    Some(gdk::MemoryTexture::new(ancho, alto, gdk::MemoryFormat::A8r8g8b8, &bytes, ancho as usize * 4).upcast())
}

impl Bandeja {
    pub fn nueva(app: &gtk::Application, contextual: MenuContextual) -> Self {
        let flecha = iconos::imagen("chevron", 14);
        flecha.add_css_class("bandeja-flecha");
        let boton = gtk::Button::builder().child(&flecha).tooltip_text("Apps en segundo plano").build();
        boton.add_css_class("boton-barra");
        boton.add_css_class("bandeja-boton");
        boton.set_visible(false);

        let ventana = gtk::ApplicationWindow::new(app);
        ventana.add_css_class("centro-ventana");
        ventana.init_layer_shell();
        ventana.set_layer(Layer::Overlay);
        ventana.set_namespace(Some("kaze-bandeja"));
        ventana.set_anchor(Edge::Bottom, true);
        ventana.set_anchor(Edge::Right, true);
        ventana.set_keyboard_mode(KeyboardMode::Exclusive);
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 6);
        panel.add_css_class("bandeja-panel");
        let titulo = gtk::Label::builder().label("En segundo plano").xalign(0.0).build();
        titulo.add_css_class("bandeja-titulo");
        panel.append(&titulo);
        let lista = gtk::Box::new(gtk::Orientation::Vertical, 2);
        panel.append(&lista);
        ventana.set_child(Some(&panel));

        let bandeja = Bandeja {
            i: Rc::new(Interior {
                boton,
                ventana,
                lista,
                contextual,
                conexion: RefCell::default(),
                elementos: RefCell::default(),
                activa_alguna_vez: Cell::new(false),
                bajas: RefCell::default(),
            }),
        };
        bandeja.i.boton.connect_clicked({
            let yo = bandeja.clone();
            move |_| yo.alternar()
        });
        // Esc o un clic fuera: se cierra
        let teclas = gtk::EventControllerKey::new();
        teclas.connect_key_pressed({
            let yo = bandeja.clone();
            move |_, tecla, _, _| {
                if tecla == gdk::Key::Escape {
                    yo.cerrar();
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        });
        bandeja.i.ventana.add_controller(teclas);
        bandeja.i.ventana.connect_is_active_notify({
            let yo = bandeja.clone();
            move |ventana| {
                if ventana.is_active() {
                    yo.i.activa_alguna_vez.set(true);
                } else if yo.i.activa_alguna_vez.get() && ventana.is_visible() {
                    yo.cerrar();
                }
            }
        });
        bandeja.ofrecer();
        bandeja
    }

    /// El botón para la barra de tareas (solo se ve si hay alguna app apuntada).
    pub fn boton(&self) -> gtk::Button {
        self.i.boton.clone()
    }

    pub fn cerrar(&self) {
        self.i.ventana.set_visible(false);
    }

    fn alternar(&self) {
        if self.i.ventana.is_visible() {
            self.cerrar();
        } else if !self.i.elementos.borrow().is_empty() {
            self.i.activa_alguna_vez.set(false);
            self.i.ventana.present();
        }
    }

    // ───────────────────────── El servicio ─────────────────────────

    fn ofrecer(&self) {
        let Ok(nodo) = gio::DBusNodeInfo::for_xml(INTERFAZ) else { return };
        let Some(interfaz) = nodo.lookup_interface(SERVICIO) else { return };
        let yo = self.clone();
        gio::bus_own_name(
            gio::BusType::Session,
            SERVICIO,
            // Si otro lo tenía, se lo pedimos; y ya no se suelta
            gio::BusNameOwnerFlags::REPLACE,
            move |conexion, _| {
                let (para_metodos, para_datos) = (yo.clone(), yo.clone());
                let registro = conexion
                    .register_object(RUTA, &interfaz)
                    .method_call(move |_, remitente, _, _, metodo, parametros, invocacion| {
                        if metodo == "RegisterStatusNotifierItem"
                            && let (Some((servicio,)), Some(remitente)) = (parametros.get::<(String,)>(), remitente)
                        {
                            para_metodos.apuntar(&servicio, remitente);
                        }
                        invocacion.return_value(None);
                    })
                    .property(move |_, _, _, _, propiedad| match propiedad {
                        "RegisteredStatusNotifierItems" => para_datos
                            .i
                            .elementos
                            .borrow()
                            .iter()
                            .map(|elemento| elemento.clave.clone())
                            .collect::<Vec<String>>()
                            .to_variant(),
                        "IsStatusNotifierHostRegistered" => true.to_variant(),
                        _ => 0i32.to_variant(),
                    })
                    .build();
                if let Err(error) = registro {
                    eprintln!("Kaze: no se pudo ofrecer la bandeja de apps: {error}");
                    return;
                }
                // Cuando una app se cierra, deja el bus: fuera de la lista
                let para_bajas = yo.clone();
                let bajas = conexion.subscribe_to_signal(
                    Some("org.freedesktop.DBus"),
                    Some("org.freedesktop.DBus"),
                    Some("NameOwnerChanged"),
                    Some("/org/freedesktop/DBus"),
                    None,
                    gio::DBusSignalFlags::NONE,
                    move |senal| {
                        if let Some((nombre, _, nuevo)) = senal.parameters.get::<(String, String, String)>()
                            && nuevo.is_empty()
                        {
                            para_bajas.quitar(&nombre);
                        }
                    },
                );
                yo.i.bajas.replace(Some(bajas));
                yo.i.conexion.replace(Some(conexion.clone()));
                let _ = conexion.emit_signal(None, RUTA, SERVICIO, "StatusNotifierHostRegistered", None);
            },
            |_, _| {},
            |_, _| {},
        );
    }

    fn apuntar(&self, servicio: &str, remitente: &str) {
        let (servicio, ruta) = separar(servicio, remitente);
        let clave = format!("{servicio}{ruta}");
        if self.i.elementos.borrow().iter().any(|elemento| elemento.clave == clave) {
            return;
        }
        let Some(conexion) = self.i.conexion.borrow().clone() else { return };
        // Si cambia su icono o su nombre, se vuelve a leer
        let senales = ["NewIcon", "NewTitle", "NewStatus", "NewMenu"]
            .into_iter()
            .map(|senal| {
                let (yo, clave) = (self.clone(), clave.clone());
                conexion.subscribe_to_signal(
                    Some(&servicio),
                    Some(ELEMENTO),
                    Some(senal),
                    Some(&ruta),
                    None,
                    gio::DBusSignalFlags::NONE,
                    move |_| yo.leer(&clave),
                )
            })
            .collect();
        self.i.elementos.borrow_mut().push(Elemento {
            clave: clave.clone(),
            servicio,
            ruta,
            datos: Datos::default(),
            app: None,
            pid: None,
            _senales: senales,
            fila: None,
        });
        let _ = conexion.emit_signal(None, RUTA, SERVICIO, "StatusNotifierItemRegistered", Some(&(clave.as_str(),).to_variant()));
        self.leer(&clave);
    }

    fn quitar(&self, nombre: &str) {
        let Some(conexion) = self.i.conexion.borrow().clone() else { return };
        let fuera: Vec<Elemento> = {
            let mut elementos = self.i.elementos.borrow_mut();
            let (fuera, quedan) = elementos.drain(..).partition(|elemento| elemento.servicio == nombre);
            *elementos = quedan;
            fuera
        };
        for elemento in fuera {
            if let Some(fila) = &elemento.fila {
                self.i.lista.remove(fila);
            }
            let _ = conexion.emit_signal(
                None,
                RUTA,
                SERVICIO,
                "StatusNotifierItemUnregistered",
                Some(&(elemento.clave.as_str(),).to_variant()),
            );
        }
        self.pintar();
    }

    /// Le pregunta a la app su nombre, su icono y su menú; y averigua qué app es.
    fn leer(&self, clave: &str) {
        let Some(conexion) = self.i.conexion.borrow().clone() else { return };
        let Some((servicio, ruta, pid_sabido)) = self
            .i
            .elementos
            .borrow()
            .iter()
            .find(|elemento| elemento.clave == clave)
            .map(|elemento| (elemento.servicio.clone(), elemento.ruta.clone(), elemento.pid))
        else {
            return;
        };
        let (yo, clave) = (self.clone(), clave.to_string());
        glib::spawn_future_local(async move {
            let respuesta = conexion
                .call_future(
                    Some(&servicio),
                    &ruta,
                    "org.freedesktop.DBus.Properties",
                    "GetAll",
                    Some(&(ELEMENTO,).to_variant()),
                    None,
                    gio::DBusCallFlags::NONE,
                    3000,
                )
                .await;
            let Some((propiedades,)) = respuesta.ok().and_then(|valor| valor.get::<(HashMap<String, glib::Variant>,)>()) else {
                return;
            };
            let texto = |nombre: &str| propiedades.get(nombre).and_then(|valor| valor.str()).unwrap_or_default().to_string();
            let datos = Datos {
                id: texto("Id"),
                titulo: texto("Title"),
                icono: texto("IconName"),
                carpeta_iconos: texto("IconThemePath"),
                imagen: propiedades.get("IconPixmap").and_then(imagen_en_crudo),
                menu: Some(texto("Menu")).filter(|ruta| ruta.starts_with('/') && ruta != "/NO_DBUSMENU"),
            };
            let pid = match pid_sabido {
                Some(pid) => Some(pid),
                None => conexion
                    .call_future(
                        Some("org.freedesktop.DBus"),
                        "/org/freedesktop/DBus",
                        "org.freedesktop.DBus",
                        "GetConnectionUnixProcessID",
                        Some(&(servicio.as_str(),).to_variant()),
                        None,
                        gio::DBusCallFlags::NONE,
                        3000,
                    )
                    .await
                    .ok()
                    .and_then(|valor| valor.get::<(u32,)>())
                    .map(|(pid,)| pid),
            };
            let leidos = gio::spawn_blocking(procesos::leer).await.unwrap_or_default();
            let apps = ventanas::instaladas();
            // Qué app es: la del proceso que se apuntó o, si no se sabe, por su nombre
            let del_proceso = pid
                .and_then(|pid| {
                    procesos::agrupar(&leidos, &apps, std::process::id()).into_iter().find(|grupo| grupo.pids.contains(&pid))
                })
                .and_then(|grupo| match grupo.clave {
                    procesos::Clave::App(id) => apps.iter().find(|app| app.id == id).cloned(),
                    _ => None,
                });
            let app = del_proceso
                .or_else(|| ventanas::app_de(&datos.id, &apps).cloned())
                .or_else(|| apps.iter().find(|app| !datos.titulo.is_empty() && app.nombre.eq_ignore_ascii_case(&datos.titulo)).cloned());
            if let Some(elemento) = yo.i.elementos.borrow_mut().iter_mut().find(|elemento| elemento.clave == clave) {
                elemento.datos = datos;
                elemento.app = app;
                elemento.pid = pid;
            }
            yo.pintar();
        });
    }

    // ───────────────────────── El panel ─────────────────────────

    fn pintar(&self) {
        let mut elementos = self.i.elementos.borrow_mut();
        for elemento in elementos.iter_mut() {
            let nombre = match &elemento.app {
                Some(app) => app.nombre.clone(),
                None if !elemento.datos.titulo.is_empty() => elemento.datos.titulo.clone(),
                None if !elemento.datos.id.is_empty() => elemento.datos.id.clone(),
                None => "App".to_string(),
            };
            let fila = match &elemento.fila {
                Some(fila) => fila.clone(),
                None => {
                    let fila = self.crear_fila(&elemento.clave);
                    self.i.lista.append(&fila);
                    elemento.fila = Some(fila.clone());
                    fila
                }
            };
            fila.set_tooltip_text(Some(&nombre));
            let Some(contenido) = fila.child().and_downcast::<gtk::Box>() else { continue };
            if let Some(imagen) = contenido.first_child().and_downcast::<gtk::Image>() {
                let datos = &elemento.datos;
                match (&elemento.app, &datos.imagen) {
                    (Some(app), _) => iconos_apps::poner(&imagen, &app.icono, 24),
                    (None, Some(textura)) => imagen.set_paintable(Some(textura)),
                    (None, None) => {
                        // Un icono suelto en la carpeta que dice la app, o uno del tema
                        let suelto = [".png", ".svg"]
                            .iter()
                            .map(|extension| format!("{}/{}{extension}", datos.carpeta_iconos, datos.icono))
                            .find(|ruta| !datos.carpeta_iconos.is_empty() && std::path::Path::new(ruta).exists());
                        let icono = suelto.unwrap_or_else(|| {
                            if datos.icono.is_empty() { "application-x-executable".into() } else { datos.icono.clone() }
                        });
                        iconos_apps::poner(&imagen, &icono, 24);
                    }
                }
            }
            if let Some(etiqueta) = contenido.last_child().and_downcast::<gtk::Label>() {
                etiqueta.set_text(&nombre);
            }
        }
        let hay = !elementos.is_empty();
        drop(elementos);
        self.i.boton.set_visible(hay);
        if !hay {
            self.cerrar();
        }
    }

    fn crear_fila(&self, clave: &str) -> gtk::Button {
        let contenido = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        contenido.append(&gtk::Image::builder().pixel_size(24).build());
        contenido.append(&gtk::Label::builder().xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build());
        let fila = gtk::Button::builder().child(&contenido).build();
        fila.add_css_class("bandeja-fila");
        fila.connect_clicked({
            let (yo, clave) = (self.clone(), clave.to_string());
            move |_| yo.activar(&clave)
        });
        let derecho = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
        derecho.connect_pressed({
            let (yo, clave) = (self.clone(), clave.to_string());
            move |gesto, _, _, _| {
                gesto.set_state(gtk::EventSequenceState::Claimed);
                yo.abrir_menu(&clave);
            }
        });
        fila.add_controller(derecho);
        fila
    }

    fn de(&self, clave: &str) -> Option<(String, String, Datos)> {
        self.i
            .elementos
            .borrow()
            .iter()
            .find(|elemento| elemento.clave == clave)
            .map(|elemento| (elemento.servicio.clone(), elemento.ruta.clone(), elemento.datos.clone()))
    }

    /// Clic: la app enseña su ventana. Las que no saben hacerlo, enseñan su menú.
    fn activar(&self, clave: &str) {
        let Some(conexion) = self.i.conexion.borrow().clone() else { return };
        let Some((servicio, ruta, _)) = self.de(clave) else { return };
        let (yo, clave) = (self.clone(), clave.to_string());
        glib::spawn_future_local(async move {
            let hecho = conexion
                .call_future(
                    Some(&servicio),
                    &ruta,
                    ELEMENTO,
                    "Activate",
                    Some(&(0i32, 0i32).to_variant()),
                    None,
                    gio::DBusCallFlags::NONE,
                    3000,
                )
                .await;
            match hecho {
                Ok(_) => yo.cerrar(),
                Err(_) => yo.abrir_menu(&clave),
            }
        });
    }

    /// Clic derecho: el menú de la app y, al final, "Cerrar del todo".
    fn abrir_menu(&self, clave: &str) {
        let Some(conexion) = self.i.conexion.borrow().clone() else { return };
        let Some((servicio, _, datos)) = self.de(clave) else { return };
        // Dónde sale: encima de la barra, a la altura del panel
        let Some((ancho, alto)) = crate::tareas::tamano_pantalla(self.i.boton.upcast_ref()) else { return };
        let barra = self.i.boton.root().map(|raiz| raiz.height()).unwrap_or(48) as f64;
        let (x, techo) = (ancho - self.i.ventana.width() as f64, alto - barra - 6.0);
        let (yo, clave) = (self.clone(), clave.to_string());
        glib::spawn_future_local(async move {
            let mut entradas = Vec::new();
            if let Some(ruta_menu) = &datos.menu {
                let llamar = |metodo: &'static str, parametros: glib::Variant| {
                    conexion.call_future(Some(&servicio), ruta_menu, MENU, metodo, Some(&parametros), None, gio::DBusCallFlags::NONE, 3000)
                };
                // Algunas apps preparan su menú justo cuando se les avisa de que se va a ver
                let _ = llamar("AboutToShow", (0i32,).to_variant()).await;
                let raiz = llamar("GetLayout", (0i32, -1i32, Vec::<String>::new()).to_variant())
                    .await
                    .ok()
                    .filter(|respuesta| respuesta.n_children() == 2)
                    .and_then(|respuesta| leer_nodo(&respuesta.child_value(1)));
                if let Some(raiz) = raiz {
                    entradas = yo.entradas_de(&raiz.hijos, &servicio, ruta_menu);
                }
            }
            if !entradas.is_empty() {
                entradas.push(Entrada::Separador);
            }
            let para_cerrar = yo.clone();
            entradas.push(Entrada::accion("Cerrar del todo", Some("cerrar"), move || para_cerrar.cerrar_app(&clave)));
            yo.cerrar();
            yo.i.contextual.mostrar(x, techo, Some((ancho, techo)), entradas);
        });
    }

    fn entradas_de(&self, nodos: &[Nodo], servicio: &str, ruta_menu: &str) -> Vec<Entrada> {
        let mut entradas: Vec<Entrada> = Vec::new();
        for nodo in nodos.iter().filter(|nodo| nodo.visible) {
            if nodo.separador {
                // Ni dos seguidos ni uno al principio
                if !matches!(entradas.last(), None | Some(Entrada::Separador)) {
                    entradas.push(Entrada::Separador);
                }
            } else if !nodo.hijos.is_empty() {
                entradas.push(Entrada::submenu(&nodo.texto, None, self.entradas_de(&nodo.hijos, servicio, ruta_menu)));
            } else if !nodo.texto.is_empty() {
                let (yo, servicio, ruta_menu, id) = (self.clone(), servicio.to_string(), ruta_menu.to_string(), nodo.id);
                let entrada = Entrada::accion(&nodo.texto, None, move || {
                    let Some(conexion) = yo.i.conexion.borrow().clone() else { return };
                    let parametros = glib::Variant::tuple_from_iter([
                        id.to_variant(),
                        "clicked".to_variant(),
                        glib::Variant::from_variant(&0i32.to_variant()),
                        0u32.to_variant(),
                    ]);
                    conexion.call(
                        Some(&servicio),
                        &ruta_menu,
                        MENU,
                        "Event",
                        Some(&parametros),
                        None,
                        gio::DBusCallFlags::NONE,
                        3000,
                        gio::Cancellable::NONE,
                        |_| {},
                    );
                });
                entradas.push(entrada.desactivada_si(!nodo.activa).marcada(Marca::Punto, nodo.marcada));
            }
        }
        if matches!(entradas.last(), Some(Entrada::Separador)) {
            entradas.pop();
        }
        entradas
    }

    /// Cierra la app del todo (todos sus procesos).
    fn cerrar_app(&self, clave: &str) {
        let Some((app, pid)) = self
            .i
            .elementos
            .borrow()
            .iter()
            .find(|elemento| elemento.clave == clave)
            .map(|elemento| (elemento.app.clone(), elemento.pid))
        else {
            return;
        };
        glib::spawn_future_local(async move {
            let leidos = gio::spawn_blocking(procesos::leer).await.unwrap_or_default();
            let grupos = procesos::agrupar(&leidos, &ventanas::instaladas(), std::process::id());
            let de_la_app = app.and_then(|app| grupos.iter().find(|grupo| grupo.clave == procesos::Clave::App(app.id.clone())));
            let del_proceso = pid.and_then(|pid| grupos.iter().find(|grupo| grupo.pids.contains(&pid)));
            if let Some(grupo) = de_la_app.or(del_proceso) {
                procesos::finalizar(grupo);
            }
        });
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn como_se_apuntan_las_apps() {
        assert_eq!(separar("org.kde.StatusNotifierItem-4242-1", ":1.50"), ("org.kde.StatusNotifierItem-4242-1".into(), "/StatusNotifierItem".into()));
        assert_eq!(separar(":1.77", ":1.77"), (":1.77".into(), "/StatusNotifierItem".into()));
        assert_eq!(
            separar("/org/ayatana/NotificationItem/steam", ":1.90"),
            (":1.90".into(), "/org/ayatana/NotificationItem/steam".into())
        );
    }

    #[test]
    fn textos_del_menu() {
        assert_eq!(sin_atajo("_Abrir Steam"), "Abrir Steam");
        assert_eq!(sin_atajo("Mi__nombre"), "Mi_nombre");
        assert_eq!(sin_atajo("Salir"), "Salir");
    }

    #[test]
    fn lee_el_menu_de_una_app() {
        let propiedades = |pares: &[(&str, glib::Variant)]| {
            pares.iter().map(|(nombre, valor)| (nombre.to_string(), valor.clone())).collect::<HashMap<String, glib::Variant>>().to_variant()
        };
        let nodo = |id: i32, datos: glib::Variant, hijos: Vec<glib::Variant>| {
            let hijos: Vec<glib::Variant> = hijos.iter().map(glib::Variant::from_variant).collect();
            glib::Variant::tuple_from_iter([id.to_variant(), datos, glib::Variant::array_from_iter_with_type(glib::VariantTy::VARIANT, hijos)])
        };
        let salir = nodo(3, propiedades(&[("label", "_Salir".to_variant()), ("enabled", false.to_variant())]), vec![]);
        let raya = nodo(2, propiedades(&[("type", "separator".to_variant())]), vec![]);
        let amigos = nodo(5, propiedades(&[("label", "Conectado".to_variant()), ("toggle-state", 1i32.to_variant())]), vec![]);
        let submenu = nodo(4, propiedades(&[("label", "Amigos".to_variant())]), vec![amigos]);
        let raiz = nodo(0, propiedades(&[]), vec![submenu, raya, salir]);

        let leido = leer_nodo(&raiz).expect("se lee");
        assert_eq!(leido.hijos.len(), 3);
        assert_eq!(leido.hijos[0].texto, "Amigos");
        assert_eq!(leido.hijos[0].hijos[0].texto, "Conectado");
        assert!(leido.hijos[0].hijos[0].marcada);
        assert!(leido.hijos[1].separador);
        assert_eq!(leido.hijos[2].texto, "Salir");
        assert!(!leido.hijos[2].activa && leido.hijos[2].visible);
        assert_eq!(leido.hijos[2].id, 3);
    }
}
