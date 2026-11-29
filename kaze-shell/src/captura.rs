//! Capturas de pantalla (como la herramienta Recortes de Windows).
//!
//! El compositor hace la foto de la pantalla y nos la pasa. Aquí:
//! - **Impr Pant**: se guarda la pantalla entera.
//! - **Alt+Impr Pant**: solo la ventana activa.
//! - **Windows+Mayús+S**: la pantalla se congela y se oscurece; arriba se elige
//!   rectángulo (arrastrar), ventana (clic en una) o pantalla completa. Esc cancela.
//!
//! La captura se guarda en Imágenes › Capturas de pantalla, se copia al portapapeles
//! (para pegarla en Discord, WhatsApp, un documento…) y sale una notificación con la
//! imagen: clic para abrirla, o "Abrir carpeta".

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::{gdk, gdk_pixbuf, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kaze_ipc::{ModoCaptura, Orden, Zona};

use crate::{avisos::Avisos, ipc::Canal};

/// Qué se elige al recortar.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Forma {
    Rectangulo,
    Ventana,
    Pantalla,
}

#[derive(Clone)]
pub struct Capturas {
    i: Rc<Interior>,
}

struct Interior {
    canal: Canal,
    avisos: Avisos,
    ventana: gtk::ApplicationWindow,
    foto: gtk::Picture,
    dibujo: gtk::DrawingArea,
    botones: Vec<(Forma, gtk::Button)>,
    // El recorte en marcha
    ruta: RefCell<Option<String>>,
    escala: Cell<f64>,
    ventanas: RefCell<Vec<Zona>>,
    forma: Cell<Forma>,
    /// Rectángulo que se está arrastrando: esquina de inicio y punto actual (lógicos)
    seleccion: Cell<Option<(f64, f64, f64, f64)>>,
    /// La ventana bajo el ratón (modo ventana)
    encima: Cell<Option<Zona>>,
}

impl Capturas {
    pub fn nuevas(app: &gtk::Application, canal: Canal, avisos: Avisos) -> Self {
        let ventana = gtk::ApplicationWindow::new(app);
        ventana.add_css_class("recorte-ventana");
        ventana.init_layer_shell();
        ventana.set_layer(Layer::Overlay);
        ventana.set_namespace(Some("kaze-recorte"));
        for borde in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            ventana.set_anchor(borde, true);
        }
        ventana.set_exclusive_zone(-1);
        ventana.set_keyboard_mode(KeyboardMode::Exclusive);

        // La pantalla congelada, el oscurecido con la selección y, arriba, las formas
        let capas = gtk::Overlay::new();
        let foto = gtk::Picture::builder().content_fit(gtk::ContentFit::Fill).can_shrink(true).build();
        capas.set_child(Some(&foto));
        let dibujo = gtk::DrawingArea::new();
        dibujo.set_cursor_from_name(Some("crosshair"));
        capas.add_overlay(&dibujo);

        let barra = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        barra.add_css_class("recorte-barra");
        barra.set_halign(gtk::Align::Center);
        barra.set_valign(gtk::Align::Start);
        let mut botones = Vec::new();
        for (forma, icono, texto) in [
            (Forma::Rectangulo, "rectangulo", "Rectángulo"),
            (Forma::Ventana, "ventana", "Ventana"),
            (Forma::Pantalla, "pantalla", "Pantalla completa"),
        ] {
            let caja = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            caja.append(&kaze_ui::iconos::imagen(icono, 16));
            caja.append(&gtk::Label::new(Some(texto)));
            let boton = gtk::Button::builder().child(&caja).build();
            boton.add_css_class("recorte-forma");
            barra.append(&boton);
            botones.push((forma, boton));
        }
        let separador = gtk::Separator::new(gtk::Orientation::Vertical);
        separador.set_margin_start(4);
        separador.set_margin_end(4);
        barra.append(&separador);
        let cancelar = kaze_ui::iconos::boton("cerrar", "Cancelar (Esc)");
        cancelar.add_css_class("recorte-cancelar");
        barra.append(&cancelar);
        capas.add_overlay(&barra);
        ventana.set_child(Some(&capas));

        let capturas = Capturas {
            i: Rc::new(Interior {
                canal,
                avisos,
                ventana,
                foto,
                dibujo,
                botones,
                ruta: RefCell::new(None),
                escala: Cell::new(1.0),
                ventanas: RefCell::new(Vec::new()),
                forma: Cell::new(Forma::Rectangulo),
                seleccion: Cell::new(None),
                encima: Cell::new(None),
            }),
        };
        capturas.conectar(&cancelar);
        capturas
    }

    fn conectar(&self, cancelar: &gtk::Button) {
        for (forma, boton) in &self.i.botones {
            let (yo, forma) = (self.clone(), *forma);
            boton.connect_clicked(move |_| yo.elegir_forma(forma));
        }
        let yo = self.clone();
        cancelar.connect_clicked(move |_| yo.cerrar());

        let debil = Rc::downgrade(&self.i);
        self.i.dibujo.set_draw_func(move |_, cairo, ancho, alto| {
            if let Some(i) = debil.upgrade() {
                pintar(&i, cairo, ancho as f64, alto as f64);
            }
        });

        // Arrastrar: el rectángulo
        let arrastre = gtk::GestureDrag::builder().button(1).build();
        let yo = self.clone();
        arrastre.connect_drag_begin(move |_, x, y| {
            if yo.i.forma.get() == Forma::Rectangulo {
                yo.i.seleccion.set(Some((x, y, x, y)));
                yo.i.dibujo.queue_draw();
            }
        });
        let yo = self.clone();
        arrastre.connect_drag_update(move |gesto, dx, dy| {
            if let (Some((x0, y0, _, _)), Some((sx, sy))) = (yo.i.seleccion.get(), gesto.start_point()) {
                yo.i.seleccion.set(Some((x0, y0, sx + dx, sy + dy)));
                yo.i.dibujo.queue_draw();
            }
        });
        let yo = self.clone();
        arrastre.connect_drag_end(move |_, _, _| {
            if yo.i.forma.get() != Forma::Rectangulo {
                return;
            }
            match yo.i.seleccion.get().map(normalizar) {
                Some((x, y, w, h)) if w >= 4.0 && h >= 4.0 => {
                    let zona = Zona { x: x.round() as i32, y: y.round() as i32, ancho: w.round() as i32, alto: h.round() as i32 };
                    yo.terminar(Some(zona));
                }
                _ => {
                    yo.i.seleccion.set(None);
                    yo.i.dibujo.queue_draw();
                }
            }
        });
        self.i.dibujo.add_controller(arrastre);

        // Ventana y pantalla completa: un clic
        let clic = gtk::GestureClick::builder().button(1).build();
        let yo = self.clone();
        clic.connect_released(move |_, _, x, y| match yo.i.forma.get() {
            Forma::Ventana => {
                if let Some(zona) = yo.ventana_en(x, y) {
                    yo.terminar(Some(zona));
                }
            }
            Forma::Pantalla => yo.terminar(None),
            Forma::Rectangulo => {}
        });
        self.i.dibujo.add_controller(clic);

        let movimiento = gtk::EventControllerMotion::new();
        let yo = self.clone();
        movimiento.connect_motion(move |_, x, y| {
            if yo.i.forma.get() == Forma::Ventana {
                let zona = yo.ventana_en(x, y);
                if zona != yo.i.encima.get() {
                    yo.i.encima.set(zona);
                    yo.i.dibujo.queue_draw();
                }
            }
        });
        self.i.dibujo.add_controller(movimiento);

        let teclas = gtk::EventControllerKey::new();
        let yo = self.clone();
        teclas.connect_key_pressed(move |_, tecla, _, _| match tecla {
            gdk::Key::Escape => {
                yo.cerrar();
                glib::Propagation::Stop
            }
            gdk::Key::Return | gdk::Key::KP_Enter if yo.i.forma.get() == Forma::Pantalla => {
                yo.terminar(None);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        self.i.ventana.add_controller(teclas);
    }

    /// El compositor ha hecho la foto.
    pub fn recibir(&self, ruta: String, modo: ModoCaptura, escala: f64, ventanas: Vec<Zona>, activa: Option<Zona>) {
        match modo {
            ModoCaptura::Pantalla => self.guardar(ruta, escala, None),
            ModoCaptura::Ventana => self.guardar(ruta, escala, activa),
            ModoCaptura::Recorte => self.abrir(ruta, escala, ventanas),
        }
    }

    fn abrir(&self, ruta: String, escala: f64, ventanas: Vec<Zona>) {
        let Ok(textura) = gdk::Texture::from_filename(&ruta) else { return };
        self.i.foto.set_paintable(Some(&textura));
        self.i.ruta.replace(Some(ruta));
        self.i.escala.set(escala);
        self.i.ventanas.replace(ventanas);
        self.i.seleccion.set(None);
        self.i.encima.set(None);
        self.elegir_forma(self.i.forma.get());
        self.i.ventana.present();
        self.i.dibujo.grab_focus();
    }

    fn cerrar(&self) {
        self.i.ventana.set_visible(false);
        self.i.foto.set_paintable(None::<&gdk::Texture>);
        self.i.ruta.replace(None);
    }

    fn elegir_forma(&self, forma: Forma) {
        self.i.forma.set(forma);
        self.i.seleccion.set(None);
        self.i.encima.set(None);
        for (f, boton) in &self.i.botones {
            if *f == forma {
                boton.add_css_class("elegida");
            } else {
                boton.remove_css_class("elegida");
            }
        }
        self.i.dibujo.set_cursor_from_name(Some(if forma == Forma::Rectangulo { "crosshair" } else { "pointer" }));
        self.i.dibujo.queue_draw();
    }

    fn ventana_en(&self, x: f64, y: f64) -> Option<Zona> {
        self.i.ventanas.borrow().iter().copied().find(|z| {
            x >= z.x as f64 && x < (z.x + z.ancho) as f64 && y >= z.y as f64 && y < (z.y + z.alto) as f64
        })
    }

    /// Recorte elegido (`None`: la pantalla entera).
    fn terminar(&self, zona: Option<Zona>) {
        let Some(ruta) = self.i.ruta.borrow().clone() else { return };
        let escala = self.i.escala.get();
        self.i.ventana.set_visible(false);
        self.guardar(ruta, escala, zona);
        self.i.foto.set_paintable(None::<&gdk::Texture>);
    }

    /// Recorta (si hace falta), guarda, copia al portapapeles y avisa.
    fn guardar(&self, ruta: String, escala: f64, zona: Option<Zona>) {
        let destino = archivo_nuevo();
        let yo = self.clone();
        glib::spawn_future_local(async move {
            let destino_hilo = destino.clone();
            let hecho = gio::spawn_blocking(move || recortar_y_guardar(Path::new(&ruta), &destino_hilo, escala, zona))
                .await
                .unwrap_or_else(|_| Err("se ha cerrado al guardar".into()));
            match hecho {
                Ok(()) => {
                    yo.i.canal.enviar(&Orden::CopiarImagen { ruta: destino.to_string_lossy().into_owned() });
                    yo.avisar(&destino);
                }
                Err(error) => {
                    yo.i.avisos.publicar_kaze("No se ha podido guardar la captura", &error, None, &[], |_| {});
                }
            }
        });
    }

    fn avisar(&self, ruta: &Path) {
        let imagen = gdk::Texture::from_filename(ruta).ok();
        let ruta = ruta.to_path_buf();
        self.i.avisos.publicar_kaze(
            "Captura copiada al portapapeles",
            "También se ha guardado en Imágenes › Capturas de pantalla.",
            imagen,
            &[("abrir", "Abrir"), ("carpeta", "Abrir carpeta")],
            move |clave| {
                let abrir = if clave == "carpeta" { ruta.parent().map(Path::to_path_buf) } else { Some(ruta.clone()) };
                if let Some(abrir) = abrir {
                    let uri = gio::File::for_path(abrir).uri();
                    let _ = gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>);
                }
            },
        );
    }
}

/// La carpeta de las capturas: Imágenes › Capturas de pantalla.
fn carpeta_capturas() -> PathBuf {
    let imagenes = glib::user_special_dir(glib::UserDirectory::Pictures)
        .filter(|ruta| ruta != &kaze_ui::sistema::casa())
        .unwrap_or_else(|| {
            let casa = kaze_ui::sistema::casa();
            ["Imágenes", "Pictures"].iter().map(|n| casa.join(n)).find(|r| r.is_dir()).unwrap_or_else(|| casa.join("Imágenes"))
        });
    imagenes.join("Capturas de pantalla")
}

/// "Captura de pantalla 2026-11-29 14-30-12.png" (sin pisar ninguna anterior).
fn archivo_nuevo() -> PathBuf {
    let carpeta = carpeta_capturas();
    let hora = glib::DateTime::now_local()
        .ok()
        .and_then(|h| h.format("%Y-%m-%d %H-%M-%S").ok())
        .map(|t| t.to_string())
        .unwrap_or_else(|| "captura".into());
    let mut ruta = carpeta.join(format!("Captura de pantalla {hora}.png"));
    let mut n = 2;
    while ruta.exists() {
        ruta = carpeta.join(format!("Captura de pantalla {hora} ({n}).png"));
        n += 1;
    }
    ruta
}

/// Recorta la foto de la pantalla (si hay zona) y la guarda como PNG.
fn recortar_y_guardar(origen: &Path, destino: &Path, escala: f64, zona: Option<Zona>) -> Result<(), String> {
    if let Some(carpeta) = destino.parent() {
        std::fs::create_dir_all(carpeta).map_err(|e| format!("no se puede crear {}: {e}", carpeta.display()))?;
    }
    let Some(zona) = zona else {
        return std::fs::copy(origen, destino).map(|_| ()).map_err(|e| e.to_string());
    };
    let imagen = gdk_pixbuf::Pixbuf::from_file(origen).map_err(|e| e.to_string())?;
    let (x, y, ancho, alto) = zona_en_pixeles(zona, escala, imagen.width(), imagen.height()).ok_or("la zona está fuera de la pantalla")?;
    let recorte = imagen.new_subpixbuf(x, y, ancho, alto);
    recorte.savev(destino, "png", &[]).map_err(|e| e.to_string())
}

/// Pasa una zona (en píxeles lógicos) a píxeles de la imagen, sin salirse.
fn zona_en_pixeles(zona: Zona, escala: f64, ancho: i32, alto: i32) -> Option<(i32, i32, i32, i32)> {
    let x0 = ((zona.x as f64 * escala).round() as i32).clamp(0, ancho);
    let y0 = ((zona.y as f64 * escala).round() as i32).clamp(0, alto);
    let x1 = (((zona.x + zona.ancho) as f64 * escala).round() as i32).clamp(0, ancho);
    let y1 = (((zona.y + zona.alto) as f64 * escala).round() as i32).clamp(0, alto);
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
}

/// (x0, y0, x1, y1) → (x, y, ancho, alto), con el ancho y el alto positivos.
fn normalizar((x0, y0, x1, y1): (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
    (x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs())
}

/// Oscurece todo menos lo elegido, con su borde y su tamaño.
fn pintar(i: &Interior, cairo: &gtk::cairo::Context, ancho: f64, alto: f64) {
    let elegido: Option<(f64, f64, f64, f64)> = match i.forma.get() {
        Forma::Rectangulo => i.seleccion.get().map(normalizar),
        Forma::Ventana => i.encima.get().map(|z| (z.x as f64, z.y as f64, z.ancho as f64, z.alto as f64)),
        Forma::Pantalla => Some((0.0, 0.0, ancho, alto)),
    };
    // Lo de fuera, oscurecido
    cairo.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
    cairo.rectangle(0.0, 0.0, ancho, alto);
    if let Some((x, y, w, h)) = elegido {
        cairo.rectangle(x, y, w, h);
    }
    cairo.set_source_rgba(0.0, 0.0, 0.0, 0.45);
    let _ = cairo.fill();
    cairo.set_fill_rule(gtk::cairo::FillRule::Winding);

    let Some((x, y, w, h)) = elegido else { return };
    if i.forma.get() == Forma::Pantalla {
        return;
    }
    // El borde: blanco con una sombra fina, para que se vea sobre cualquier cosa
    cairo.set_line_width(3.0);
    cairo.set_source_rgba(0.0, 0.0, 0.0, 0.35);
    cairo.rectangle(x - 1.5, y - 1.5, w + 3.0, h + 3.0);
    let _ = cairo.stroke();
    cairo.set_line_width(1.5);
    cairo.set_source_rgb(1.0, 1.0, 1.0);
    cairo.rectangle(x + 0.25, y + 0.25, w - 0.5, h - 0.5);
    let _ = cairo.stroke();

    // El tamaño (en píxeles de verdad), en una pastilla debajo de la selección
    let escala = i.escala.get();
    let texto = format!("{} × {}", (w * escala).round() as i64, (h * escala).round() as i64);
    cairo.select_font_face("Inter", gtk::cairo::FontSlant::Normal, gtk::cairo::FontWeight::Bold);
    cairo.set_font_size(12.0);
    let Ok(medida) = cairo.text_extents(&texto) else { return };
    let (pw, ph) = (medida.width() + 16.0, 22.0);
    let mut px = x + w - pw;
    let mut py = y + h + 8.0;
    if py + ph > alto - 4.0 {
        py = (y + h - ph - 8.0).max(4.0);
    }
    px = px.clamp(4.0, (ancho - pw - 4.0).max(4.0));
    cairo.set_source_rgba(0.08, 0.08, 0.1, 0.85);
    redondeado(cairo, px, py, pw, ph, 11.0);
    let _ = cairo.fill();
    cairo.set_source_rgb(1.0, 1.0, 1.0);
    cairo.move_to(px + 8.0 - medida.x_bearing(), py + ph / 2.0 - medida.y_bearing() - medida.height() / 2.0);
    let _ = cairo.show_text(&texto);
}

fn redondeado(cairo: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    use std::f64::consts::PI;
    cairo.new_sub_path();
    cairo.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cairo.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cairo.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cairo.arc(x + r, y + r, r, PI, 1.5 * PI);
    cairo.close_path();
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn zonas() {
        let zona = Zona { x: 10, y: 20, ancho: 100, alto: 50 };
        assert_eq!(zona_en_pixeles(zona, 1.0, 1920, 1080), Some((10, 20, 100, 50)));
        assert_eq!(zona_en_pixeles(zona, 1.5, 1920, 1080), Some((15, 30, 150, 75)));
        // Se sale por la derecha: se corta
        let fuera = Zona { x: 1900, y: 0, ancho: 100, alto: 10 };
        assert_eq!(zona_en_pixeles(fuera, 1.0, 1920, 1080), Some((1900, 0, 20, 10)));
        assert_eq!(zona_en_pixeles(Zona { x: 3000, y: 0, ancho: 5, alto: 5 }, 1.0, 1920, 1080), None);
        assert_eq!(normalizar((50.0, 60.0, 10.0, 20.0)), (10.0, 20.0, 40.0, 40.0));
    }
}
