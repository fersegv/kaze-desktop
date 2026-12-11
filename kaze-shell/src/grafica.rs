//! La tarjeta gráfica y sus drivers (Configuración → Gráfica).
//!
//! Con una gráfica NVIDIA, Kaze OS se pasa a su versión con los drivers de NVIDIA:
//! lo hace `kaze-grafica` en segundo plano la primera vez que hay Internet, o
//! cuando se le pide desde aquí. Mientras tanto se usa el driver libre. Aquí se
//! enseña qué gráfica hay, con qué driver va y cómo está rindiendo, y se avisa
//! de cuándo toca reiniciar o aceptar la llave del arranque seguro.
//!
//! El driver de NVIDIA viene dentro de Kaze OS y se pone al día con él: aquí se
//! ve cuál hay puesto, se puede buscar uno nuevo y se avisa cuando llega.
//! También se elige con qué se pinta (la gráfica o el procesador) y el modo ligero.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use gtk::{glib, prelude::*};

use kaze_ipc::{InfoEfectos, InfoGrafica, Ligero, MotivoProcesador, Orden, Pintado};

use crate::{
    actualizaciones::{Paso, Que},
    avisos::Avisos,
    widgets::pagina::{izquierda, nota, subtitulo, titulo},
};

const ESTADO: &str = "/run/kaze-grafica/estado";
/// Lo que apunta `kaze-actualizar`: el driver puesto y el de la versión descargada.
const DRIVER: &str = "/run/kaze-actualizar/driver";
const ACTUALIZAR: &str = "/run/kaze-actualizar/estado";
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
    /// Esta versión de Kaze OS trae el driver de otra generación de tarjetas
    OtroDriver,
    /// Se ha buscado y no hay driver de NVIDIA para esta tarjeta
    SinVersion,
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
        "otro-driver" => Some(Estado::OtroDriver),
        "sin-version" => Some(Estado::SinVersion),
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

/// El driver de NVIDIA que hay puesto y el que trae la versión de Kaze OS ya
/// descargada (vacío si no lo trae o no hay ninguna).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Driver {
    pub puesto: String,
    pub preparado: String,
}

impl Driver {
    /// La versión que se activará al reiniciar, si es otra que la puesta.
    pub fn nuevo(&self) -> Option<&str> {
        (!self.preparado.is_empty() && !self.puesto.is_empty() && self.preparado != self.puesto)
            .then_some(self.preparado.as_str())
    }
}

pub fn leer_driver(texto: &str) -> Driver {
    let valor = |clave: &str| {
        texto
            .lines()
            .find_map(|linea| linea.strip_prefix(clave)?.strip_prefix('='))
            .map(|v| v.trim().to_string())
            .unwrap_or_default()
    };
    Driver { puesto: valor("puesto"), preparado: valor("preparado") }
}

fn driver_actual() -> Driver {
    let archivo = de_prueba().map(|c| c.join("driver")).unwrap_or_else(|| PathBuf::from(DRIVER));
    std::fs::read_to_string(archivo).map(|texto| leer_driver(&texto)).unwrap_or_default()
}

fn paso_de_actualizar() -> Option<Paso> {
    let archivo = de_prueba().map(|c| c.join("actualizar")).unwrap_or_else(|| PathBuf::from(ACTUALIZAR));
    std::fs::read_to_string(archivo).ok().and_then(|texto| crate::actualizaciones::leer_paso(&texto))
}

/// El driver de NVIDIA que le toca a una tarjeta, según su generación. Lo mismo
/// que decide `kaze-grafica familia` en el sistema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Familia {
    /// GTX 16xx, RTX 20xx y posteriores: el driver actual
    Moderna,
    /// GTX 745/750, GTX 9xx, GTX 10xx, GT 1030…: el driver 580
    Lts,
    /// Anteriores: NVIDIA ya no publica un driver que valga
    Antigua,
}

pub fn familia_de(modelo: u32) -> Familia {
    match modelo {
        0x1e00.. => Familia::Moderna,
        0x1340.. => Familia::Lts,
        _ => Familia::Antigua,
    }
}

/// El driver de NVIDIA que trae esta versión de Kaze OS (lo que pone en
/// /usr/share/kaze/nvidia), si trae alguno.
pub fn de_esta_version(marca: Option<&str>) -> Option<Familia> {
    match marca?.trim() {
        "580" => Some(Familia::Lts),
        _ => Some(Familia::Moderna),
    }
}

fn version_del_sistema() -> Option<Familia> {
    let archivo = de_prueba().map(|c| c.join("nvidia")).unwrap_or_else(|| PathBuf::from("/usr/share/kaze/nvidia"));
    de_esta_version(std::fs::read_to_string(archivo).ok().as_deref())
}

/// Lo que se dice de los drivers de NVIDIA cuando la tarjeta va con el driver
/// libre y no hay nada descargándose ni esperando.
pub struct SinDrivers {
    pub titulo: &'static str,
    pub detalle: &'static str,
    /// Si se ofrece buscar el driver ahora
    pub buscar: bool,
}

pub fn sin_sus_drivers(familia: Familia, version: Option<Familia>) -> SinDrivers {
    if familia == Familia::Antigua {
        return SinDrivers {
            titulo: "No hay driver de NVIDIA para esta tarjeta",
            detalle: "NVIDIA dejó de publicar drivers para esta generación y los últimos no funcionan con \
                      los sistemas actuales. Va con el driver libre: vale para trabajar, navegar y ver vídeo, \
                      no para juegos exigentes.",
            buscar: false,
        };
    }
    if version == Some(familia) {
        return SinDrivers {
            titulo: "El driver no ha podido cargar",
            detalle: "Mientras tanto la gráfica va con el driver libre y rinde poco. \
                      Reinicia el equipo; si sigue igual, crea un informe del equipo en Configuración → \
                      Actualizaciones para ver qué pasa.",
            buscar: false,
        };
    }
    SinDrivers {
        titulo: "Tu gráfica todavía no tiene su driver de NVIDIA",
        detalle: match familia {
            Familia::Lts => {
                "A esta tarjeta le toca el driver 580 de NVIDIA, el último para su generación. Kaze lo \
                 descarga solo cuando hay Internet (unos 5 GB) y se activa al reiniciar; también puedes \
                 buscarlo ahora. Con él rinde mucho más."
            }
            _ => {
                "Kaze descarga solo el driver de NVIDIA cuando hay Internet (unos 5 GB) y se activa al \
                 reiniciar; también puedes buscarlo ahora. Con él rinde mucho más en juegos y vídeo."
            }
        },
        buscar: true,
    }
}

/// Con qué se está pintando ahora, en una frase.
pub fn texto_pintado(grafica: &InfoGrafica) -> &'static str {
    match grafica.con_procesador {
        None => "Ahora: con la gráfica.",
        Some(MotivoProcesador::Elegido) => "Ahora: con el procesador, porque lo has elegido.",
        Some(MotivoProcesador::DriverFlojo) => {
            "Ahora: con el procesador, porque esta gráfica no rinde con el driver libre."
        }
        Some(MotivoProcesador::SinAceleracion) => {
            "Ahora: con el procesador, porque este equipo no tiene aceleración gráfica."
        }
    }
}

/// Una tarjeta gráfica del equipo.
#[derive(Debug, Clone, PartialEq)]
pub struct Tarjeta {
    pub nombre: String,
    pub nvidia: bool,
    /// Si es de NVIDIA, el driver que le toca por su generación
    pub familia: Option<Familia>,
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
        todas.push(Tarjeta { nombre, nvidia, familia: nvidia.then(|| familia_de(modelo)), driver });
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
    // Sin su driver cargado, `nvidia-smi` solo consigue que el sistema intente
    // cargarlo otra vez (y vuelva a fallar)
    if !Path::new("/sys/module/nvidia").exists() {
        return None;
    }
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
        Estado::OtroDriver => "otro-driver",
        Estado::SinVersion => "sin-version",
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

/// Cada cuánto se mide la gráfica con la página abierta. Preguntarle a
/// `nvidia-smi` no sale gratis: en tarjetas modestas cada pregunta puede dar un
/// pequeño tirón, así que se pregunta poco.
const MEDIR_CADA: Duration = Duration::from_secs(10);

/// Cada cuánto se mira si la versión de Kaze OS descargada trae un driver nuevo.
const MIRAR_DRIVER: Duration = Duration::from_secs(30 * 60);

/// La versión de driver de la que ya se avisó (para no repetirlo en cada sesión).
fn driver_avisado() -> PathBuf {
    glib::user_data_dir().join("kaze/driver-avisado")
}

/// Avisa cuando la versión de Kaze OS descargada trae un driver de NVIDIA nuevo.
fn vigilar_driver(avisos: Avisos, abrir: impl Fn() + Clone + 'static) {
    let mirar = move || {
        let Some(nuevo) = driver_actual().nuevo().map(str::to_string) else { return };
        let marca = driver_avisado();
        if std::fs::read_to_string(&marca).is_ok_and(|avisado| avisado.trim() == nuevo) {
            return;
        }
        if let Some(carpeta) = marca.parent() {
            let _ = std::fs::create_dir_all(carpeta);
        }
        let _ = std::fs::write(&marca, &nuevo);
        let abrir = abrir.clone();
        avisos.publicar_sistema(
            "Kaze",
            "chip",
            &format!("Driver nuevo de NVIDIA: versión {nuevo}"),
            "Ya está descargado con la última versión de Kaze OS. Se activa al reiniciar el equipo.",
            false,
            &[("reiniciar", "Reiniciar ahora"), ("ver", "Ver la gráfica")],
            move |accion: &str| match accion {
                "reiniciar" => reiniciar(),
                _ => abrir(),
            },
        );
    };
    // Se pide a `kaze-actualizar` que apunte cómo está el sistema y, un momento
    // después, se lee lo que ha apuntado
    let ronda = move || {
        if !tarjetas_del_equipo().iter().any(|t| t.driver == "nvidia") {
            return;
        }
        crate::actualizaciones::pedir("info");
        let mirar = mirar.clone();
        let espera = if de_prueba().is_some() { 1 } else { 15 };
        glib::timeout_add_local_once(Duration::from_secs(espera), mirar);
    };
    // La primera, cuando el equipo ya ha terminado de arrancar
    let primera = ronda.clone();
    let espera = if de_prueba().is_some() { 5 } else { 120 };
    glib::timeout_add_local_once(Duration::from_secs(espera), primera);
    glib::timeout_add_local(MIRAR_DRIVER, move || {
        ronda();
        glib::ControlFlow::Continue
    });
}

/// Avisa de lo que va pasando con los drivers. `abrir` enseña Configuración → Gráfica.
pub fn vigilar(avisos: Avisos, abrir: impl Fn() + Clone + 'static) {
    vigilar_driver(avisos.clone(), abrir.clone());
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
                    "Se está descargando su driver. Puedes seguir usando el equipo; te aviso cuando estén.",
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
                    "El driver de NVIDIA no ha cargado",
                    "La gráfica va con el driver libre mientras tanto y rinde poco. Prueba a reiniciar el \
                     equipo.",
                    false,
                    &[("ver", "Ver la gráfica")],
                    al_pulsar,
                );
            }
            Estado::Fallo | Estado::SinInternet | Estado::OtroDriver | Estado::SinVersion => {}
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

/// Una tarjeta con varias opciones, de las que una está elegida.
fn fila_opciones<T: Copy + PartialEq + 'static>(
    nombre: &str,
    detalle: &str,
    ahora: &str,
    opciones: &[(T, &str)],
    elegida: T,
    al_elegir: impl Fn(T) + Clone + 'static,
) -> gtk::Box {
    let caja = gtk::Box::new(gtk::Orientation::Vertical, 8);
    caja.add_css_class("ajustes-tarjeta");
    caja.append(&izquierda(gtk::Label::new(Some(nombre))));
    caja.append(&nota(detalle));
    let botones = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    botones.add_css_class("ajustes-opciones");
    for (valor, texto) in opciones {
        let boton = gtk::Button::with_label(texto);
        boton.add_css_class("ajustes-opcion");
        if *valor == elegida {
            boton.add_css_class("elegida");
        }
        let (valor, al_elegir) = (*valor, al_elegir.clone());
        boton.connect_clicked(move |_| al_elegir(valor));
        botones.append(&boton);
    }
    caja.append(&botones);
    caja.append(&nota(ahora));
    caja
}

/// Cuándo se tocó por última vez lo que cuenta `kaze-actualizar`.
fn actualizar_tocado() -> Option<std::time::SystemTime> {
    let archivo = de_prueba().map(|c| c.join("actualizar")).unwrap_or_else(|| PathBuf::from(ACTUALIZAR));
    std::fs::metadata(archivo).and_then(|datos| datos.modified()).ok()
}

/// Lo que rehace la página con lo que haya ahora.
type Pintar = std::rc::Rc<dyn Fn()>;

/// La página "Gráfica" de Configuración y cómo ponerla al día.
pub fn pagina(canal: crate::ipc::Canal) -> (gtk::Box, crate::juegos::AlDia) {
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };

    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("ajustes-pagina");
    pagina.append(&titulo("Gráfica"));
    let contenido = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.append(&contenido);

    // Lo que cambia mientras se mira: las medidas, el estado de los drivers y lo
    // que cuenta Kaze de cómo está pintando
    let medidas: Rc<RefCell<Option<Medidas>>> = Default::default();
    let pedido = Rc::new(Cell::new(false));
    let pintado: Rc<RefCell<String>> = Default::default();
    let visto: Rc<RefCell<(InfoGrafica, InfoEfectos)>> = Default::default();
    // Se ha elegido otra forma de pintar: vale desde el siguiente inicio de sesión
    let cambiado = Rc::new(Cell::new(false));
    // Buscando un driver nuevo (desde cuándo) y cómo acabó la última búsqueda
    let buscando: Rc<Cell<Option<std::time::SystemTime>>> = Default::default();
    let comprobado: Rc<Cell<Option<bool>>> = Default::default();
    let repintar: Rc<RefCell<Option<Pintar>>> = Default::default();

    let pintar: Pintar = {
        let (contenido, medidas, pedido, pintado) = (contenido.clone(), medidas.clone(), pedido.clone(), pintado.clone());
        let (visto, cambiado, buscando, comprobado, repintar) =
            (visto.clone(), cambiado.clone(), buscando.clone(), comprobado.clone(), repintar.clone());
        Rc::new(move || {
            let tarjetas = tarjetas_del_equipo();
            let estado = estado_actual();
            let medidas = medidas.borrow().clone();
            let con_drivers = de_prueba().map(|c| c.join("nvidia")).unwrap_or_else(|| PathBuf::from("/usr/share/kaze/nvidia")).exists();
            let driver = driver_actual();
            let (grafica, efectos) = visto.borrow().clone();
            // La búsqueda de driver termina cuando `kaze-actualizar` dice cómo ha ido
            if let Some(desde) = buscando.get()
                && actualizar_tocado().is_some_and(|tocado| tocado >= desde)
            {
                match paso_de_actualizar() {
                    Some(Paso::Lista) => {
                        buscando.set(None);
                        comprobado.set(Some(true));
                    }
                    Some(Paso::Fallo(Que::Aplicar | Que::Comprobar)) => {
                        buscando.set(None);
                        comprobado.set(Some(false));
                    }
                    _ => {}
                }
            }
            // Solo se rehace la página si cambia algo de lo que enseña
            let huella = format!(
                "{tarjetas:?}{estado:?}{medidas:?}{}{con_drivers}{driver:?}{grafica:?}{efectos:?}{}{}{:?}",
                pedido.get(),
                cambiado.get(),
                buscando.get().is_some(),
                comprobado.get()
            );
            if *pintado.borrow() == huella {
                return;
            }
            pintado.replace(huella);
            while let Some(hijo) = contenido.first_child() {
                contenido.remove(&hijo);
            }
            let repintar = repintar.clone();
            let otra_vez = move || {
                if let Some(pintar) = repintar.borrow().clone() {
                    pintar();
                }
            };

            // Con qué se pinta y el modo ligero: valen para cualquier gráfica
            let como_se_pinta = {
                let (canal, cambiado, otra_vez) = (canal.clone(), cambiado.clone(), otra_vez.clone());
                let mut ahora = texto_pintado(&grafica).to_string();
                if cambiado.get() {
                    ahora.push_str(" Lo que has elegido se aplicará al volver a iniciar sesión.");
                }
                fila_opciones(
                    "Pintar las apps",
                    "En automático se usa la gráfica, salvo que no rinda con el driver que tiene: entonces las \
                     apps pintan con el procesador, que va más suelto.",
                    &ahora,
                    &[
                        (Pintado::Auto, "Automático"),
                        (Pintado::Grafica, "Con la gráfica"),
                        (Pintado::Procesador, "Con el procesador"),
                    ],
                    grafica.pintado,
                    move |modo| {
                        cambiado.set(true);
                        canal.enviar(&Orden::Pintado { modo });
                        otra_vez();
                    },
                )
            };
            let modo_ligero = {
                let canal = canal.clone();
                fila_opciones(
                    "Modo ligero",
                    "Animaciones más cortas, para que Kaze vaya suelto con gráficas modestas. En automático \
                     se activa solo cuando hace falta.",
                    if efectos.ligero_ahora { "Ahora: activado." } else { "Ahora: apagado." },
                    &[(Ligero::Auto, "Automático"), (Ligero::Siempre, "Siempre"), (Ligero::Nunca, "Nunca")],
                    efectos.ligero,
                    move |modo| canal.enviar(&Orden::Ligero { modo }),
                )
            };
            let al_final = |contenido: &gtk::Box| {
                contenido.append(&subtitulo("Cómo se pinta"));
                contenido.append(&como_se_pinta);
                contenido.append(&modo_ligero);
            };

            if tarjetas.is_empty() {
                let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 6);
                tarjeta.add_css_class("ajustes-tarjeta");
                tarjeta.append(&izquierda(gtk::Label::new(Some("No se ha encontrado ninguna tarjeta gráfica"))));
                tarjeta.append(&nota("Kaze está pintando la pantalla con el procesador (pasa en las máquinas virtuales)."));
                contenido.append(&tarjeta);
                al_final(&contenido);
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

            let Some(nvidia) = tarjetas.iter().find(|t| t.nvidia) else {
                if !tarjetas.is_empty() {
                    let caja = gtk::Box::new(gtk::Orientation::Vertical, 2);
                    caja.add_css_class("ajustes-tarjeta");
                    caja.append(&izquierda(gtk::Label::new(Some("El driver viene con Kaze"))));
                    caja.append(&nota(
                        "Las gráficas de Intel y AMD llevan su driver dentro del sistema: no hay nada que \
                         instalar y se pone al día solo con cada actualización de Kaze OS.",
                    ));
                    contenido.append(&subtitulo("Driver"));
                    contenido.append(&caja);
                }
                al_final(&contenido);
                return;
            };
            let familia = nvidia.familia.unwrap_or(Familia::Moderna);
            let version = version_del_sistema();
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
                // El driver viene con Kaze OS: cuál hay, si ha llegado uno nuevo, y buscarlo
                contenido.append(&subtitulo("Drivers de NVIDIA"));
                let version = medidas.as_ref().map(|m| m.version.clone()).filter(|v| !v.is_empty()).unwrap_or(driver.puesto.clone());
                if let Some(nuevo) = driver.nuevo() {
                    contenido.append(&aviso(
                        &format!("Driver nuevo descargado: versión {nuevo}"),
                        &format!("Ahora tienes la {}. La nueva se activa al reiniciar el equipo.", driver.puesto),
                        Some(boton_reiniciar()),
                    ));
                } else if buscando.get().is_some() {
                    let girando = gtk::Spinner::new();
                    girando.start();
                    let fila = aviso(
                        "Buscando un driver nuevo…",
                        "El driver viene dentro de Kaze OS: se mira si hay una versión nueva del sistema y, \
                         si la hay, se descarga. Puedes seguir usando el equipo.",
                        None,
                    );
                    fila.append(&girando);
                    contenido.append(&fila);
                } else {
                    let buscar = gtk::Button::with_label("Buscar actualización");
                    buscar.add_css_class("ajustes-opcion");
                    buscar.set_valign(gtk::Align::Center);
                    let ya_comprobado = comprobado.get();
                    let (buscando, comprobado, otra_vez) = (buscando.clone(), comprobado.clone(), otra_vez.clone());
                    buscar.connect_clicked(move |_| {
                        buscando.set(Some(std::time::SystemTime::now()));
                        comprobado.set(None);
                        crate::actualizaciones::pedir("aplicar");
                        otra_vez();
                    });
                    let detalle = match ya_comprobado {
                        Some(true) => "Está al día: no hay un driver más nuevo publicado para Kaze OS.",
                        Some(false) => "No se ha podido comprobar. Mira que haya Internet y vuelve a intentarlo.",
                        None => {
                            "El driver se pone al día junto con Kaze OS, y Kaze te avisa cuando llega uno \
                             nuevo. También puedes buscarlo ahora."
                        }
                    };
                    let nombre = if version.is_empty() {
                        "Driver de NVIDIA instalado".to_string()
                    } else {
                        format!("Versión instalada: {version}")
                    };
                    contenido.append(&aviso(&nombre, detalle, Some(buscar)));
                }
                al_final(&contenido);
                return;
            }
            contenido.append(&subtitulo("Drivers de NVIDIA"));
            if falta_llave {
                contenido.append(&aviso(
                    "Ya está descargado: falta darle permiso",
                    "Lee los cuatro pasos de abajo y reinicia cuando quieras.",
                    Some(boton_reiniciar()),
                ));
                contenido.append(&guia_llave());
            } else if estado == Some(Estado::Listo { llave: false }) {
                contenido.append(&aviso(
                    "Ya está descargado",
                    "Se activa al reiniciar el equipo.",
                    Some(boton_reiniciar()),
                ));
            } else if estado == Some(Estado::Descargando) || (pedido.get() && estado.is_none()) {
                let girando = gtk::Spinner::new();
                girando.start();
                let fila = aviso(
                    "Descargando el driver…",
                    "Son unos 5 GB: tarda según tu conexión. Puedes seguir usando el equipo y cerrar esta \
                     ventana; Kaze te avisa cuando esté.",
                    None,
                );
                fila.append(&girando);
                contenido.append(&fila);
            } else {
                let que = sin_sus_drivers(familia, version);
                let buscar = que.buscar.then(|| {
                    let buscar = gtk::Button::with_label("Buscar driver para mi gráfica");
                    buscar.add_css_class("ajustes-opcion");
                    buscar.add_css_class("elegida");
                    buscar.set_valign(gtk::Align::Center);
                    let al_pedir = pedido.clone();
                    buscar.connect_clicked(move |boton| {
                        boton.set_sensitive(false);
                        al_pedir.set(true);
                        let _ = std::fs::remove_file(glib::user_runtime_dir().join("kaze-grafica-listo"));
                        let _ = std::process::Command::new("systemctl")
                            .args(["start", "--no-block", "kaze-grafica-ahora.service"])
                            .spawn()
                            .map(|mut hijo| std::thread::spawn(move || hijo.wait()));
                    });
                    buscar
                });
                let detalle = match estado {
                    Some(Estado::SinInternet) if que.buscar => {
                        "No se ha podido descargar: comprueba que hay Internet y vuelve a intentarlo. Si lo \
                         hay, puede que esa versión de Kaze OS aún no esté publicada: prueba más tarde."
                    }
                    Some(Estado::Fallo) if que.buscar => {
                        "La última descarga no terminó bien. Puedes volver a intentarlo."
                    }
                    _ => que.detalle,
                };
                if matches!(estado, Some(Estado::SinInternet | Estado::Fallo | Estado::SinVersion)) {
                    pedido.set(false);
                }
                contenido.append(&aviso(que.titulo, detalle, buscar));
            }
            al_final(&contenido);
        })
    };
    repintar.replace(Some(pintar.clone()));

    // Mientras la página se ve: medidas nuevas cada diez segundos (en otro hilo,
    // `nvidia-smi` tarda un momento) y el estado de los drivers. La primera
    // medida espera a que la página haya terminado de aparecer: si no, mide el
    // trabajo de enseñarla
    let viva = Rc::new(Cell::new(false));
    let (al_ver, viva_al_ver, medidas_al_ver) = (pintar.clone(), viva.clone(), medidas.clone());
    pagina.connect_map(move |_| {
        if viva_al_ver.replace(true) {
            return;
        }
        al_ver();
        crate::actualizaciones::pedir("info");
        let (pintar, viva, medidas) = (al_ver.clone(), viva_al_ver.clone(), medidas_al_ver.clone());
        glib::spawn_future_local(async move {
            glib::timeout_future(Duration::from_millis(700)).await;
            while viva.get() {
                let nuevas = gtk::gio::spawn_blocking(medir).await.ok().flatten();
                if !viva.get() {
                    break;
                }
                medidas.replace(nuevas);
                pintar();
                glib::timeout_future(MEDIR_CADA).await;
            }
        });
    });
    pagina.connect_unmap(move |_| viva.set(false));

    let al_dia: crate::juegos::AlDia = Rc::new(move |info: &kaze_ipc::InfoPantalla| {
        visto.replace((info.grafica.clone(), info.efectos.clone()));
        pintar();
    });
    (pagina, al_dia)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_driver_puesto_y_el_que_viene() {
        let igual = leer_driver("puesto=595.58.03\npreparado=595.58.03\n");
        assert_eq!(igual.puesto, "595.58.03");
        assert_eq!(igual.nuevo(), None);
        assert_eq!(leer_driver("puesto=595.58.03\npreparado=595.71.05\n").nuevo(), Some("595.71.05"));
        // Nada descargado, o un equipo sin el driver de NVIDIA cargado
        assert_eq!(leer_driver("puesto=595.58.03\npreparado=\n").nuevo(), None);
        assert_eq!(leer_driver("puesto=\npreparado=595.71.05\n").nuevo(), None);
        assert_eq!(leer_driver(""), Driver::default());
    }

    #[test]
    fn lo_que_se_dice_sin_sus_drivers() {
        // La GT 1030 en la versión normal o en la del driver actual: se le busca el suyo
        for version in [None, Some(Familia::Moderna)] {
            let que = sin_sus_drivers(Familia::Lts, version);
            assert!(que.buscar && que.detalle.contains("580"));
        }
        // En la suya y sin cargar: reiniciar, no hay nada que buscar
        let que = sin_sus_drivers(Familia::Lts, Some(Familia::Lts));
        assert!(!que.buscar && que.titulo == "El driver no ha podido cargar");
        assert!(sin_sus_drivers(Familia::Moderna, None).buscar);
        assert!(!sin_sus_drivers(Familia::Moderna, Some(Familia::Moderna)).buscar);
        // Para las anteriores no hay driver, esté la versión que esté
        for version in [None, Some(Familia::Moderna), Some(Familia::Lts)] {
            let que = sin_sus_drivers(Familia::Antigua, version);
            assert!(!que.buscar && que.titulo.starts_with("No hay driver"));
        }
    }

    #[test]
    fn a_cada_tarjeta_su_driver() {
        // RTX 4060 de portátil, GTX 1650, RTX 2080
        for modelo in [0x28e0, 0x1f82, 0x1e87] {
            assert_eq!(familia_de(modelo), Familia::Moderna, "{modelo:04x}");
        }
        // GT 1030, GTX 1080 Ti, GTX 970, GTX 750 Ti, 840M, Titan V
        for modelo in [0x1d01, 0x1b06, 0x13c2, 0x1380, 0x1341, 0x1d81] {
            assert_eq!(familia_de(modelo), Familia::Lts, "{modelo:04x}");
        }
        // GT 710, GTX 680, GTX 780
        for modelo in [0x128b, 0x1180, 0x1004] {
            assert_eq!(familia_de(modelo), Familia::Antigua, "{modelo:04x}");
        }
        assert_eq!(de_esta_version(None), None);
        assert_eq!(de_esta_version(Some("")), Some(Familia::Moderna));
        assert_eq!(de_esta_version(Some("moderna\n")), Some(Familia::Moderna));
        assert_eq!(de_esta_version(Some("580\n")), Some(Familia::Lts));
    }

    #[test]
    fn con_que_se_pinta() {
        let mut grafica = InfoGrafica::default();
        assert_eq!(texto_pintado(&grafica), "Ahora: con la gráfica.");
        grafica.con_procesador = Some(MotivoProcesador::DriverFlojo);
        assert!(texto_pintado(&grafica).contains("no rinde con el driver libre"));
    }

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
        assert!(todas[0].nvidia && todas[0].familia == Some(Familia::Moderna));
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
