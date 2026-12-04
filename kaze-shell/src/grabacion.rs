//! Grabar la pantalla en vídeo (Windows+Alt+R, o clic derecho en la barra de tareas).
//!
//! Se graba la pantalla donde está el ratón, con lo que suena en el equipo, y el
//! vídeo se guarda en Vídeos › Grabaciones. Mientras se graba hay un punto rojo
//! con el tiempo en la barra de tareas: al pulsarlo (o con el atajo otra vez),
//! se para y sale un aviso con el vídeo.
//!
//! El vídeo lo hace `wf-recorder`: le pide las imágenes a Kaze, las comprime y
//! las guarda. Para parar se le avisa y él cierra el archivo como toca.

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
}

struct EnMarcha {
    proceso: gio::Subprocess,
    ruta: PathBuf,
    inicio: Instant,
    /// Se ha pedido parar (si no, es que el programa se ha cerrado solo)
    parando: Cell<bool>,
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
pub fn orden(pantalla: &str, ruta: &Path, sonido: Option<&str>) -> Vec<String> {
    let mut orden = vec!["wf-recorder".to_string(), "-y".into()];
    if !pantalla.is_empty() {
        orden.extend(["-o".into(), pantalla.to_string()]);
    }
    orden.extend(["-f".into(), ruta.to_string_lossy().into_owned()]);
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
        let grabacion = Grabacion { i: Rc::new(Interior { boton, tiempo, en_marcha: RefCell::default() }) };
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
        let (yo, pantalla) = (self.clone(), pantalla.to_string());
        glib::spawn_future_local(async move {
            let sonido = crate::sonido::nombre_salida().await;
            yo.empezar(&pantalla, sonido.as_deref(), true);
        });
    }

    fn empezar(&self, pantalla: &str, sonido: Option<&str>, avisa: bool) {
        if self.grabando() {
            return;
        }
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
        let orden = orden(pantalla, &ruta, sonido);
        let partes: Vec<&OsStr> = orden.iter().map(OsStr::new).collect();
        let silencio = gio::SubprocessFlags::STDOUT_SILENCE | gio::SubprocessFlags::STDERR_SILENCE;
        let proceso = match gio::Subprocess::newv(&partes, silencio) {
            Ok(proceso) => proceso,
            Err(error) => {
                eprintln!("Kaze: no se pudo abrir wf-recorder: {error}");
                avisar("No se ha podido grabar la pantalla", "Falta el programa de grabación (wf-recorder).", None);
                return;
            }
        };
        self.i.en_marcha.replace(Some(EnMarcha {
            proceso: proceso.clone(),
            ruta: ruta.clone(),
            inicio: Instant::now(),
            parando: Cell::new(false),
        }));
        self.i.tiempo.set_text("0:00");
        self.i.boton.set_visible(true);
        if avisa {
            avisar("Grabando la pantalla", "Para parar: Windows + Alt + R, o el punto rojo de la barra de tareas.", None);
        }

        let (yo, pantalla, con_sonido) = (self.clone(), pantalla.to_string(), sonido.is_some());
        glib::spawn_future_local(async move {
            let _ = proceso.wait_future().await;
            let Some(en_marcha) = yo.i.en_marcha.take() else { return };
            yo.i.boton.set_visible(false);
            let pedido = en_marcha.parando.get();
            let hay_video = std::fs::metadata(&en_marcha.ruta).is_ok_and(|datos| datos.len() > 0);
            if pedido && hay_video {
                avisar("Grabación guardada", "Está en Vídeos › Grabaciones.", Some(&en_marcha.ruta));
            } else if !pedido && con_sonido && en_marcha.inicio.elapsed() < ARRANQUE {
                // Puede que no le haya gustado la fuente de sonido: otra vez, sin sonido
                let _ = std::fs::remove_file(&en_marcha.ruta);
                yo.empezar(&pantalla, None, false);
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
            orden("HDMI-A-1", ruta, Some("alsa_output.analog-stereo")),
            ["wf-recorder", "-y", "-o", "HDMI-A-1", "-f", "/home/fer/Vídeos/Grabaciones/a.mp4", "--audio=alsa_output.analog-stereo.monitor"]
        );
        assert_eq!(orden("", ruta, None), ["wf-recorder", "-y", "-f", "/home/fer/Vídeos/Grabaciones/a.mp4"]);
    }
}
