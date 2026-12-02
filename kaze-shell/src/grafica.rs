//! La tarjeta gráfica y sus drivers (Configuración → Gráfica).
//!
//! Con una gráfica NVIDIA, Kaze OS se pasa a su versión con los drivers de NVIDIA:
//! lo hace `kaze-grafica` en segundo plano la primera vez que hay Internet, o
//! cuando se le pide desde aquí. Mientras tanto se usa el driver libre. Aquí se
//! enseña qué gráfica hay, con qué driver va y cómo está rindiendo, y se avisa
//! de cuándo toca reiniciar o aceptar la llave del arranque seguro.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use gtk::{glib, prelude::*};

use crate::{
    avisos::Avisos,
    widgets::pagina::{izquierda, nota, subtitulo, titulo},
};

const ESTADO: &str = "/run/kaze-grafica/estado";
const TARJETAS: &str = "/sys/bus/pci/devices";
/// La lista de hardware del sistema, para saber cómo se llama cada tarjeta.
const NOMBRES: [&str; 2] = ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"];
/// La contraseña que pide la pantalla azul del arranque seguro (la pone `kaze-grafica`).
const CLAVE_LLAVE: &str = "kazeos";

/// Lo que cuenta `kaze-grafica` en su archivo de estado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    /// Se están descargando los drivers
    Descargando,
    /// Descargados: se activan al reiniciar. Con `llave`, al reiniciar hay que
    /// aceptar la llave de los drivers (arranque seguro)
    Listo { llave: bool },
    /// Los drivers están, pero el arranque seguro no los deja cargar hasta que
    /// se acepte su llave en el próximo arranque
    Llave,
    /// Los drivers no han cargado: se usa el driver libre
    SinDriver,
    /// No se han podido descargar
    Fallo,
    /// Se han pedido y no hay Internet (o la descarga no está disponible)
    SinInternet,
}

pub fn leer(texto: &str) -> Option<Estado> {
    let mut palabras = texto.split_whitespace();
    match palabras.next()? {
        "descargando" => Some(Estado::Descargando),
        "listo" => Some(Estado::Listo { llave: palabras.next() == Some("llave") }),
        "llave" => Some(Estado::Llave),
        "sin-driver" => Some(Estado::SinDriver),
        "fallo" => Some(Estado::Fallo),
        "sin-internet" => Some(Estado::SinInternet),
        _ => None,
    }
}

/// Para probar la página sin tener la gráfica: `KAZE_GRAFICA_PRUEBA=carpeta`, con
/// las tarjetas como en /sys/bus/pci/devices y, si se quiere, un archivo `estado`.
fn de_prueba() -> Option<PathBuf> {
    std::env::var_os("KAZE_GRAFICA_PRUEBA").map(PathBuf::from)
}

fn estado_actual() -> Option<Estado> {
    let archivo = de_prueba().map(|c| c.join("estado")).unwrap_or_else(|| PathBuf::from(ESTADO));
    std::fs::read_to_string(archivo).ok().and_then(|texto| leer(&texto))
}

/// Una tarjeta gráfica del equipo.
#[derive(Debug, Clone, PartialEq)]
pub struct Tarjeta {
    pub nombre: String,
    pub nvidia: bool,
    /// De las que valen para los drivers actuales de NVIDIA (GTX 16xx, RTX 20xx o posterior)
    pub moderna: bool,
    /// El driver que la lleva ahora ("nvidia", "nouveau", "amdgpu", "i915"…); vacío si ninguno
    pub driver: String,
}

fn hex(texto: &str) -> Option<u32> {
    u32::from_str_radix(texto.trim().trim_start_matches("0x"), 16).ok()
}

/// El nombre de una tarjeta en la lista de hardware del sistema (`pci.ids`).
pub fn nombre_en(lista: &str, fabricante: u32, modelo: u32) -> Option<String> {
    let (clave_fabricante, clave_modelo) = (format!("{fabricante:04x}"), format!("{modelo:04x}"));
    let mut marca: Option<&str> = None;
    for linea in lista.lines() {
        if linea.starts_with('#') || linea.trim().is_empty() {
            continue;
        }
        if !linea.starts_with('\t') {
            if marca.is_some() {
                break;
            }
            marca = linea.strip_prefix(&clave_fabricante).map(str::trim);
        } else if let Some(marca) = marca
            && !linea.starts_with("\t\t")
            && let Some(nombre) = linea.trim_start().strip_prefix(&clave_modelo)
        {
            let nombre = nombre.trim();
            // "AD107M [GeForce RTX 4060 Max-Q / Mobile]" -> lo de entre corchetes
            let comercial = nombre.rsplit_once('[').and_then(|(_, resto)| resto.strip_suffix(']')).unwrap_or(nombre);
            let marca = match marca {
                m if m.starts_with("NVIDIA") => "NVIDIA",
                m if m.starts_with("Advanced Micro Devices") => "AMD",
                m if m.starts_with("Intel") => "Intel",
                m => m,
            };
            return Some(format!("{marca} {comercial}"));
        }
    }
    None
}

/// Las tarjetas gráficas que hay (las de NVIDIA, primero).
pub fn tarjetas(carpeta: &Path, lista: &str) -> Vec<Tarjeta> {
    let mut todas = Vec::new();
    let Ok(dispositivos) = std::fs::read_dir(carpeta) else { return todas };
    let mut rutas: Vec<PathBuf> = dispositivos.flatten().map(|d| d.path()).collect();
    rutas.sort();
    for ruta in rutas {
        let dato = |nombre: &str| std::fs::read_to_string(ruta.join(nombre)).ok().and_then(|t| hex(&t));
        let (Some(clase), Some(fabricante), Some(modelo)) = (dato("class"), dato("vendor"), dato("device")) else {
            continue;
        };
        // De tipo "pantalla" (0x03…): las de sonido de la misma tarjeta no cuentan
        if clase >> 16 != 0x03 {
            continue;
        }
        let nvidia = fabricante == 0x10de;
        let driver = std::fs::read_link(ruta.join("driver"))
            .ok()
            .and_then(|d| d.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_default();
        let nombre = nombre_en(lista, fabricante, modelo).unwrap_or_else(|| match fabricante {
            0x10de => "Gráfica NVIDIA".into(),
            0x1002 => "Gráfica AMD".into(),
            0x8086 => "Gráfica Intel".into(),
            _ => "Tarjeta gráfica".into(),
        });
        todas.push(Tarjeta { nombre, nvidia, moderna: nvidia && modelo >= 0x1e00, driver });
    }
    todas.sort_by_key(|t| !t.nvidia);
    todas
}

fn tarjetas_del_equipo() -> Vec<Tarjeta> {
    let lista = NOMBRES.iter().find_map(|ruta| std::fs::read_to_string(ruta).ok()).unwrap_or_default();
    tarjetas(&de_prueba().unwrap_or_else(|| PathBuf::from(TARJETAS)), &lista)
}

/// Lo que cuenta `nvidia-smi` de la gráfica mientras trabaja.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Medidas {
    pub nombre: String,
    pub version: String,
    pub temperatura: Option<i32>,
    pub uso: Option<i32>,
    pub memoria_usada: Option<i32>,
    pub memoria_total: Option<i32>,
    /// Vatios que gasta ahora (no todas las gráficas lo dicen)
    pub consumo: Option<i32>,
    /// Velocidad a la que va ahora, en MHz: en reposo la baja mucho
    pub velocidad: Option<i32>,
}

/// Una línea de `nvidia-smi --query-gpu=name,driver_version,temperature.gpu,
/// utilization.gpu,memory.used,memory.total,power.draw,clocks.current.graphics
/// --format=csv,noheader,nounits`.
pub fn leer_medidas(linea: &str) -> Option<Medidas> {
    let campos: Vec<&str> = linea.split(',').map(str::trim).collect();
    if campos.len() < 6 || campos[0].is_empty() {
        return None;
    }
    let numero = |texto: &str| texto.split('.').next().and_then(|t| t.parse::<i32>().ok());
    Some(Medidas {
        nombre: campos[0].to_string(),
        version: campos[1].to_string(),
        temperatura: numero(campos[2]),
        uso: numero(campos[3]),
        memoria_usada: numero(campos[4]),
        memoria_total: numero(campos[5]),
        consumo: campos.get(6).and_then(|t| numero(t)),
        velocidad: campos.get(7).and_then(|t| numero(t)),
    })
}

fn medir() -> Option<Medidas> {
    let salida = std::process::Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,driver_version,temperature.gpu,utilization.gpu,memory.used,memory.total,power.draw,clocks.current.graphics",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    if !salida.status.success() {
        return None;
    }
    String::from_utf8_lossy(&salida.stdout).lines().find_map(leer_medidas)
}

/// Una marca por sesión, para no repetir el aviso si la shell se reinicia.
fn primera_vez(estado: Estado) -> bool {
    let nombre = match estado {
        Estado::Descargando => "descargando",
        Estado::Listo { .. } => "listo",
        Estado::Llave => "llave",
        Estado::SinDriver => "sin-driver",
        Estado::Fallo => "fallo",
        Estado::SinInternet => "sin-internet",
    };
    let marca: PathBuf = glib::user_runtime_dir().join(format!("kaze-grafica-{nombre}"));
    if marca.exists() {
        return false;
    }
    let _ = std::fs::write(marca, "");
    true
}

fn reiniciar() {
    let _ = std::process::Command::new("systemctl").arg("reboot").spawn();
}

/// Avisa de lo que va pasando con los drivers. `abrir` enseña Configuración → Gráfica.
pub fn vigilar(avisos: Avisos, abrir: impl Fn() + Clone + 'static) {
    glib::timeout_add_local(Duration::from_secs(8), move || {
        let Some(estado) = estado_actual() else {
            return glib::ControlFlow::Continue;
        };
        if !primera_vez(estado) {
            return glib::ControlFlow::Continue;
        }
        let abrir = abrir.clone();
        let al_pulsar = move |accion: &str| match accion {
            "reiniciar" => reiniciar(),
            _ => abrir(),
        };
        match estado {
            Estado::Descargando => {
                avisos.publicar_sistema(
                    "Kaze",
                    "chip",
                    "Preparando tu gráfica NVIDIA",
                    "Se están descargando sus drivers. Puedes seguir usando el equipo; te aviso cuando estén.",
                    false,
                    &[("ver", "Ver cómo va")],
                    al_pulsar,
                );
            }
            Estado::Listo { llave: false } => {
                avisos.publicar_sistema(
                    "Kaze",
                    "chip",
                    "Drivers de NVIDIA listos",
                    "Se activan al reiniciar: juegos y vídeo irán mucho mejor.",
                    true,
                    &[("reiniciar", "Reiniciar ahora")],
                    al_pulsar,
                );
            }
            Estado::Listo { llave: true } | Estado::Llave => {
                avisos.publicar_sistema(
                    "Kaze",
                    "escudo",
                    "Drivers de NVIDIA: falta un paso",
                    "Al reiniciar saldrá una pantalla azul para dar permiso a los drivers. Son cuatro \
                     pasos y solo se hace una vez: míralos antes de reiniciar.",
                    true,
                    &[("ver", "Ver los pasos"), ("reiniciar", "Reiniciar ahora")],
                    al_pulsar,
                );
            }
            Estado::SinDriver => {
                avisos.publicar_sistema(
                    "Kaze",
                    "chip",
                    "Los drivers de NVIDIA no han cargado",
                    "Kaze está usando el driver libre, así que todo funciona, pero los juegos irán peor. \
                     Suele arreglarse con la siguiente actualización.",
                    false,
                    &[("ver", "Ver la gráfica")],
                    al_pulsar,
                );
            }
            Estado::Fallo | Estado::SinInternet => {}
        }
        glib::ControlFlow::Continue
    });
}

fn dato(nombre: &str) -> (gtk::Box, gtk::Label) {
    let caja = gtk::Box::new(gtk::Orientation::Vertical, 2);
    caja.set_hexpand(true);
    let valor = izquierda(gtk::Label::new(Some("—")));
    valor.add_css_class("grafica-dato");
    caja.append(&valor);
    caja.append(&nota(nombre));
    (caja, valor)
}

/// Un paso de la pantalla azul del arranque seguro, dibujado como se ve.
fn paso_llave(numero: u32, opciones: &[&str], elegida: usize, que_hacer: &str) -> gtk::Box {
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    let pantalla = gtk::Box::new(gtk::Orientation::Vertical, 2);
    pantalla.add_css_class("llave-pantalla");
    pantalla.set_valign(gtk::Align::Center);
    for (indice, opcion) in opciones.iter().enumerate() {
        let linea = izquierda(gtk::Label::new(Some(opcion)));
        linea.add_css_class("llave-opcion");
        if indice == elegida {
            linea.add_css_class("elegida");
        }
        pantalla.append(&linea);
    }
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_valign(gtk::Align::Center);
    textos.set_hexpand(true);
    let cabecera = izquierda(gtk::Label::new(Some(&format!("Paso {numero}"))));
    cabecera.add_css_class("grafica-paso");
    textos.append(&cabecera);
    textos.append(&nota(que_hacer));
    fila.append(&pantalla);
    fila.append(&textos);
    fila
}

/// Los cuatro pasos de la pantalla azul, para leerlos antes de reiniciar.
fn guia_llave() -> gtk::Box {
    let guia = gtk::Box::new(gtk::Orientation::Vertical, 12);
    guia.add_css_class("ajustes-tarjeta");
    guia.append(&izquierda(gtk::Label::new(Some("Al reiniciar: dar permiso a los drivers"))));
    guia.append(&nota(
        "Tu equipo tiene el arranque seguro activado y solo carga drivers a los que tú des permiso. Al \
         reiniciar saldrá una pantalla azul en inglés (se maneja con las flechas y Intro). Solo se hace \
         una vez. Si la pantalla se cierra sola antes de que pulses nada, no pasa nada: Kaze arranca \
         con el driver libre y te lo vuelve a ofrecer.",
    ));
    guia.append(&paso_llave(
        1,
        &["Continue boot", "Enroll MOK", "Enroll key from disk", "Enroll hash from disk"],
        1,
        "Pulsa cualquier tecla cuando aparezca y elige «Enroll MOK».",
    ));
    guia.append(&paso_llave(2, &["View key 0", "Continue"], 1, "Elige «Continue»."));
    guia.append(&paso_llave(3, &["No", "Yes"], 1, "A la pregunta «Enroll the key(s)?», elige «Yes»."));
    guia.append(&paso_llave(
        4,
        &["Password: ******", "Reboot"],
        0,
        &format!("Escribe la contraseña {CLAVE_LLAVE} (no se ve mientras la escribes), pulsa Intro y elige «Reboot»."),
    ));
    guia
}

/// La página "Gráfica" de Configuración.
pub fn pagina() -> gtk::Box {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("ajustes-pagina");
    pagina.append(&titulo("Gráfica"));
    let contenido = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.append(&contenido);

    // Lo que cambia mientras se mira: las medidas y el estado de los drivers
    let medidas: std::rc::Rc<std::cell::RefCell<Option<Medidas>>> = Default::default();
    let pedido = std::rc::Rc::new(std::cell::Cell::new(false));
    let pintado: std::rc::Rc<std::cell::RefCell<String>> = Default::default();

    let pintar = {
        let (contenido, medidas, pedido, pintado) = (contenido.clone(), medidas.clone(), pedido.clone(), pintado.clone());
        std::rc::Rc::new(move || {
            let tarjetas = tarjetas_del_equipo();
            let estado = estado_actual();
            let medidas = medidas.borrow().clone();
            let con_drivers = Path::new("/usr/share/kaze/nvidia").exists();
            // Solo se rehace la página si cambia algo de lo que enseña
            let huella = format!("{tarjetas:?}{estado:?}{medidas:?}{}{con_drivers}", pedido.get());
            if *pintado.borrow() == huella {
                return;
            }
            pintado.replace(huella);
            while let Some(hijo) = contenido.first_child() {
                contenido.remove(&hijo);
            }

            if tarjetas.is_empty() {
                let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 6);
                tarjeta.add_css_class("ajustes-tarjeta");
                tarjeta.append(&izquierda(gtk::Label::new(Some("No se ha encontrado ninguna tarjeta gráfica"))));
                tarjeta.append(&nota("Kaze está pintando la pantalla con el procesador (pasa en las máquinas virtuales)."));
                contenido.append(&tarjeta);
                return;
            }

            for tarjeta in &tarjetas {
                let caja = gtk::Box::new(gtk::Orientation::Vertical, 10);
                caja.add_css_class("ajustes-tarjeta");
                let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                cabecera.append(&kaze_ui::iconos::envuelto("chip", 22));
                let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
                textos.set_hexpand(true);
                let nombre = medidas.as_ref().filter(|_| tarjeta.nvidia).map(|m| m.nombre.clone());
                let nombre = izquierda(gtk::Label::new(Some(nombre.as_deref().unwrap_or(&tarjeta.nombre))));
                nombre.add_css_class("grafica-nombre");
                textos.append(&nombre);
                let (bien, linea) = match (tarjeta.driver.as_str(), tarjeta.nvidia) {
                    ("nvidia", _) => {
                        let version = medidas.as_ref().map(|m| format!(" {}", m.version)).unwrap_or_default();
                        (true, format!("Funcionando con los drivers de NVIDIA{version}"))
                    }
                    ("nouveau", _) => (false, "Funcionando con el driver libre (nouveau)".to_string()),
                    ("", true) => (false, "Sin driver: no se está usando".to_string()),
                    ("", false) => (false, "Sin driver".to_string()),
                    (otro, _) => (true, format!("Funcionando con su driver ({otro})")),
                };
                let situacion = izquierda(gtk::Label::new(Some(&linea)));
                situacion.add_css_class(if bien { "grafica-bien" } else { "grafica-regular" });
                textos.append(&situacion);
                cabecera.append(&textos);
                caja.append(&cabecera);

                if tarjeta.nvidia
                    && tarjeta.driver == "nvidia"
                    && let Some(m) = &medidas
                {
                    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                    fila.add_css_class("grafica-medidas");
                    let (caja_uso, uso) = dato("Trabajando");
                    let (caja_temperatura, temperatura) = dato("Temperatura");
                    let (caja_memoria, memoria) = dato("Memoria de vídeo");
                    if let Some(valor) = m.uso {
                        uso.set_text(&format!("{valor} %"));
                    }
                    if let Some(valor) = m.temperatura {
                        temperatura.set_text(&format!("{valor} °C"));
                    }
                    if let (Some(usada), Some(total)) = (m.memoria_usada, m.memoria_total) {
                        memoria.set_text(&format!("{:.1} de {:.0} GB", usada as f64 / 1024.0, total as f64 / 1024.0));
                    }
                    fila.append(&caja_uso);
                    if let Some(valor) = m.consumo {
                        let (caja_consumo, consumo) = dato("Consumo");
                        consumo.set_text(&format!("{valor} W"));
                        fila.append(&caja_consumo);
                    }
                    fila.append(&caja_temperatura);
                    fila.append(&caja_memoria);
                    caja.append(&fila);
                    caja.append(&nota(
                        "«Trabajando» es el tiempo que la gráfica ha estado ocupada, no la potencia que usa: \
                         en reposo baja mucho su velocidad, así que una animación corta ya da porcentajes altos.",
                    ));
                }
                contenido.append(&caja);
            }

            let Some(nvidia) = tarjetas.iter().find(|t| t.nvidia) else { return };
            let falta_llave = matches!(estado, Some(Estado::Listo { llave: true } | Estado::Llave));
            let boton_reiniciar = || {
                let boton = gtk::Button::with_label("Reiniciar ahora");
                boton.add_css_class("ajustes-opcion");
                boton.add_css_class("elegida");
                boton.set_valign(gtk::Align::Center);
                boton.connect_clicked(|_| reiniciar());
                boton
            };
            let aviso = |nombre: &str, detalle: &str, boton: Option<gtk::Button>| {
                let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                fila.add_css_class("ajustes-tarjeta");
                let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
                textos.set_hexpand(true);
                textos.append(&izquierda(gtk::Label::new(Some(nombre))));
                textos.append(&nota(detalle));
                fila.append(&textos);
                if let Some(boton) = boton {
                    fila.append(&boton);
                }
                fila
            };

            if nvidia.driver == "nvidia" {
                return;
            }
            contenido.append(&subtitulo("Drivers de NVIDIA"));
            if falta_llave {
                contenido.append(&aviso(
                    "Ya están descargados: falta darles permiso",
                    "Lee los cuatro pasos de abajo y reinicia cuando quieras.",
                    Some(boton_reiniciar()),
                ));
                contenido.append(&guia_llave());
            } else if estado == Some(Estado::Listo { llave: false }) {
                contenido.append(&aviso(
                    "Ya están descargados",
                    "Se activan al reiniciar el equipo.",
                    Some(boton_reiniciar()),
                ));
            } else if estado == Some(Estado::Descargando) || (pedido.get() && estado.is_none()) {
                let girando = gtk::Spinner::new();
                girando.start();
                let fila = aviso(
                    "Descargando los drivers…",
                    "Son unos 5 GB: tarda según tu conexión. Puedes seguir usando el equipo y cerrar esta \
                     ventana; Kaze te avisa cuando estén.",
                    None,
                );
                fila.append(&girando);
                contenido.append(&fila);
            } else if con_drivers {
                contenido.append(&aviso(
                    "No han podido cargar",
                    "Kaze está usando el driver libre: todo funciona, pero los juegos y el vídeo rinden menos. \
                     Suele arreglarse con la siguiente actualización del sistema.",
                    None,
                ));
            } else if nvidia.moderna {
                let instalar = gtk::Button::with_label("Instalar drivers de NVIDIA");
                instalar.add_css_class("ajustes-opcion");
                instalar.add_css_class("elegida");
                instalar.set_valign(gtk::Align::Center);
                let al_pedir = pedido.clone();
                instalar.connect_clicked(move |boton| {
                    boton.set_sensitive(false);
                    al_pedir.set(true);
                    let _ = std::fs::remove_file(glib::user_runtime_dir().join("kaze-grafica-listo"));
                    let _ = std::process::Command::new("systemctl")
                        .args(["start", "--no-block", "kaze-grafica-ahora.service"])
                        .spawn()
                        .map(|mut hijo| std::thread::spawn(move || hijo.wait()));
                });
                let detalle = match estado {
                    Some(Estado::SinInternet) => {
                        "No se han podido descargar: comprueba que hay Internet y vuelve a intentarlo."
                    }
                    Some(Estado::Fallo) => "La última descarga no terminó bien. Puedes volver a intentarlo.",
                    _ => {
                        "Tu gráfica va ahora con el driver libre. Con los de NVIDIA rinde mucho más en juegos y \
                         vídeo. Se descargan (unos 5 GB) mientras sigues usando el equipo y se activan al reiniciar."
                    }
                };
                if matches!(estado, Some(Estado::SinInternet | Estado::Fallo)) {
                    pedido.set(false);
                }
                contenido.append(&aviso("Instalar los drivers de NVIDIA", detalle, Some(instalar)));
            } else {
                contenido.append(&aviso(
                    "Esta gráfica usa el driver libre",
                    "Los drivers de NVIDIA que trae Kaze OS son para las GTX 16xx, RTX 20xx y posteriores. \
                     Los de tarjetas anteriores llegarán más adelante.",
                    None,
                ));
            }
        })
    };

    // Mientras la página se ve: medidas nuevas cada tres segundos (en otro hilo,
    // `nvidia-smi` tarda un momento) y el estado de los drivers
    let viva = std::rc::Rc::new(std::cell::Cell::new(false));
    let (al_ver, viva_al_ver, medidas_al_ver) = (pintar.clone(), viva.clone(), medidas.clone());
    pagina.connect_map(move |_| {
        if viva_al_ver.replace(true) {
            return;
        }
        al_ver();
        let (pintar, viva, medidas) = (al_ver.clone(), viva_al_ver.clone(), medidas_al_ver.clone());
        glib::spawn_future_local(async move {
            while viva.get() {
                let nuevas = gtk::gio::spawn_blocking(medir).await.ok().flatten();
                if !viva.get() {
                    break;
                }
                medidas.replace(nuevas);
                pintar();
                glib::timeout_future(Duration::from_secs(3)).await;
            }
        });
    });
    pagina.connect_unmap(move |_| viva.set(false));

    pagina
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn estados() {
        assert_eq!(leer("descargando\n"), Some(Estado::Descargando));
        assert_eq!(leer("listo"), Some(Estado::Listo { llave: false }));
        assert_eq!(leer("listo llave\n"), Some(Estado::Listo { llave: true }));
        assert_eq!(leer("listo ghcr.io/fersegv/kaze-os-nvidia:latest"), Some(Estado::Listo { llave: false }));
        assert_eq!(leer("llave"), Some(Estado::Llave));
        assert_eq!(leer("sin-driver arranque-seguro"), Some(Estado::SinDriver));
        assert_eq!(leer("fallo"), Some(Estado::Fallo));
        assert_eq!(leer("sin-internet"), Some(Estado::SinInternet));
        assert_eq!(leer(""), None);
        assert_eq!(leer("otra cosa"), None);
    }

    const LISTA: &str = "# comentario\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t15bf  Phoenix1\n10de  NVIDIA Corporation\n\t1c03  GP106 [GeForce GTX 1060 6GB]\n\t28e0  AD107M [GeForce RTX 4060 Max-Q / Mobile]\n\t\t17aa 3b5c  Algo de Lenovo\n8086  Intel Corporation\n\t28e0  Otra cosa\n";

    #[test]
    fn nombres_de_las_tarjetas() {
        assert_eq!(nombre_en(LISTA, 0x10de, 0x28e0).as_deref(), Some("NVIDIA GeForce RTX 4060 Max-Q / Mobile"));
        assert_eq!(nombre_en(LISTA, 0x1002, 0x15bf).as_deref(), Some("AMD Phoenix1"));
        assert_eq!(nombre_en(LISTA, 0x8086, 0x28e0).as_deref(), Some("Intel Otra cosa"));
        assert_eq!(nombre_en(LISTA, 0x10de, 0x9999), None);
        assert_eq!(nombre_en(LISTA, 0x1234, 0x28e0), None);
    }

    #[test]
    fn tarjetas_del_sistema() {
        let base = std::env::temp_dir().join(format!("kaze-grafica-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let poner = |nombre: &str, clase: &str, fabricante: &str, modelo: &str| {
            let carpeta = base.join(nombre);
            std::fs::create_dir_all(&carpeta).unwrap();
            std::fs::write(carpeta.join("class"), clase).unwrap();
            std::fs::write(carpeta.join("vendor"), fabricante).unwrap();
            std::fs::write(carpeta.join("device"), modelo).unwrap();
        };
        poner("0000:05:00.0", "0x030000\n", "0x1002\n", "0x15bf\n");
        poner("0000:01:00.0", "0x030000\n", "0x10de\n", "0x28e0\n");
        poner("0000:01:00.1", "0x040300\n", "0x10de\n", "0x22be\n");
        let todas = tarjetas(&base, LISTA);
        assert_eq!(todas.len(), 2);
        assert!(todas[0].nvidia && todas[0].moderna);
        assert_eq!(todas[0].nombre, "NVIDIA GeForce RTX 4060 Max-Q / Mobile");
        assert!(!todas[1].nvidia);
        assert_eq!(todas[1].driver, "");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn medidas_de_nvidia_smi() {
        let m = leer_medidas("NVIDIA GeForce RTX 4060 Laptop GPU, 620.73.04, 47, 12, 1532, 8188").unwrap();
        assert_eq!(m.nombre, "NVIDIA GeForce RTX 4060 Laptop GPU");
        assert_eq!(m.version, "620.73.04");
        assert_eq!((m.temperatura, m.uso), (Some(47), Some(12)));
        assert_eq!((m.memoria_usada, m.memoria_total), (Some(1532), Some(8188)));
        assert!(leer_medidas("").is_none());
        assert_eq!((m.consumo, m.velocidad), (None, None));
        let rara = leer_medidas("GPU, 1.0, [N/A], [N/A], 10, 20").unwrap();
        assert_eq!(rara.temperatura, None);
        let completa = leer_medidas("NVIDIA GeForce RTX 4060 Laptop GPU, 620.73.04, 47, 12, 1532, 8188, 14.52, 210").unwrap();
        assert_eq!((completa.consumo, completa.velocidad), (Some(14), Some(210)));
        let sin_vatios = leer_medidas("GPU, 1.0, 40, 3, 10, 20, [N/A], 300").unwrap();
        assert_eq!((sin_vatios.consumo, sin_vatios.velocidad), (None, Some(300)));
    }
}
