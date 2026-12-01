//! Tu cuenta: nombre, foto y contraseña (Configuración → Tu cuenta, o pulsando tu
//! nombre en el menú inicio).
//!
//! El nombre y la foto se guardan con AccountsService (`org.freedesktop.Accounts`),
//! que es de donde los leen también la pantalla de inicio de sesión y las apps. La
//! contraseña (o un PIN de números) la cambia `kaze-clave`, que comprueba antes la
//! actual; después se le pone la misma al llavero de contraseñas.

use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use gtk::{gdk, gdk_pixbuf, gio, glib, prelude::*};

use crate::widgets::pagina::{izquierda, nota, titulo};

const CUENTAS: &str = "org.freedesktop.Accounts";
const USUARIO: &str = "org.freedesktop.Accounts.User";
/// Las fotos se guardan cuadradas y a este tamaño.
const LADO_FOTO: i32 = 256;

/// Lo que se sabe de tu cuenta.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cuenta {
    /// El nombre de usuario ("fersegv")
    pub usuario: String,
    /// El nombre completo ("Fer"), si lo has puesto
    pub nombre: String,
    /// Tu foto, si tienes
    pub foto: Option<PathBuf>,
    /// Dónde está la cuenta en AccountsService (vacío si no se ha encontrado)
    ruta: String,
}

impl Cuenta {
    /// El nombre que se enseña: el completo o, si no hay, el de usuario.
    pub fn nombre_visible(&self) -> String {
        if self.nombre.trim().is_empty() { self.usuario.clone() } else { self.nombre.clone() }
    }

    fn inicial(&self) -> String {
        self.nombre_visible().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()
    }
}

fn llamar(ruta: &str, interfaz: &str, metodo: &str, argumentos: glib::Variant) -> Result<glib::Variant, String> {
    let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).map_err(|e| e.to_string())?;
    bus.call_sync(
        Some(CUENTAS),
        ruta,
        interfaz,
        metodo,
        Some(&argumentos),
        None,
        gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION,
        3000,
        gio::Cancellable::NONE,
    )
    .map_err(|mut error| {
        gio::DBusError::strip_remote_error(&mut error);
        error.message().to_string()
    })
}

fn propiedad(ruta: &str, nombre: &str) -> Option<String> {
    let respuesta = llamar(ruta, "org.freedesktop.DBus.Properties", "Get", (USUARIO, nombre).to_variant()).ok()?;
    respuesta.child_value(0).as_variant()?.get::<String>()
}

/// Tu cuenta, tal como está ahora.
pub fn actual() -> Cuenta {
    let usuario = glib::user_name().to_string_lossy().to_string();
    let completo = glib::real_name().to_string_lossy().trim().trim_end_matches(',').to_string();
    let mut cuenta = Cuenta {
        nombre: if completo == "Unknown" { String::new() } else { completo },
        usuario,
        ..Default::default()
    };
    let encontrada = llamar("/org/freedesktop/Accounts", CUENTAS, "FindUserByName", (cuenta.usuario.as_str(),).to_variant())
        .ok()
        .and_then(|r| r.child_value(0).get::<glib::variant::ObjectPath>());
    if let Some(ruta) = encontrada {
        cuenta.ruta = ruta.as_str().to_string();
        if let Some(nombre) = propiedad(&cuenta.ruta, "RealName") {
            cuenta.nombre = nombre;
        }
        cuenta.foto = propiedad(&cuenta.ruta, "IconFile").map(PathBuf::from).filter(|f| f.is_file());
    }
    // Sin AccountsService (en desarrollo), la foto de toda la vida: ~/.face
    if cuenta.foto.is_none() {
        cuenta.foto = Some(kaze_ui::sistema::casa().join(".face")).filter(|f| f.is_file());
    }
    cuenta
}

/// Tu foto en un círculo; si no tienes, tu inicial.
pub fn avatar(cuenta: &Cuenta, lado: i32) -> gtk::Widget {
    let foto = cuenta
        .foto
        .as_ref()
        .and_then(|ruta| gdk_pixbuf::Pixbuf::from_file_at_scale(ruta, lado * 2, lado * 2, false).ok());
    let marco = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    marco.add_css_class("avatar");
    marco.set_size_request(lado, lado);
    marco.set_halign(gtk::Align::Center);
    marco.set_valign(gtk::Align::Center);
    marco.set_overflow(gtk::Overflow::Hidden);
    match foto {
        Some(foto) => {
            let imagen = gtk::Image::builder().pixel_size(lado).build();
            imagen.set_paintable(Some(&gdk::Texture::for_pixbuf(&foto)));
            marco.append(&imagen);
        }
        None => {
            let inicial = gtk::Label::new(Some(&cuenta.inicial()));
            inicial.add_css_class("avatar-inicial");
            inicial.set_size_request(lado, lado);
            // La letra crece con el círculo
            inicial.set_attributes(Some(&{
                let atributos = gtk::pango::AttrList::new();
                atributos.insert(gtk::pango::AttrSize::new_size_absolute(lado * 45 / 100 * gtk::pango::SCALE));
                atributos
            }));
            marco.append(&inicial);
        }
    }
    marco.upcast()
}

/// Recorta una imagen al cuadrado del centro y la deja a 256 px.
fn foto_cuadrada(origen: &Path) -> Result<gdk_pixbuf::Pixbuf, String> {
    let imagen = gdk_pixbuf::Pixbuf::from_file(origen).map_err(|e| e.to_string())?;
    // Las fotos del móvil vienen "tumbadas" con una nota de cómo girarlas
    let imagen = imagen.apply_embedded_orientation().unwrap_or(imagen);
    let lado = imagen.width().min(imagen.height());
    if lado < 1 {
        return Err("La imagen está vacía".into());
    }
    let recorte = imagen.new_subpixbuf((imagen.width() - lado) / 2, (imagen.height() - lado) / 2, lado, lado);
    recorte
        .scale_simple(LADO_FOTO, LADO_FOTO, gdk_pixbuf::InterpType::Hyper)
        .ok_or_else(|| "No se ha podido preparar la imagen".to_string())
}

fn poner_foto(cuenta: &Cuenta, origen: &Path) -> Result<(), String> {
    let foto = foto_cuadrada(origen)?;
    let carpeta = kaze_ui::sistema::carpeta_config();
    std::fs::create_dir_all(&carpeta).map_err(|e| e.to_string())?;
    let destino = carpeta.join("foto.png");
    foto.savev(&destino, "png", &[]).map_err(|e| e.to_string())?;
    // Donde la buscan las apps que no preguntan a AccountsService
    let _ = std::fs::copy(&destino, kaze_ui::sistema::casa().join(".face"));
    if cuenta.ruta.is_empty() {
        return Ok(());
    }
    llamar(&cuenta.ruta, USUARIO, "SetIconFile", (destino.to_string_lossy().as_ref(),).to_variant()).map(|_| ())
}

fn quitar_foto(cuenta: &Cuenta) -> Result<(), String> {
    let _ = std::fs::remove_file(kaze_ui::sistema::casa().join(".face"));
    let _ = std::fs::remove_file(kaze_ui::sistema::carpeta_config().join("foto.png"));
    if cuenta.ruta.is_empty() {
        return Ok(());
    }
    llamar(&cuenta.ruta, USUARIO, "SetIconFile", ("",).to_variant()).map(|_| ())
}

fn poner_nombre(cuenta: &Cuenta, nombre: &str) -> Result<(), String> {
    if cuenta.ruta.is_empty() {
        return Err("No se ha encontrado tu cuenta en el sistema".into());
    }
    llamar(&cuenta.ruta, USUARIO, "SetRealName", (nombre,).to_variant()).map(|_| ())
}

/// Por qué no se ha cambiado la contraseña, en cristiano. `salida` es lo que ha
/// dicho `passwd` (en inglés: se le pide así para poder entenderlo).
pub fn explicar_passwd(salida: &str) -> String {
    let texto = salida.to_lowercase();
    let motivo = texto.split("bad password:").nth(1).unwrap_or_default();
    if !motivo.is_empty() {
        let detalle = if motivo.contains("shorter") || motivo.contains("too short") {
            "es demasiado corta (al menos 8 caracteres)"
        } else if motivo.contains("dictionary") || motivo.contains("simplistic") || motivo.contains("too simple") {
            "es demasiado fácil de adivinar"
        } else if motivo.contains("similar") || motivo.contains("rotated") || motivo.contains("case changes") {
            "se parece demasiado a la de antes"
        } else if motivo.contains("same as the old") || motivo.contains("unchanged") {
            "es la misma que tenías"
        } else if motivo.contains("user name") || motivo.contains("username") {
            "contiene tu nombre de usuario"
        } else if motivo.contains("palindrome") {
            "se lee igual del derecho que del revés"
        } else if motivo.contains("classes") || motivo.contains("different characters") || motivo.contains("monotonic") {
            "tiene poca variedad: mezcla letras, números y símbolos"
        } else {
            "es demasiado sencilla"
        };
        return format!("La contraseña nueva no vale: {detalle}.");
    }
    // Si llegó a pedir la nueva, la actual era buena: lo que no ha gustado es la nueva
    if texto.contains("new password") {
        return "La contraseña nueva no vale: es demasiado corta o demasiado sencilla.".into();
    }
    if texto.contains("authentication token manipulation error") || texto.contains("authentication failure") {
        return "La contraseña actual no es correcta.".into();
    }
    "No se ha podido cambiar la contraseña.".into()
}

/// Qué quieres escribir al entrar: una contraseña de texto o un PIN de números.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tipo {
    Texto,
    Pin,
}

/// Lo mínimo que se le pide a una contraseña nueva. `None` si vale.
pub fn pega_de(tipo: Tipo, nueva: &str) -> Option<&'static str> {
    let largo = nueva.chars().count();
    match tipo {
        Tipo::Pin if !nueva.chars().all(|c| c.is_ascii_digit()) => Some("El PIN solo puede llevar números."),
        Tipo::Pin if largo < 4 => Some("El PIN tiene que tener al menos 4 números."),
        Tipo::Texto if largo < 6 => Some("La contraseña tiene que tener al menos 6 caracteres."),
        _ => None,
    }
}

const AYUDANTE: &str = "/usr/libexec/kaze-clave";

/// Cambia tu contraseña (tarda un momento: se llama desde otro hilo).
fn cambiar_clave(actual: &str, nueva: &str) -> Result<(), String> {
    let cifrada = crate::bienvenida::sistema::cifrar(nueva).filter(|_| Path::new(AYUDANTE).exists());
    if let Some(cifrada) = cifrada
        && let Ok(mut proceso) = Command::new("pkexec")
            .arg(AYUDANTE)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    {
        if let Some(mut entrada) = proceso.stdin.take() {
            let _ = entrada.write_all(format!("{actual}\n{cifrada}\n").as_bytes());
        }
        match proceso.wait().ok().and_then(|estado| estado.code()) {
            Some(0) => {
                cambiar_llavero(actual, nueva);
                return Ok(());
            }
            Some(1) => return Err("La contraseña actual no es correcta.".into()),
            // 126 y 127: pkexec no ha podido lanzarlo; se intenta con `passwd`
            Some(126 | 127) | None => {}
            Some(_) => return Err("No se ha podido cambiar la contraseña.".into()),
        }
    }
    cambiar_con_passwd(actual, nueva)
}

/// El llavero donde se guardan tus contraseñas (wifi, navegador…) se abre con la
/// de tu cuenta: se le pone también la nueva, para que siga abriéndose solo.
fn cambiar_llavero(actual: &str, nueva: &str) {
    const SECRETOS: &str = "org.freedesktop.secrets";
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return };
    let llamar = |interfaz: &str, metodo: &str, argumentos: glib::Variant| {
        bus.call_sync(
            Some(SECRETOS),
            "/org/freedesktop/secrets",
            interfaz,
            metodo,
            Some(&argumentos),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            5000,
            gio::Cancellable::NONE,
        )
    };
    let Ok(respuesta) = llamar("org.freedesktop.Secret.Service", "OpenSession", ("plain", "".to_variant()).to_variant())
    else {
        return;
    };
    let Some(sesion) = respuesta.child_value(1).get::<glib::variant::ObjectPath>() else { return };
    let secreto = |clave: &str| (sesion.clone(), Vec::<u8>::new(), clave.as_bytes().to_vec(), "text/plain");
    let Ok(llavero) = glib::variant::ObjectPath::try_from("/org/freedesktop/secrets/collection/login".to_string())
    else {
        return;
    };
    if let Err(error) = llamar(
        "org.gnome.keyring.InternalUnsupportedGuiltRiddenInterface",
        "ChangeWithMasterPassword",
        (llavero, secreto(actual), secreto(nueva)).to_variant(),
    ) {
        eprintln!("Kaze: el llavero de contraseñas se queda con la contraseña anterior: {error}");
    }
}

/// Sin `kaze-clave` (en desarrollo, o en otro sistema): con `passwd`, que tiene sus
/// propias reglas (al menos 8 caracteres y que no sea fácil de adivinar).
fn cambiar_con_passwd(actual: &str, nueva: &str) -> Result<(), String> {
    let mut proceso = Command::new("passwd")
        .env("LC_ALL", "C")
        .env("LANG", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "No se ha encontrado el programa para cambiar la contraseña.".to_string())?;
    if let Some(mut entrada) = proceso.stdin.take() {
        // Lo que pregunta: la actual, la nueva y la nueva otra vez
        let _ = entrada.write_all(format!("{actual}\n{nueva}\n{nueva}\n").as_bytes());
    }
    let resultado = proceso.wait_with_output().map_err(|e| e.to_string())?;
    if resultado.status.success() {
        return Ok(());
    }
    let salida = format!(
        "{}\n{}",
        String::from_utf8_lossy(&resultado.stdout),
        String::from_utf8_lossy(&resultado.stderr)
    );
    Err(explicar_passwd(&salida))
}

fn tarjeta(nombre: &str, detalle: &str) -> gtk::Box {
    let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 8);
    tarjeta.add_css_class("ajustes-tarjeta");
    tarjeta.append(&izquierda(gtk::Label::new(Some(nombre))));
    if !detalle.is_empty() {
        tarjeta.append(&nota(detalle));
    }
    tarjeta
}

fn campo_clave(texto: &str) -> gtk::PasswordEntry {
    let campo = gtk::PasswordEntry::builder().placeholder_text(texto).show_peek_icon(true).hexpand(true).build();
    campo.add_css_class("cuenta-campo");
    campo
}

/// La página "Tu cuenta" de Configuración.
pub fn crear(ventana: &gtk::Window) -> gtk::Box {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("ajustes-pagina");
    pagina.append(&titulo("Tu cuenta"));

    // Arriba: la foto, el nombre y el usuario
    let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    cabecera.add_css_class("ajustes-tarjeta");
    let hueco_foto = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_valign(gtk::Align::Center);
    textos.set_hexpand(true);
    let nombre_grande = gtk::Label::new(None);
    nombre_grande.add_css_class("cuenta-nombre");
    nombre_grande.set_halign(gtk::Align::Start);
    let usuario = gtk::Label::new(None);
    usuario.add_css_class("ajustes-nota");
    usuario.set_halign(gtk::Align::Start);
    textos.append(&nombre_grande);
    textos.append(&usuario);
    let cambiar_foto = gtk::Button::with_label("Cambiar foto…");
    cambiar_foto.add_css_class("ajustes-opcion");
    cambiar_foto.set_valign(gtk::Align::Center);
    let sin_foto = gtk::Button::with_label("Quitar");
    sin_foto.add_css_class("ajustes-opcion");
    sin_foto.set_valign(gtk::Align::Center);
    cabecera.append(&hueco_foto);
    cabecera.append(&textos);
    cabecera.append(&cambiar_foto);
    cabecera.append(&sin_foto);
    pagina.append(&cabecera);

    // El nombre
    let tarjeta_nombre = tarjeta("Nombre", "El que se ve en el menú inicio y en la pantalla de inicio de sesión.");
    let fila_nombre = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let campo_nombre = gtk::Entry::builder().hexpand(true).max_length(60).build();
    campo_nombre.add_css_class("cuenta-campo");
    let guardar_nombre = gtk::Button::with_label("Guardar");
    guardar_nombre.add_css_class("ajustes-opcion");
    fila_nombre.append(&campo_nombre);
    fila_nombre.append(&guardar_nombre);
    tarjeta_nombre.append(&fila_nombre);
    let aviso_nombre = nota("");
    aviso_nombre.set_visible(false);
    tarjeta_nombre.append(&aviso_nombre);
    pagina.append(&tarjeta_nombre);

    // La contraseña
    let tarjeta_clave = tarjeta(
        "Contraseña",
        "Lo que escribes al iniciar sesión y al desbloquear la pantalla: una contraseña o, si \
         prefieres algo rápido, un PIN de números. Tus contraseñas guardadas (wifi, navegador…) \
         siguen abriéndose con lo nuevo.",
    );
    let tipo = std::rc::Rc::new(std::cell::Cell::new(Tipo::Texto));
    let tipos = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    tipos.add_css_class("ajustes-opciones");
    let de_texto = gtk::Button::with_label("Contraseña");
    let de_numeros = gtk::Button::with_label("PIN de números");
    for boton in [&de_texto, &de_numeros] {
        boton.add_css_class("ajustes-opcion");
        tipos.append(boton);
    }
    de_texto.add_css_class("elegida");
    tarjeta_clave.append(&tipos);
    let clave_actual = campo_clave("Contraseña o PIN actual");
    let clave_nueva = campo_clave("Contraseña nueva");
    let clave_repetida = campo_clave("Repite la nueva");
    for campo in [&clave_actual, &clave_nueva, &clave_repetida] {
        tarjeta_clave.append(campo);
    }
    let fila_clave = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let aviso_clave = nota("");
    aviso_clave.set_hexpand(true);
    let cambiar_clave_boton = gtk::Button::with_label("Cambiar contraseña");
    cambiar_clave_boton.add_css_class("ajustes-opcion");
    cambiar_clave_boton.set_sensitive(false);
    fila_clave.append(&aviso_clave);
    fila_clave.append(&cambiar_clave_boton);
    tarjeta_clave.append(&fila_clave);
    pagina.append(&tarjeta_clave);

    // Pinta lo que hay ahora (al abrir la página y después de cada cambio)
    let pintar = {
        let (hueco_foto, nombre_grande, usuario, campo_nombre, sin_foto) =
            (hueco_foto.clone(), nombre_grande.clone(), usuario.clone(), campo_nombre.clone(), sin_foto.clone());
        std::rc::Rc::new(move |rellenar_campo: bool| {
            let cuenta = actual();
            while let Some(hijo) = hueco_foto.first_child() {
                hueco_foto.remove(&hijo);
            }
            hueco_foto.append(&avatar(&cuenta, 72));
            nombre_grande.set_text(&cuenta.nombre_visible());
            usuario.set_text(&cuenta.usuario);
            sin_foto.set_visible(cuenta.foto.is_some());
            if rellenar_campo {
                campo_nombre.set_text(&cuenta.nombre);
            }
        })
    };
    pintar(true);
    let al_ver = pintar.clone();
    pagina.connect_map(move |_| al_ver(true));

    // Foto
    let (padre, repintar) = (ventana.downgrade(), pintar.clone());
    cambiar_foto.connect_clicked(move |_| {
        let imagenes = gtk::FileFilter::new();
        imagenes.set_name(Some("Imágenes"));
        imagenes.add_pixbuf_formats();
        let filtros = gio::ListStore::new::<gtk::FileFilter>();
        filtros.append(&imagenes);
        let dialogo = gtk::FileDialog::builder().title("Elige tu foto").modal(true).filters(&filtros).build();
        let repintar = repintar.clone();
        dialogo.open(padre.upgrade().as_ref(), gio::Cancellable::NONE, move |elegido| {
            let Some(ruta) = elegido.ok().and_then(|archivo| archivo.path()) else { return };
            if let Err(error) = poner_foto(&actual(), &ruta) {
                eprintln!("Kaze Shell: no se ha podido poner la foto: {error}");
            }
            repintar(false);
        });
    });
    let repintar = pintar.clone();
    sin_foto.connect_clicked(move |_| {
        if let Err(error) = quitar_foto(&actual()) {
            eprintln!("Kaze Shell: no se ha podido quitar la foto: {error}");
        }
        repintar(false);
    });

    // Nombre
    let guardar = {
        let (campo, aviso, repintar) = (campo_nombre.clone(), aviso_nombre.clone(), pintar.clone());
        std::rc::Rc::new(move || {
            let nombre = campo.text().trim().to_string();
            let resultado = if nombre.is_empty() {
                Err("Escribe un nombre.".to_string())
            } else if nombre.contains([':', ',', '\n']) {
                Err("El nombre no puede llevar dos puntos ni comas.".to_string())
            } else {
                poner_nombre(&actual(), &nombre)
            };
            aviso.set_visible(true);
            match resultado {
                Ok(()) => {
                    aviso.set_text("Guardado.");
                    aviso.remove_css_class("cuenta-error");
                }
                Err(error) => {
                    aviso.set_text(&error);
                    aviso.add_css_class("cuenta-error");
                }
            }
            repintar(false);
        })
    };
    let al_pulsar = guardar.clone();
    guardar_nombre.connect_clicked(move |_| al_pulsar());
    campo_nombre.connect_activate(move |_| guardar());

    // Contraseña: el botón se enciende cuando las tres están escritas y las dos
    // nuevas coinciden
    let revisar = {
        let (actual, nueva, repetida, aviso, boton, tipo) = (
            clave_actual.clone(),
            clave_nueva.clone(),
            clave_repetida.clone(),
            aviso_clave.clone(),
            cambiar_clave_boton.clone(),
            tipo.clone(),
        );
        std::rc::Rc::new(move || {
            let (a, n, r) = (actual.text(), nueva.text(), repetida.text());
            let pega = if n.is_empty() { None } else { pega_de(tipo.get(), &n) };
            let mensaje = match pega {
                Some(pega) => pega,
                None if !r.is_empty() && n != r => "No coinciden: escribe lo mismo las dos veces.",
                None => "",
            };
            if mensaje.is_empty() {
                aviso.remove_css_class("cuenta-error");
            } else {
                aviso.add_css_class("cuenta-error");
            }
            aviso.set_text(mensaje);
            boton.set_sensitive(!a.is_empty() && !n.is_empty() && pega.is_none() && n == r);
        })
    };
    for (boton, otro, elegido) in [(&de_texto, &de_numeros, Tipo::Texto), (&de_numeros, &de_texto, Tipo::Pin)] {
        let (tipo, otro, nueva, repetida, cambiar, revisar) =
            (tipo.clone(), otro.clone(), clave_nueva.clone(), clave_repetida.clone(), cambiar_clave_boton.clone(), revisar.clone());
        boton.connect_clicked(move |boton| {
            tipo.set(elegido);
            boton.add_css_class("elegida");
            otro.remove_css_class("elegida");
            let (que, repite, accion) = match elegido {
                Tipo::Texto => ("Contraseña nueva", "Repite la nueva", "Cambiar contraseña"),
                Tipo::Pin => ("PIN nuevo (4 números o más)", "Repite el PIN", "Poner PIN"),
            };
            nueva.set_placeholder_text(Some(que));
            repetida.set_placeholder_text(Some(repite));
            cambiar.set_label(accion);
            revisar();
        });
    }
    for campo in [&clave_actual, &clave_nueva, &clave_repetida] {
        let revisar = revisar.clone();
        campo.connect_changed(move |_| revisar());
    }
    let (campos, aviso) = ([clave_actual.clone(), clave_nueva.clone(), clave_repetida.clone()], aviso_clave.clone());
    cambiar_clave_boton.connect_clicked(move |boton| {
        let (actual, nueva) = (campos[0].text().to_string(), campos[1].text().to_string());
        boton.set_sensitive(false);
        aviso.remove_css_class("cuenta-error");
        aviso.set_text("Un momento…");
        let (enviar, recibir) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = enviar.send_blocking(cambiar_clave(&actual, &nueva));
        });
        let (campos, aviso) = (campos.clone(), aviso.clone());
        glib::spawn_future_local(async move {
            match recibir.recv().await {
                Ok(Ok(())) => {
                    for campo in &campos {
                        campo.set_text("");
                    }
                    aviso.set_text("Hecho. La próxima vez que entres, con lo nuevo.");
                }
                Ok(Err(error)) => {
                    aviso.add_css_class("cuenta-error");
                    aviso.set_text(&error);
                }
                Err(_) => aviso.set_text(""),
            }
        });
    });
    let pulsar = cambiar_clave_boton.clone();
    clave_repetida.connect_activate(move |_| {
        if pulsar.is_sensitive() {
            pulsar.emit_clicked();
        }
    });

    pagina
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_nombre_que_se_ve() {
        let mut cuenta = Cuenta { usuario: "fersegv".into(), ..Default::default() };
        assert_eq!(cuenta.nombre_visible(), "fersegv");
        assert_eq!(cuenta.inicial(), "F");
        cuenta.nombre = "Álex".into();
        assert_eq!(cuenta.nombre_visible(), "Álex");
        assert_eq!(cuenta.inicial(), "Á");
    }

    #[test]
    fn lo_minimo_de_una_clave() {
        assert_eq!(pega_de(Tipo::Pin, "1234"), None);
        assert_eq!(pega_de(Tipo::Pin, "0000000"), None);
        assert!(pega_de(Tipo::Pin, "123").is_some());
        assert!(pega_de(Tipo::Pin, "12a4").is_some());
        assert_eq!(pega_de(Tipo::Texto, "secreta"), None);
        assert!(pega_de(Tipo::Texto, "corta").is_some());
    }

    #[test]
    fn los_errores_de_passwd_se_entienden() {
        assert_eq!(
            explicar_passwd("Current password: passwd: Authentication token manipulation error\npasswd: password unchanged"),
            "La contraseña actual no es correcta."
        );
        assert_eq!(
            explicar_passwd("New password: BAD PASSWORD: The password is shorter than 8 characters"),
            "La contraseña nueva no vale: es demasiado corta (al menos 8 caracteres)."
        );
        assert_eq!(
            explicar_passwd("BAD PASSWORD: The password fails the dictionary check - it is based on a dictionary word"),
            "La contraseña nueva no vale: es demasiado fácil de adivinar."
        );
        assert_eq!(
            explicar_passwd("Current password: New password: Retype new password: passwd: Authentication token manipulation error"),
            "La contraseña nueva no vale: es demasiado corta o demasiado sencilla."
        );
        assert_eq!(explicar_passwd("algo raro"), "No se ha podido cambiar la contraseña.");
    }
}
