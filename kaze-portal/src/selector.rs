//! Elegir archivos para una app (Abrir, Guardar como, elegir carpeta).
//!
//! La ventana es la de Kaze (barra de título, colores, botones) con el explorador de
//! archivos de GTK dentro, que ya sabe de carpetas recientes, discos y pendrives,
//! filtros por tipo y escribir rutas.

#![allow(deprecated)] // gtk::FileChooserWidget: no hay otra forma de meterlo en nuestra ventana

use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc};

use gtk::{gio, glib, prelude::*};

const INTERFAZ: &str = r#"
<node>
  <interface name="org.freedesktop.impl.portal.FileChooser">
    <method name="OpenFile">
      <arg type="o" name="handle" direction="in"/>
      <arg type="s" name="app_id" direction="in"/>
      <arg type="s" name="parent_window" direction="in"/>
      <arg type="s" name="title" direction="in"/>
      <arg type="a{sv}" name="options" direction="in"/>
      <arg type="u" name="response" direction="out"/>
      <arg type="a{sv}" name="results" direction="out"/>
    </method>
    <method name="SaveFile">
      <arg type="o" name="handle" direction="in"/>
      <arg type="s" name="app_id" direction="in"/>
      <arg type="s" name="parent_window" direction="in"/>
      <arg type="s" name="title" direction="in"/>
      <arg type="a{sv}" name="options" direction="in"/>
      <arg type="u" name="response" direction="out"/>
      <arg type="a{sv}" name="results" direction="out"/>
    </method>
    <method name="SaveFiles">
      <arg type="o" name="handle" direction="in"/>
      <arg type="s" name="app_id" direction="in"/>
      <arg type="s" name="parent_window" direction="in"/>
      <arg type="s" name="title" direction="in"/>
      <arg type="a{sv}" name="options" direction="in"/>
      <arg type="u" name="response" direction="out"/>
      <arg type="a{sv}" name="results" direction="out"/>
    </method>
    <property name="version" type="u" access="read"/>
  </interface>
</node>"#;

/// Respuestas del portal: bien, cancelado, otra cosa.
const BIEN: u32 = 0;
const CANCELADO: u32 = 1;
const OTRO: u32 = 2;

/// Un filtro: nombre y sus reglas (0 = patrón como `*.png`, 1 = tipo como `image/png`).
type Filtro = (String, Vec<(u32, String)>);
/// Una opción extra: id, texto, valores (id, texto) y el valor elegido.
type Eleccion = (String, String, Vec<(String, String)>, String);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Modo {
    Abrir,
    Guardar,
    /// Guardar varios archivos: se elige la carpeta
    GuardarVarios,
}

/// Lo que pide la app.
struct Peticion {
    modo: Modo,
    titulo: String,
    app: String,
    boton: Option<String>,
    varios: bool,
    carpeta: bool,
    filtros: Vec<Filtro>,
    filtro_actual: Option<Filtro>,
    elecciones: Vec<Eleccion>,
    nombre: Option<String>,
    carpeta_inicial: Option<PathBuf>,
    archivo_inicial: Option<PathBuf>,
    /// Guardar varios: los nombres de los archivos
    nombres: Vec<String>,
}

pub fn registrar(conexion: &gio::DBusConnection) {
    let Ok(nodo) = gio::DBusNodeInfo::for_xml(INTERFAZ) else { return };
    let Some(interfaz) = nodo.lookup_interface("org.freedesktop.impl.portal.FileChooser") else { return };
    let registro = conexion
        .register_object(crate::RUTA, &interfaz)
        .method_call(move |conexion, _, _, _, metodo, parametros, invocacion| {
            let modo = match metodo {
                "OpenFile" => Modo::Abrir,
                "SaveFile" => Modo::Guardar,
                "SaveFiles" => Modo::GuardarVarios,
                _ => {
                    invocacion.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", "No existe ese método");
                    return;
                }
            };
            type Parametros = (glib::variant::ObjectPath, String, String, String, HashMap<String, glib::Variant>);
            let Some((ruta, app_id, _padre, titulo, opciones)) = parametros.get::<Parametros>() else {
                invocacion.return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "Parámetros no válidos");
                return;
            };
            let peticion = leer_peticion(modo, titulo, app_id, &opciones);
            abrir_ventana(&conexion, ruta.as_str(), peticion, invocacion);
        })
        .property(|_, _, _, _, _| 4u32.to_variant())
        .build();
    if let Err(error) = registro {
        eprintln!("Kaze Portal: no se pudo ofrecer el selector de archivos: {error}");
    }
}

fn leer_peticion(modo: Modo, titulo: String, app: String, opciones: &HashMap<String, glib::Variant>) -> Peticion {
    let texto = |clave: &str| opciones.get(clave).and_then(|v| v.str().map(str::to_string)).filter(|t| !t.is_empty());
    let si = |clave: &str| opciones.get(clave).and_then(|v| v.get::<bool>()).unwrap_or(false);
    let ruta = |clave: &str| opciones.get(clave).and_then(|v| v.get::<Vec<u8>>()).and_then(|b| crate::ruta_de_bytes(&b));
    Peticion {
        modo,
        titulo,
        app,
        boton: texto("accept_label").map(|t| t.replace('_', "")),
        varios: si("multiple"),
        carpeta: si("directory"),
        filtros: opciones.get("filters").and_then(|v| v.get::<Vec<Filtro>>()).unwrap_or_default(),
        filtro_actual: opciones.get("current_filter").and_then(|v| v.get::<Filtro>()),
        elecciones: opciones.get("choices").and_then(|v| v.get::<Vec<Eleccion>>()).unwrap_or_default(),
        nombre: texto("current_name"),
        carpeta_inicial: ruta("current_folder"),
        archivo_inicial: ruta("current_file"),
        nombres: opciones
            .get("files")
            .and_then(|v| v.get::<Vec<Vec<u8>>>())
            .map(|lista| {
                lista
                    .iter()
                    .filter_map(|b| crate::ruta_de_bytes(b))
                    .filter_map(|r| r.file_name().map(|n| n.to_string_lossy().to_string()))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn hacer_filtro((nombre, reglas): &Filtro) -> gtk::FileFilter {
    let filtro = gtk::FileFilter::new();
    filtro.set_name(Some(nombre));
    for (tipo, valor) in reglas {
        match tipo {
            0 => filtro.add_pattern(valor),
            _ => filtro.add_mime_type(valor),
        }
    }
    filtro
}

/// El nombre de la app que pide (de su .desktop), para el título.
fn nombre_app(app_id: &str) -> Option<String> {
    if app_id.is_empty() {
        return None;
    }
    let archivo = format!("{app_id}.desktop");
    let casa = kaze_ui::sistema::casa();
    let carpetas = [
        casa.join(".local/share/flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        casa.join(".local/share/applications"),
        PathBuf::from("/usr/share/applications"),
    ];
    let texto = carpetas.iter().find_map(|c| std::fs::read_to_string(c.join(&archivo)).ok())?;
    let mut en_seccion = false;
    let mut nombre = None;
    for linea in texto.lines() {
        let linea = linea.trim();
        if linea.starts_with('[') {
            en_seccion = linea == "[Desktop Entry]";
            continue;
        }
        if !en_seccion {
            continue;
        }
        if let Some(valor) = linea.strip_prefix("Name[es]=") {
            return Some(valor.to_string());
        }
        if nombre.is_none() && let Some(valor) = linea.strip_prefix("Name=") {
            nombre = Some(valor.to_string());
        }
    }
    nombre
}

/// La respuesta, que solo se puede dar una vez.
struct Respuesta {
    invocacion: Option<gio::DBusMethodInvocation>,
    conexion: gio::DBusConnection,
    registro: Option<gio::RegistrationId>,
}

impl Respuesta {
    fn dar(&mut self, codigo: u32, resultados: HashMap<String, glib::Variant>) {
        if let Some(invocacion) = self.invocacion.take() {
            invocacion.return_value(Some(&(codigo, resultados).to_variant()));
        }
        if let Some(id) = self.registro.take() {
            let _ = self.conexion.unregister_object(id);
        }
    }
}

fn abrir_ventana(
    conexion: &gio::DBusConnection,
    ruta_peticion: &str,
    peticion: Peticion,
    invocacion: gio::DBusMethodInvocation,
) {
    let accion = match (peticion.modo, peticion.carpeta) {
        (Modo::Guardar, _) => gtk::FileChooserAction::Save,
        (Modo::GuardarVarios, _) | (Modo::Abrir, true) => gtk::FileChooserAction::SelectFolder,
        (Modo::Abrir, false) => gtk::FileChooserAction::Open,
    };
    let texto_boton = peticion.boton.clone().unwrap_or_else(|| {
        match (peticion.modo, peticion.carpeta) {
            (Modo::Guardar, _) => "Guardar",
            (Modo::GuardarVarios, _) => "Guardar aquí",
            (Modo::Abrir, true) => "Elegir carpeta",
            (Modo::Abrir, false) => "Abrir",
        }
        .to_string()
    });
    let titulo = if peticion.titulo.trim().is_empty() {
        match accion {
            gtk::FileChooserAction::Save => "Guardar como",
            gtk::FileChooserAction::SelectFolder => "Elegir una carpeta",
            _ => "Abrir",
        }
        .to_string()
    } else {
        peticion.titulo.replace('_', "")
    };

    let ventana = gtk::Window::builder()
        .title(&titulo)
        .default_width(920)
        .default_height(620)
        .build();
    ventana.add_css_class("kaze-app");
    ventana.add_css_class("kaze-selector");
    ventana.set_titlebar(Some(&kaze_ui::ventana::barra_titulo(
        &ventana,
        &titulo,
        Some(kaze_ui::iconos::imagen_app("archivos", 16)),
    )));

    let selector = gtk::FileChooserWidget::new(accion);
    selector.set_vexpand(true);
    selector.set_hexpand(true);
    selector.set_select_multiple(peticion.varios && accion == gtk::FileChooserAction::Open);
    for filtro in &peticion.filtros {
        selector.add_filter(&hacer_filtro(filtro));
    }
    if let Some(actual) = &peticion.filtro_actual {
        // Si es uno de la lista, ese; si no, se añade y se elige
        let existente = selector
            .filters()
            .iter::<gtk::FileFilter>()
            .flatten()
            .find(|f| f.name().as_deref() == Some(actual.0.as_str()));
        let filtro = existente.unwrap_or_else(|| {
            let nuevo = hacer_filtro(actual);
            selector.add_filter(&nuevo);
            nuevo
        });
        selector.set_filter(&filtro);
    }
    for (id, texto, opciones, por_defecto) in &peticion.elecciones {
        // Sin opciones es una casilla de sí o no
        let opciones: Vec<(&str, &str)> = opciones.iter().map(|(i, t)| (i.as_str(), t.as_str())).collect();
        selector.add_choice(id, texto, &opciones);
        if !por_defecto.is_empty() {
            selector.set_choice(id, por_defecto);
        }
    }
    // Dónde empieza
    let inicio = peticion
        .archivo_inicial
        .as_ref()
        .and_then(|a| a.parent().map(PathBuf::from))
        .or_else(|| peticion.carpeta_inicial.clone())
        .filter(|c| c.is_dir());
    if let Some(carpeta) = inicio {
        let _ = selector.set_current_folder(Some(&gio::File::for_path(carpeta)));
    }
    if accion == gtk::FileChooserAction::Save {
        if let Some(archivo) = &peticion.archivo_inicial
            && archivo.exists()
        {
            let _ = selector.set_file(&gio::File::for_path(archivo));
        }
        let nombre = peticion
            .nombre
            .clone()
            .or_else(|| peticion.archivo_inicial.as_ref().and_then(|a| a.file_name()).map(|n| n.to_string_lossy().to_string()));
        if let Some(nombre) = nombre {
            selector.set_current_name(&nombre);
        }
    }

    // Abajo: quién lo pide y los botones
    let pie = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    pie.add_css_class("selector-pie");
    let quien = gtk::Label::new(nombre_app(&peticion.app).map(|n| format!("Lo pide {n}")).as_deref());
    quien.add_css_class("selector-quien");
    quien.set_hexpand(true);
    quien.set_xalign(0.0);
    let cancelar = gtk::Button::with_label("Cancelar");
    cancelar.add_css_class("boton-secundario");
    let aceptar = gtk::Button::with_label(&texto_boton);
    aceptar.add_css_class("boton-principal");
    pie.append(&quien);
    pie.append(&cancelar);
    pie.append(&aceptar);

    let caja = gtk::Box::new(gtk::Orientation::Vertical, 0);
    caja.append(&selector);
    caja.append(&pie);
    let superposicion = gtk::Overlay::new();
    superposicion.set_child(Some(&caja));
    let dialogos = kaze_ui::dialogo::Dialogos::en(&superposicion);
    ventana.set_child(Some(&superposicion));

    let respuesta = Rc::new(RefCell::new(Respuesta {
        invocacion: Some(invocacion),
        conexion: conexion.clone(),
        registro: None,
    }));
    // Si la app cancela (o se cierra), se cierra la ventana
    let (para_cerrar, ventana_cerrar) = (respuesta.clone(), ventana.downgrade());
    let registro = crate::registrar_peticion(conexion, ruta_peticion, move || {
        para_cerrar.borrow_mut().dar(OTRO, HashMap::new());
        if let Some(ventana) = ventana_cerrar.upgrade() {
            ventana.destroy();
        }
    });
    respuesta.borrow_mut().registro = registro;

    let modo = peticion.modo;
    let nombres = Rc::new(peticion.nombres);
    let elecciones: Rc<Vec<String>> = Rc::new(peticion.elecciones.iter().map(|e| e.0.clone()).collect());
    let terminar = {
        let (respuesta, ventana, selector) = (respuesta.clone(), ventana.clone(), selector.clone());
        Rc::new(move |archivos: Vec<gio::File>| {
            let mut resultados: HashMap<String, glib::Variant> = HashMap::new();
            let uris: Vec<String> = archivos.iter().map(|a| a.uri().to_string()).collect();
            resultados.insert("uris".into(), uris.to_variant());
            let elegidas: Vec<(String, String)> = elecciones
                .iter()
                .filter_map(|id| selector.choice(id).map(|v| (id.clone(), v.to_string())))
                .collect();
            if !elegidas.is_empty() {
                resultados.insert("choices".into(), elegidas.to_variant());
            }
            if let Some(filtro) = selector.filter()
                && let Some(nombre) = filtro.name()
            {
                resultados.insert("current_filter".into(), filtro_a_variante(&filtro, &nombre));
            }
            respuesta.borrow_mut().dar(BIEN, resultados);
            ventana.destroy();
        })
    };

    // Aceptar: qué se ha elegido según el modo
    let aceptar_ahora = {
        let (selector, dialogos, terminar, nombres) = (selector.clone(), dialogos.clone(), terminar.clone(), nombres.clone());
        Rc::new(move || {
            let elegidos: Vec<gio::File> = selector.files().iter::<gio::File>().flatten().collect();
            match modo {
                Modo::Abrir => {
                    let elegidos = if elegidos.is_empty() && accion == gtk::FileChooserAction::SelectFolder {
                        // Elegir carpeta sin marcar ninguna: la carpeta en la que estás
                        selector.current_folder().into_iter().collect()
                    } else {
                        elegidos
                    };
                    if !elegidos.is_empty() {
                        terminar(elegidos);
                    }
                }
                Modo::Guardar => {
                    let Some(archivo) = selector.file() else { return };
                    match archivo.path() {
                        Some(ruta) if ruta.exists() => {
                            let nombre = ruta.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            let terminar = terminar.clone();
                            dialogos.confirmar(
                                "¿Reemplazar el archivo?",
                                &format!("Ya hay un archivo llamado «{nombre}» en esta carpeta. Si lo reemplazas, se perderá lo que tenía."),
                                "Reemplazar",
                                true,
                                move || terminar(vec![archivo.clone()]),
                            );
                        }
                        _ => terminar(vec![archivo]),
                    }
                }
                Modo::GuardarVarios => {
                    let carpeta = elegidos.into_iter().next().or_else(|| selector.current_folder());
                    let Some(carpeta) = carpeta else { return };
                    let archivos: Vec<gio::File> = nombres.iter().map(|n| carpeta.child(n)).collect();
                    terminar(archivos);
                }
            }
        })
    };
    let a = aceptar_ahora.clone();
    aceptar.connect_clicked(move |_| a());
    // Doble clic en un archivo (o Intro): como pulsar el botón
    ventana.set_default_widget(Some(&aceptar));

    let cancelar_ahora = {
        let (respuesta, ventana) = (respuesta.clone(), ventana.clone());
        move || {
            respuesta.borrow_mut().dar(CANCELADO, HashMap::new());
            ventana.destroy();
        }
    };
    let c = cancelar_ahora.clone();
    cancelar.connect_clicked(move |_| c());
    let respuesta_cerrar = respuesta.clone();
    ventana.connect_close_request(move |_| {
        respuesta_cerrar.borrow_mut().dar(CANCELADO, HashMap::new());
        glib::Propagation::Proceed
    });
    let teclas = gtk::EventControllerKey::new();
    let c = cancelar_ahora.clone();
    let d = dialogos.clone();
    teclas.connect_key_pressed(move |_, tecla, _, _| {
        if tecla == gtk::gdk::Key::Escape && !d.abierto() {
            c();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    ventana.add_controller(teclas);

    // Al guardar, el cursor en el nombre; al abrir, en la lista (nunca en Cancelar,
    // que es lo primero que GTK encontraría)
    ventana.connect_is_active_notify(glib::clone!(
        #[weak]
        selector,
        move |ventana| {
            if ventana.is_active() && gtk::prelude::GtkWindowExt::focus(ventana).is_none_or(|f| f.is::<gtk::Button>()) {
                enfocar(&selector, accion);
            }
        }
    ));
    ventana.present();
    enfocar(&selector, accion);
}

/// Pone el cursor donde toca: el nombre al guardar, la lista de archivos al abrir.
fn enfocar(selector: &gtk::FileChooserWidget, accion: gtk::FileChooserAction) {
    if accion == gtk::FileChooserAction::Save
        && let Some(texto) = descendientes(selector.upcast_ref()).into_iter().find(|w| w.is::<gtk::Text>() && w.is_visible())
    {
        texto.grab_focus();
        return;
    }
    selector.grab_focus();
}

fn descendientes(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut todos = Vec::new();
    let mut hijo = widget.first_child();
    while let Some(w) = hijo {
        todos.push(w.clone());
        todos.extend(descendientes(&w));
        hijo = w.next_sibling();
    }
    todos
}

fn filtro_a_variante(filtro: &gtk::FileFilter, nombre: &str) -> glib::Variant {
    // GTK no da las reglas de un filtro; las sacamos de su descripción en variante
    let completo = filtro.to_gvariant();
    completo.get::<Filtro>().map(|f| f.to_variant()).unwrap_or_else(|| (nombre.to_string(), Vec::<(u32, String)>::new()).to_variant())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_lo_que_pide_la_app() {
        let filtros: Vec<Filtro> = vec![("Imágenes".into(), vec![(1, "image/png".into()), (0, "*.jpg".into())])];
        let opciones: HashMap<String, glib::Variant> = HashMap::from([
            ("multiple".to_string(), true.to_variant()),
            ("accept_label".to_string(), "_Subir".to_variant()),
            ("filters".to_string(), filtros.to_variant()),
            ("current_folder".to_string(), b"/tmp\0".to_vec().to_variant()),
        ]);
        let peticion = leer_peticion(Modo::Abrir, "Subir fotos".into(), "com.example.App".into(), &opciones);
        assert!(peticion.varios);
        assert!(!peticion.carpeta);
        assert_eq!(peticion.boton.as_deref(), Some("Subir"));
        assert_eq!(peticion.filtros, filtros);
        assert_eq!(peticion.carpeta_inicial, Some(PathBuf::from("/tmp")));
    }
}
