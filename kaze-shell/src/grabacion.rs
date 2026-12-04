//! Grabar la pantalla en vídeo (Windows+Alt+R, o clic derecho en la barra de tareas).
//!
//! Se graba la pantalla donde está el ratón, con lo que suena en el equipo, y el
//! vídeo se guarda en Vídeos › Grabaciones. Mientras se graba hay un punto rojo
//! con el tiempo en la barra de tareas: al pulsarlo (o con el atajo otra vez),
//! se para y sale un aviso con el vídeo.
//!
//! El vídeo lo hace `wf-recorder`: le pide las imágenes a Kaze, las comprime y
//! las guarda. Para parar se le avisa y él cierra el archivo como toca.
//!
//! Comprimir vídeo cuesta: si lo hace el procesador, se nota en los juegos. Por
//! eso primero se intenta con la tarjeta gráfica, que tiene un chip para eso, y
//! solo si no arranca se hace como siempre. Lo mismo con el sonido: si con él
//! no arranca, se graba sin él.

use std::{
    cell::{Cell, RefCell},
    ffi::OsStr,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::{gio, glib, prelude::*};

/// Si el programa se cierra antes de esto, es que no ha llegado a grabar.
const ARRANQUE: Duration = Duration::from_secs(2);
/// La señal de "termina ya, por favor" (la misma que Ctrl+C).
const INTERRUMPIR: i32 = 2;

#[derive(Clone)]
pub struct Grabacion {
    i: Rc<Interior>,
}

struct Interior {
    boton: gtk::Button,
    tiempo: gtk::Label,
    en_marcha: RefCell<Option<EnMarcha>>,
    /// Se está preparando una grabación (si se vuelve a pedir, se cancela)
    preparando: Cell<bool>,
    /// El chip de vídeo de la gráfica no ha arrancado en este equipo: ya no se prueba
    sin_grafica: Cell<bool>,
}

struct EnMarcha {
    proceso: gio::Subprocess,
    ruta: PathBuf,
    inicio: Instant,
    /// Se ha pedido parar (si no, es que el programa se ha cerrado solo)
    parando: Cell<bool>,
}

/// Con qué se comprime el vídeo.
#[derive(Debug, Clone, PartialEq)]
pub enum Compresor {
    /// El chip de vídeo de las NVIDIA
    Nvidia,
    /// El de las AMD e Intel (se dice qué tarjeta)
    Vaapi(String),
    /// El procesador
    Procesador,
}

/// Una manera de grabar.
#[derive(Debug, Clone, PartialEq)]
pub struct Intento {
    pub compresor: Compresor,
    pub sonido: bool,
}

/// Las maneras de grabar, de la mejor a la que funciona siempre.
pub fn intentos(grafica: Option<Compresor>, con_sonido: bool) -> Vec<Intento> {
    let compresores: Vec<Compresor> = grafica.into_iter().chain([Compresor::Procesador]).collect();
    let sonidos: &[bool] = if con_sonido { &[true, false] } else { &[false] };
    sonidos
        .iter()
        .flat_map(|sonido| compresores.iter().map(|compresor| Intento { compresor: compresor.clone(), sonido: *sonido }))
        .collect()
}

/// El chip de vídeo de este equipo, si lo tiene.
fn grafica() -> Option<Compresor> {
    if Path::new("/proc/driver/nvidia/version").exists() {
        return Some(Compresor::Nvidia);
    }
    let tarjeta = "/dev/dri/renderD128";
    Path::new(tarjeta).exists().then(|| Compresor::Vaapi(tarjeta.to_string()))
}

/// La carpeta de las grabaciones: Vídeos › Grabaciones.
fn carpeta() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Videos)
        .unwrap_or_else(|| glib::home_dir().join("Vídeos"))
        .join("Grabaciones")
}

/// "0:07", "12:40", "1:02:03"
pub fn reloj(segundos: u64) -> String {
    let (horas, minutos, segundos) = (segundos / 3600, segundos % 3600 / 60, segundos % 60);
    if horas > 0 { format!("{horas}:{minutos:02}:{segundos:02}") } else { format!("{minutos}:{segundos:02}") }
}

/// Lo que se le dice al programa que graba.
pub fn orden(pantalla: &str, ruta: &Path, sonido: Option<&str>, compresor: &Compresor) -> Vec<String> {
    let mut orden = vec!["wf-recorder".to_string(), "-y".into()];
    if !pantalla.is_empty() {
        orden.extend(["-o".into(), pantalla.to_string()]);
    }
    orden.extend(["-f".into(), ruta.to_string_lossy().into_owned()]);
    let de_grafica: &[&str] = match compresor {
        // Calidad fija (si no, la NVIDIA comprime demasiado y se ve borroso)
        Compresor::Nvidia => &["-c", "h264_nvenc", "-p", "rc=constqp", "-p", "qp=23"],
        // Las imágenes le llegan por la memoria y él las sube a la tarjeta
        Compresor::Vaapi(tarjeta) => &["-c", "h264_vaapi", "-d", tarjeta, "--no-dmabuf"],
        Compresor::Procesador => &[],
    };
    orden.extend(de_grafica.iter().map(|parte| parte.to_string()));
    if let Some(sonido) = sonido {
        // Lo que suena por los altavoces (no el micrófono)
        orden.push(format!("--audio={sonido}.monitor"));
    }
    orden
}

fn avisar(titulo: &str, cuerpo: &str, ruta: Option<&Path>) {
    let Some(avisos) = crate::avisos::principales() else { return };
    match ruta.map(Path::to_path_buf) {
        Some(ruta) => {
            avisos.publicar_kaze(titulo, cuerpo, None, &[("abrir", "Abrir"), ("carpeta", "Abrir carpeta")], move |clave| {
                let abrir = if clave == "carpeta" { ruta.parent().map(Path::to_path_buf) } else { Some(ruta.clone()) };
                if let Some(abrir) = abrir {
                    let uri = gio::File::for_path(abrir).uri();
                    let _ = gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>);
                }
            });
        }
        None => {
            avisos.publicar_kaze(titulo, cuerpo, None, &[], |_| {});
        }
    }
}

impl Grabacion {
    pub fn nueva() -> Self {
        let punto = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        punto.add_css_class("grabando-punto");
        punto.set_valign(gtk::Align::Center);
        let tiempo = gtk::Label::new(Some("0:00"));
        tiempo.add_css_class("grabando-tiempo");
        let contenido = gtk::Box::new(gtk::Orientation::Horizontal, 7);
        contenido.append(&punto);
        contenido.append(&tiempo);
        let boton = gtk::Button::builder().child(&contenido).tooltip_text("Grabando la pantalla: pulsa para parar").build();
        boton.add_css_class("boton-barra");
        boton.add_css_class("grabando");
        boton.set_visible(false);
        let grabacion = Grabacion {
            i: Rc::new(Interior { boton, tiempo, en_marcha: RefCell::default(), preparando: Cell::new(false), sin_grafica: Cell::new(false) }),
        };
        grabacion.i.boton.connect_clicked({
            let yo = grabacion.clone();
            move |_| yo.parar()
        });
        // El tiempo que lleva, una vez por segundo
        let debil = Rc::downgrade(&grabacion.i);
        glib::timeout_add_seconds_local(1, move || {
            let Some(i) = debil.upgrade() else { return glib::ControlFlow::Break };
            if let Some(en_marcha) = i.en_marcha.borrow().as_ref() {
                i.tiempo.set_text(&reloj(en_marcha.inicio.elapsed().as_secs()));
            }
            glib::ControlFlow::Continue
        });
        grabacion
    }

    /// El punto rojo para la barra de tareas (solo se ve mientras se graba).
    pub fn boton(&self) -> gtk::Button {
        self.i.boton.clone()
    }

    pub fn grabando(&self) -> bool {
        self.i.en_marcha.borrow().is_some()
    }

    /// Empieza a grabar esa pantalla o, si ya se está grabando, para.
    pub fn alternar(&self, pantalla: &str) {
        if self.grabando() {
            self.parar();
            return;
        }
        // Otra pulsación antes de que haya empezado: se deja estar
        if self.i.preparando.replace(false) {
            return;
        }
        self.i.preparando.set(true);
        let (yo, pantalla) = (self.clone(), pantalla.to_string());
        glib::spawn_future_local(async move {
            let sonido = crate::sonido::nombre_salida().await;
            if !yo.i.preparando.replace(false) {
                return;
            }
            let grafica = grafica().filter(|_| !yo.i.sin_grafica.get());
            yo.empezar(pantalla, sonido.clone(), intentos(grafica, sonido.is_some()), 0);
        });
    }

    fn empezar(&self, pantalla: String, sonido: Option<String>, intentos: Vec<Intento>, cual: usize) {
        if self.grabando() {
            return;
        }
        let Some(intento) = intentos.get(cual).cloned() else { return };
        let carpeta = carpeta();
        if let Err(error) = std::fs::create_dir_all(&carpeta) {
            avisar("No se ha podido grabar la pantalla", &format!("No se puede usar la carpeta de grabaciones: {error}"), None);
            return;
        }
        let fecha = glib::DateTime::now_local()
            .and_then(|ahora| ahora.format("%Y-%m-%d %H-%M-%S"))
            .map(|texto| texto.to_string())
            .unwrap_or_else(|_| "nueva".into());
        let ruta = carpeta.join(format!("Grabación {fecha}.mp4"));
        let orden = orden(&pantalla, &ruta, sonido.as_deref().filter(|_| intento.sonido), &intento.compresor);
        println!("Kaze: grabando la pantalla ({})", orden[1..].join(" "));
        let partes: Vec<&OsStr> = orden.iter().map(OsStr::new).collect();
        // Lo que diga el programa se queda en el registro, por si algo falla
        let proceso = match gio::Subprocess::newv(&partes, gio::SubprocessFlags::STDOUT_SILENCE) {
            Ok(proceso) => proceso,
            Err(error) => {
                eprintln!("Kaze: no se pudo abrir wf-recorder: {error}");
                avisar("No se ha podido grabar la pantalla", "Falta el programa de grabación (wf-recorder).", None);
                return;
            }
        };
        // Si es otro intento de la misma grabación, el punto rojo ya está puesto
        let primero = !self.i.boton.is_visible();
        self.i.en_marcha.replace(Some(EnMarcha {
            proceso: proceso.clone(),
            ruta: ruta.clone(),
            inicio: Instant::now(),
            parando: Cell::new(false),
        }));
        if primero {
            self.i.tiempo.set_text("0:00");
            self.i.boton.set_visible(true);
            avisar("Grabando la pantalla", "Para parar: Windows + Alt + R, o el punto rojo de la barra de tareas.", None);
        }

        let yo = self.clone();
        glib::spawn_future_local(async move {
            let _ = proceso.wait_future().await;
            let Some(en_marcha) = yo.i.en_marcha.take() else { return };
            let pedido = en_marcha.parando.get();
            let hay_video = std::fs::metadata(&en_marcha.ruta).is_ok_and(|datos| datos.len() > 0);
            let arranco = en_marcha.inicio.elapsed() >= ARRANQUE;
            // Si la gráfica no ha arrancado y el procesador sí, la próxima vez directo
            if arranco && intento.compresor == Compresor::Procesador && intentos[0].compresor != Compresor::Procesador {
                yo.i.sin_grafica.set(true);
            }
            // No ha llegado a grabar: se prueba de la siguiente manera
            if !pedido && !arranco && cual + 1 < intentos.len() {
                eprintln!("Kaze: así no se ha podido grabar; se prueba de otra manera");
                let _ = std::fs::remove_file(&en_marcha.ruta);
                yo.empezar(pantalla, sonido, intentos, cual + 1);
                return;
            }
            yo.i.boton.set_visible(false);
            if pedido && hay_video {
                avisar("Grabación guardada", "Está en Vídeos › Grabaciones.", Some(&en_marcha.ruta));
            } else if pedido {
                // Se ha parado antes de que hubiera nada grabado
                let _ = std::fs::remove_file(&en_marcha.ruta);
            } else {
                if !hay_video {
                    let _ = std::fs::remove_file(&en_marcha.ruta);
                }
                let guardado = hay_video.then_some(en_marcha.ruta.as_path());
                avisar(
                    if hay_video { "La grabación se ha parado" } else { "No se ha podido grabar la pantalla" },
                    if hay_video { "Lo grabado hasta ahora está en Vídeos › Grabaciones." } else { "El programa de grabación se ha cerrado." },
                    guardado,
                );
            }
        });
    }

    /// Para de grabar: el vídeo se termina de guardar y sale el aviso.
    pub fn parar(&self) {
        let proceso = {
            let en_marcha = self.i.en_marcha.borrow();
            let Some(en_marcha) = en_marcha.as_ref() else { return };
            if en_marcha.parando.replace(true) {
                return;
            }
            en_marcha.proceso.clone()
        };
        proceso.send_signal(INTERRUMPIR);
        // Si en un rato no ha terminado, se cierra a la fuerza (lo grabado se conserva)
        glib::timeout_add_seconds_local_once(8, move || {
            if proceso.identifier().is_some() {
                proceso.force_exit();
            }
        });
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_tiempo_que_lleva() {
        assert_eq!(reloj(7), "0:07");
        assert_eq!(reloj(760), "12:40");
        assert_eq!(reloj(3723), "1:02:03");
    }

    #[test]
    fn lo_que_se_pide_al_grabar() {
        let ruta = Path::new("/home/fer/Vídeos/Grabaciones/a.mp4");
        assert_eq!(
            orden("HDMI-A-1", ruta, Some("alsa_output.analog-stereo"), &Compresor::Procesador),
            ["wf-recorder", "-y", "-o", "HDMI-A-1", "-f", "/home/fer/Vídeos/Grabaciones/a.mp4", "--audio=alsa_output.analog-stereo.monitor"]
        );
        assert_eq!(orden("", ruta, None, &Compresor::Procesador), ["wf-recorder", "-y", "-f", "/home/fer/Vídeos/Grabaciones/a.mp4"]);
        let nvidia = orden("", ruta, None, &Compresor::Nvidia);
        assert!(nvidia.windows(2).any(|par| par == ["-c", "h264_nvenc"]));
        let vaapi = orden("", ruta, None, &Compresor::Vaapi("/dev/dri/renderD128".into()));
        assert!(vaapi.windows(2).any(|par| par == ["-d", "/dev/dri/renderD128"]) && vaapi.contains(&"--no-dmabuf".to_string()));
    }

    #[test]
    fn de_la_mejor_manera_a_la_que_siempre_va() {
        let todos = intentos(Some(Compresor::Nvidia), true);
        assert_eq!(
            todos,
            [
                Intento { compresor: Compresor::Nvidia, sonido: true },
                Intento { compresor: Compresor::Procesador, sonido: true },
                Intento { compresor: Compresor::Nvidia, sonido: false },
                Intento { compresor: Compresor::Procesador, sonido: false },
            ]
        );
        assert_eq!(intentos(None, false), [Intento { compresor: Compresor::Procesador, sonido: false }]);
    }
}
