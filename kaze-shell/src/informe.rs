//! El informe del equipo (Configuración → Actualizaciones).
//!
//! Cuando Kaze no va bien en un equipo, lo primero es saber qué equipo es y qué
//! está pasando. Esto lo reúne en un archivo de texto, sin datos personales
//! (ni tu nombre, ni el del equipo, ni números de serie), listo para mandárselo
//! a quien pueda ayudar.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    process::Command,
};

use gtk::{glib, prelude::*};
use kaze_ipc::{InfoPantalla, MotivoProcesador, Pintado, Variable};

use crate::widgets::pagina::{izquierda, nota, subtitulo};

thread_local! {
    /// Lo último que ha contado Kaze de las pantallas y de cómo pinta.
    static PANTALLA: RefCell<Option<InfoPantalla>> = const { RefCell::new(None) };
}

/// Se apunta lo que cuenta Kaze, para ponerlo en el informe cuando se pida.
pub fn recordar(info: &InfoPantalla) {
    PANTALLA.with(|pantalla| pantalla.replace(Some(info.clone())));
}

/// Quita del texto el nombre de quien usa el equipo y el del equipo.
pub fn limpiar(texto: &str, usuario: &str, equipo: &str) -> String {
    let mut limpio = texto.to_string();
    for (nombre, sustituto) in [(equipo, "equipo"), (usuario, "usuario")] {
        if nombre.len() >= 3 && nombre != sustituto {
            limpio = limpio.replace(nombre, sustituto);
        }
    }
    limpio
}

/// Quita los códigos de color que algunos programas escriben en el registro.
pub fn sin_colores(texto: &str) -> String {
    let mut limpio = String::with_capacity(texto.len());
    let mut letras = texto.chars().peekable();
    while let Some(letra) = letras.next() {
        if letra == '\u{1b}' && letras.peek() == Some(&'[') {
            letras.next();
            // Hasta la letra que cierra el código ("m", casi siempre)
            for dentro in letras.by_ref() {
                if dentro.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            limpio.push(letra);
        }
    }
    limpio
}

/// Lo que cabe de una línea del registro.
const ANCHO: usize = 300;

/// Del registro de la sesión: el principio (cómo arrancó) y el final (lo último
/// que pasó), con las líneas kilométricas recortadas.
pub fn resumir_registro(texto: &str, principio: usize, fin: usize) -> String {
    let recortar = |linea: &str| match linea.char_indices().nth(ANCHO) {
        Some((corte, _)) => format!("{}…", &linea[..corte]),
        None => linea.to_string(),
    };
    let texto = sin_colores(texto);
    let lineas: Vec<&str> = texto.lines().collect();
    if lineas.len() <= principio + fin {
        return lineas.iter().map(|linea| recortar(linea)).collect::<Vec<_>>().join("\n");
    }
    let mut resumen: Vec<String> = lineas[..principio].iter().map(|linea| recortar(linea)).collect();
    resumen.push(format!("[… {} líneas …]", lineas.len() - principio - fin));
    resumen.extend(lineas[lineas.len() - fin..].iter().map(|linea| recortar(linea)));
    resumen.join("\n")
}

/// De lo que cuenta `lspci -nnk`, los aparatos de las clases pedidas (cada uno
/// con las líneas de su driver).
pub fn aparatos(lspci: &str, clases: &[&str]) -> String {
    let mut elegidos = Vec::new();
    let mut dentro = false;
    for linea in lspci.lines() {
        if !linea.starts_with(char::is_whitespace) {
            dentro = clases.iter().any(|clase| linea.contains(clase));
        }
        if dentro && !linea.trim().is_empty() {
            elegidos.push(linea);
        }
    }
    elegidos.join("\n")
}

/// Junta las partes del informe, saltándose las que no tienen nada.
pub fn componer(cuando: &str, partes: &[(&str, String)]) -> String {
    let mut informe = format!("Informe del equipo · Kaze OS\n{cuando}\n");
    for (nombre, contenido) in partes {
        let contenido = contenido.trim_end();
        if contenido.trim().is_empty() {
            continue;
        }
        informe.push_str(&format!("\n== {nombre} ==\n{contenido}\n"));
    }
    informe
}

/// "Nombre: valor" por línea, sin las que no tienen valor.
pub fn datos(lista: &[(&str, String)]) -> String {
    lista
        .iter()
        .filter(|(_, valor)| !valor.trim().is_empty())
        .map(|(nombre, valor)| format!("{nombre}: {}", valor.trim()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn leer(ruta: impl AsRef<Path>) -> String {
    std::fs::read_to_string(ruta).map(|texto| texto.trim().to_string()).unwrap_or_default()
}

fn salida(programa: &str, argumentos: &[&str]) -> String {
    Command::new(programa)
        .args(argumentos)
        .output()
        .map(|salida| String::from_utf8_lossy(&salida.stdout).trim_end().to_string())
        .unwrap_or_default()
}

fn campo(texto: &str, clave: &str) -> String {
    texto
        .lines()
        .find_map(|linea| {
            let (nombre, valor) = linea.split_once(':')?;
            (nombre.trim() == clave).then(|| valor.trim().to_string())
        })
        .unwrap_or_default()
}

fn equipo() -> String {
    let placa = |archivo: &str| leer(Path::new("/sys/class/dmi/id").join(archivo));
    let procesador = leer("/proc/cpuinfo");
    let nucleos = procesador.lines().filter(|linea| linea.starts_with("processor")).count();
    let memoria = campo(&leer("/proc/meminfo"), "MemTotal")
        .split_whitespace()
        .next()
        .and_then(|kb| kb.parse::<f64>().ok())
        .map(|kb| format!("{:.1} GB", kb / 1024.0 / 1024.0))
        .unwrap_or_default();
    let arranque_seguro = salida("mokutil", &["--sb-state"]);
    let si_o_no = |si: bool| if si { "sí" } else { "no" }.to_string();
    datos(&[
        ("Equipo", format!("{} {}", placa("sys_vendor"), placa("product_name"))),
        ("Placa", format!("{} {}", placa("board_vendor"), placa("board_name"))),
        ("Procesador", format!("{} ({nucleos} hilos)", campo(&procesador, "model name"))),
        ("Memoria", memoria),
        ("Máquina virtual", si_o_no(crate::autoarranque::es_maquina_virtual(&procesador))),
        ("Arranque seguro", arranque_seguro.lines().next().unwrap_or_default().to_string()),
    ])
}

fn kaze() -> String {
    let sistema = leer("/etc/os-release");
    let nombre = sistema
        .lines()
        .find_map(|linea| linea.strip_prefix("PRETTY_NAME="))
        .map(|nombre| nombre.trim_matches('"').to_string())
        .unwrap_or_default();
    let con_drivers = match std::fs::read_to_string("/usr/share/kaze/nvidia") {
        Ok(cual) if cual.trim() == "580" => "sí, el 580",
        Ok(_) => "sí, el actual",
        Err(_) => "no",
    };
    let resumen = datos(&[
        ("Sistema", nombre),
        ("Kaze Desktop", leer("/usr/share/kaze/version")),
        ("Kernel", leer("/proc/sys/kernel/osrelease")),
        ("Con drivers de NVIDIA dentro", con_drivers.to_string()),
    ]);
    format!("{resumen}\n{}", salida("rpm-ostree", &["status", "--booted"]))
}

fn grafica(info: Option<&InfoPantalla>, lspci: &str) -> String {
    let mut lineas = vec![aparatos(lspci, &["VGA", "3D controller", "Display controller"])];
    let driver_nvidia = leer("/sys/module/nvidia/version");
    if !driver_nvidia.is_empty() {
        lineas.push(format!("Driver de NVIDIA: {driver_nvidia}"));
    }
    let estado = leer("/run/kaze-grafica/estado");
    if !estado.is_empty() {
        lineas.push(format!("kaze-grafica: {estado}"));
    }
    if let Some(info) = info {
        let elegido = match info.grafica.pintado {
            Pintado::Auto => "automático",
            Pintado::Grafica => "con la gráfica",
            Pintado::Procesador => "con el procesador",
        };
        let ahora = match info.grafica.con_procesador {
            None => "con la gráfica",
            Some(MotivoProcesador::Elegido) => "con el procesador (elegido)",
            Some(MotivoProcesador::DriverFlojo) => "con el procesador (la gráfica no rinde con su driver)",
            Some(MotivoProcesador::SinAceleracion) => "con el procesador (sin aceleración)",
        };
        let ligero = match info.efectos.ligero {
            kaze_ipc::Ligero::Auto => "automático",
            kaze_ipc::Ligero::Siempre => "siempre",
            kaze_ipc::Ligero::Nunca => "nunca",
        };
        lineas.push(datos(&[
            ("Driver de la pantalla", info.grafica.driver.clone()),
            ("Pintado de las apps", format!("{elegido}; ahora, {ahora}")),
            (
                "Modo ligero",
                format!("{ligero}; ahora, {}", if info.efectos.ligero_ahora { "activado" } else { "apagado" }),
            ),
        ]));
    }
    lineas.retain(|linea| !linea.trim().is_empty());
    lineas.join("\n")
}

fn pantallas(info: Option<&InfoPantalla>) -> String {
    let Some(info) = info else { return String::new() };
    let mut lineas: Vec<String> = info
        .monitores
        .iter()
        .map(|monitor| {
            format!(
                "{}: {}×{} a {} Hz{}{}{} · frecuencia variable: {}",
                monitor.nombre,
                monitor.actual.ancho,
                monitor.actual.alto,
                monitor.frecuencia,
                if monitor.interna { " · del portátil" } else { "" },
                if monitor.principal { " · principal" } else { "" },
                if monitor.encendida { "" } else { " · apagada" },
                match monitor.variable {
                    Variable::Si => "preparada",
                    Variable::No => "no la admite",
                    Variable::Rechazada => "la tarjeta no la deja",
                },
            )
        })
        .collect();
    lineas.push(format!("Escala: {} %", (info.escala * 100.0).round()));
    lineas.join("\n")
}

fn disco() -> String {
    let sistema = match crate::disco::del_equipo() {
        Some((nombre, Some(velocidad))) => format!(
            "Kaze está en {nombre}, por USB a {velocidad} Mb/s{}",
            if velocidad < 5000 { " (un puerto lento: USB 2.0)" } else { "" }
        ),
        Some((nombre, None)) => format!("Kaze está en {nombre} (no va por USB)"),
        None => String::new(),
    };
    [sistema, salida("lsblk", &["-o", "NAME,TRAN,SIZE,MODEL"]), salida("lsusb", &["-t"])].join("\n")
}

/// De una lista larga, las primeras líneas.
pub fn primeras(texto: &str, cuantas: usize) -> String {
    texto.lines().take(cuantas).collect::<Vec<_>>().join("\n")
}

/// Cómo ha ido el arranque: cuánto ha tardado cada tramo, qué lo ha frenado y
/// cómo está el disco. Es lo que hace falta para saber por qué un equipo
/// arranca despacio.
fn arranque() -> String {
    let planificadores: Vec<String> = std::fs::read_dir("/sys/block")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|disco| {
            let nombre = disco.file_name().to_string_lossy().into_owned();
            if nombre.starts_with("loop") || nombre.starts_with("zram") {
                return None;
            }
            Some(format!("{nombre}: {}", leer(disco.path().join("queue/scheduler"))))
        })
        .collect();
    let sesion = sin_colores(&leer(glib::home_dir().join(".local/state/kaze/sesion.log")));
    let tiempos: Vec<&str> =
        sesion.lines().filter(|linea| linea.contains("ha llevado") || linea.contains("parada")).take(30).collect();
    [
        salida("systemd-analyze", &[]),
        format!("-- Lo que más ha tardado --\n{}", primeras(&salida("systemd-analyze", &["blame", "--no-pager"]), 25)),
        format!(
            "-- Hasta la pantalla de inicio --\n{}",
            primeras(&salida("systemd-analyze", &["critical-chain", "--no-pager"]), 30)
        ),
        format!(
            "-- Hasta tener lo básico --\n{}",
            primeras(&salida("systemd-analyze", &["critical-chain", "--no-pager", "sysinit.target"]), 20)
        ),
        format!("-- Reparto del disco --\n{}", planificadores.join("\n")),
        format!("-- Esperas por el disco --\n{}", leer("/proc/pressure/io")),
        format!("-- Kaze, por dentro --\n{}", tiempos.join("\n")),
    ]
    .join("\n")
}

fn registro() -> String {
    let carpeta = glib::home_dir().join(".local/state/kaze");
    let mut texto = resumir_registro(&leer(carpeta.join("sesion.log")), 150, 100);
    let anterior = leer(carpeta.join("sesion.anterior.log"));
    if !anterior.is_empty() {
        texto.push_str("\n\n-- La sesión anterior (el final) --\n");
        texto.push_str(&resumir_registro(&anterior, 0, 40));
    }
    texto
}

/// Reúne el informe entero (tarda un momento: pregunta a varios programas).
fn reunir(info: Option<InfoPantalla>) -> String {
    let lspci = salida("lspci", &["-nnk"]);
    let cuando = glib::DateTime::now_local()
        .and_then(|ahora| ahora.format("%d/%m/%Y %H:%M"))
        .map(|texto| texto.to_string())
        .unwrap_or_default();
    let informe = componer(
        &cuando,
        &[
            ("Kaze", kaze()),
            ("Equipo", equipo()),
            ("Gráfica", grafica(info.as_ref(), &lspci)),
            ("Pantallas", pantallas(info.as_ref())),
            ("Disco y USB", disco()),
            ("Red y sonido", aparatos(&lspci, &["Network controller", "Ethernet controller", "Audio device"])),
            ("Opciones de arranque", leer("/proc/cmdline")),
            ("Arranque", arranque()),
            ("Registro de Kaze", registro()),
        ],
    );
    limpiar(&informe, glib::user_name().to_string_lossy().as_ref(), glib::host_name().as_str())
}

fn destino() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Documents)
        .filter(|carpeta| carpeta.is_dir())
        .unwrap_or_else(glib::home_dir)
        .join("Informe de Kaze.txt")
}

fn ensenar(archivo: &Path) {
    let Some(carpeta) = archivo.parent() else { return };
    let programa = kaze_ui::sistema::programa_kaze("kaze-archivos").unwrap_or_else(|| PathBuf::from("xdg-open"));
    let _ = Command::new(programa).arg(carpeta).spawn().map(|mut hijo| std::thread::spawn(move || hijo.wait()));
}

/// La parte de Configuración → Actualizaciones desde la que se crea el informe.
pub fn seccion() -> gtk::Box {
    let seccion = gtk::Box::new(gtk::Orientation::Vertical, 0);
    seccion.append(&subtitulo("Si algo no va bien"));
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    fila.add_css_class("ajustes-tarjeta");
    let textos = gtk::Box::new(gtk::Orientation::Vertical, 2);
    textos.set_hexpand(true);
    textos.set_valign(gtk::Align::Center);
    textos.append(&izquierda(gtk::Label::new(Some("Informe del equipo"))));
    let detalle = nota(
        "Reúne en un archivo de texto qué equipo es y cómo está funcionando Kaze en él, sin tu nombre \
         ni datos personales, para mandárselo a quien te pueda ayudar.",
    );
    textos.append(&detalle);
    let crear = gtk::Button::with_label("Crear informe");
    crear.add_css_class("ajustes-opcion");
    crear.set_valign(gtk::Align::Center);
    let ver = gtk::Button::with_label("Abrir la carpeta");
    ver.add_css_class("ajustes-opcion");
    ver.set_valign(gtk::Align::Center);
    ver.set_visible(false);
    ver.connect_clicked(|_| ensenar(&destino()));
    crear.connect_clicked({
        let (detalle, ver) = (detalle.clone(), ver.clone());
        move |crear| {
            crear.set_sensitive(false);
            detalle.set_label("Reuniendo los datos…");
            let info = PANTALLA.with(|pantalla| pantalla.borrow().clone());
            let (crear, detalle, ver) = (crear.clone(), detalle.clone(), ver.clone());
            glib::spawn_future_local(async move {
                let guardado = gtk::gio::spawn_blocking(move || {
                    let archivo = destino();
                    std::fs::write(&archivo, reunir(info)).map(|_| archivo)
                })
                .await;
                match guardado {
                    Ok(Ok(archivo)) => {
                        let carpeta = archivo
                            .parent()
                            .filter(|carpeta| *carpeta != glib::home_dir())
                            .and_then(|c| c.file_name())
                            .map(|n| n.to_string_lossy().to_string());
                        detalle.set_label(&format!(
                            "Guardado como «Informe de Kaze.txt» en {}. Puedes abrirlo para ver lo que lleva antes de enviarlo.",
                            carpeta.as_deref().unwrap_or("tu carpeta personal")
                        ));
                        ver.set_visible(true);
                    }
                    _ => detalle.set_label("No se ha podido guardar el informe."),
                }
                crear.set_sensitive(true);
            });
        }
    });
    fila.append(&textos);
    fila.append(&ver);
    fila.append(&crear);
    seccion.append(&fila);
    seccion
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sin_nombres_propios() {
        let texto = "fersegv@pc-de-fersegv: /var/home/fersegv/.config";
        assert_eq!(limpiar(texto, "fersegv", "pc-de-fersegv"), "usuario@equipo: /var/home/usuario/.config");
        // Un nombre de una o dos letras se queda: quitarlo destrozaría el texto
        assert_eq!(limpiar("la casa", "a", "pc"), "la casa");
    }

    #[test]
    fn del_registro_el_principio_y_el_final() {
        let largo: String = (1..=500).map(|n| format!("línea {n}\n")).collect();
        let resumen = resumir_registro(&largo, 3, 2);
        assert_eq!(resumen, "línea 1\nlínea 2\nlínea 3\n[… 495 líneas …]\nlínea 499\nlínea 500");
        assert_eq!(resumir_registro("una\ndos", 3, 2), "una\ndos");
        let kilometrica = "é".repeat(1000);
        assert_eq!(resumir_registro(&kilometrica, 3, 2).chars().count(), ANCHO + 1);
    }

    #[test]
    fn el_registro_sin_codigos_de_color() {
        let linea = "\u{1b}[2m2026-12-10T20:16:09Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m \u{1b}[1megl\u{1b}[0m listo";
        assert_eq!(sin_colores(linea), "2026-12-10T20:16:09Z  INFO egl listo");
        assert_eq!(sin_colores("sin nada [entre corchetes]"), "sin nada [entre corchetes]");
        assert_eq!(resumir_registro(linea, 3, 2), "2026-12-10T20:16:09Z  INFO egl listo");
    }

    #[test]
    fn solo_los_aparatos_pedidos() {
        let lspci = "\
00:1f.3 Audio device [0403]: Intel Corporation Device [8086:a348]
\tKernel driver in use: snd_hda_intel
23:00.0 VGA compatible controller [0300]: NVIDIA Corporation GP108 [GeForce GT 1030] [10de:1d01]
\tKernel driver in use: nouveau
\tKernel modules: nouveau, nvidia_drm, nvidia
24:00.0 Network controller [0280]: Intel Corporation Wi-Fi 6 AX200 [8086:2723]
\tKernel driver in use: iwlwifi
";
        let grafica = aparatos(lspci, &["VGA", "3D controller"]);
        assert!(grafica.starts_with("23:00.0 VGA"));
        assert!(grafica.ends_with("Kernel modules: nouveau, nvidia_drm, nvidia"));
        assert!(!grafica.contains("Audio"));
        let red = aparatos(lspci, &["Network controller", "Audio device"]);
        assert!(red.contains("iwlwifi") && red.contains("snd_hda_intel") && !red.contains("nouveau"));
    }

    #[test]
    fn los_datos_sin_valor_no_salen() {
        let texto = datos(&[("Equipo", " ".into()), ("Memoria", "15.5 GB".into()), ("Placa", "ASUS B450".into())]);
        assert_eq!(texto, "Memoria: 15.5 GB\nPlaca: ASUS B450");
    }

    #[test]
    fn de_lo_largo_solo_el_principio() {
        assert_eq!(primeras("uno\ndos\ntres\n", 2), "uno\ndos");
        assert_eq!(primeras("uno", 5), "uno");
    }

    #[test]
    fn las_partes_vacias_no_salen() {
        let informe = componer("hoy", &[("Kaze", "0.9.3\n".into()), ("Pantallas", "  \n".into())]);
        assert_eq!(informe, "Informe del equipo · Kaze OS\nhoy\n\n== Kaze ==\n0.9.3\n");
    }
}
