//! "¿Compartir la pantalla?": la pregunta que sale cuando una app quiere ver tu
//! pantalla (una llamada de Discord o Meet, un directo con OBS…).
//!
//! Ninguna app ve la pantalla sin que digas que sí aquí. Si hay varias pantallas,
//! se elige cuál (viene marcada la del ratón). Quien reparte las imágenes
//! arranca este programa con `--compartir-pantalla` y espera la respuesta: el
//! nombre de la pantalla elegida, o nada si se cancela.

use std::{cell::RefCell, rc::Rc};

use gtk::{gdk, glib, prelude::*};

/// Una pantalla conectada: su nombre para el sistema ("HDMI-A-1") y cómo se enseña.
#[derive(Debug, Clone, PartialEq)]
pub struct Pantalla {
    pub nombre: String,
    pub texto: String,
}

/// Cómo se enseña cada pantalla: "Pantalla 2 · AOC 27G2 (HDMI-A-1)". Van de
/// izquierda a derecha, como están en la mesa.
pub fn describir(mut pantallas: Vec<(String, String, i32)>) -> Vec<Pantalla> {
    pantallas.sort_by_key(|(_, _, x)| *x);
    pantallas
        .into_iter()
        .enumerate()
        .map(|(indice, (nombre, modelo, _))| {
            let modelo = modelo.trim();
            let texto = if modelo.is_empty() {
                format!("Pantalla {} ({nombre})", indice + 1)
            } else {
                format!("Pantalla {} · {modelo} ({nombre})", indice + 1)
            };
            Pantalla { nombre, texto }
        })
        .collect()
}

fn pantallas() -> Vec<Pantalla> {
    let Some(pantalla) = gdk::Display::default() else { return Vec::new() };
    let monitores = pantalla.monitors();
    let datos = (0..monitores.n_items())
        .filter_map(|indice| monitores.item(indice).and_downcast::<gdk::Monitor>())
        .filter_map(|monitor| {
            let nombre = monitor.connector()?.to_string();
            let modelo = [monitor.manufacturer(), monitor.model()]
                .into_iter()
                .flatten()
                .map(|texto| texto.to_string())
                .filter(|texto| !texto.is_empty() && texto != "Unknown")
                .collect::<Vec<_>>()
                .join(" ");
            Some((nombre, modelo, monitor.geometry().x()))
        })
        .collect();
    describir(datos)
}

/// La pantalla donde está el ratón (Kaze deja su nombre en un archivo).
fn la_del_raton() -> Option<String> {
    let carpeta = std::env::var_os("XDG_RUNTIME_DIR")?;
    let texto = std::fs::read_to_string(std::path::Path::new(&carpeta).join("kaze-pantalla")).ok()?;
    Some(texto.trim().to_string()).filter(|nombre| !nombre.is_empty())
}

/// Enseña la pregunta y escribe la respuesta. Se cierra al contestar.
pub fn preguntar() -> glib::ExitCode {
    let pantallas = pantallas();
    let del_raton = la_del_raton();
    // Sin lista (no debería pasar): la del ratón, que es lo que diría Kaze
    if pantallas.is_empty() {
        if let Some(nombre) = del_raton {
            println!("{nombre}");
        }
        return glib::ExitCode::SUCCESS;
    }
    let elegida = Rc::new(RefCell::new(
        pantallas
            .iter()
            .find(|pantalla| Some(&pantalla.nombre) == del_raton.as_ref())
            .unwrap_or(&pantallas[0])
            .nombre
            .clone(),
    ));
    let bucle = glib::MainLoop::new(None, false);

    let ventana = gtk::Window::builder().title("Compartir la pantalla").resizable(false).default_width(440).build();
    ventana.add_css_class("kaze-app");
    ventana.set_titlebar(Some(&kaze_ui::ventana::barra_titulo(
        &ventana,
        "Compartir la pantalla",
        Some(kaze_ui::iconos::imagen("pantalla", 16)),
    )));
    let caja = gtk::Box::new(gtk::Orientation::Vertical, 10);
    caja.add_css_class("compartir-caja");
    let titulo = gtk::Label::builder().label("Una app quiere ver tu pantalla").xalign(0.0).build();
    titulo.add_css_class("kaze-dialogo-titulo");
    caja.append(&titulo);
    let explicacion = gtk::Label::builder()
        .label(if pantallas.len() > 1 {
            "Verá todo lo que salga en la pantalla que elijas, hasta que dejes de compartir desde la propia app."
        } else {
            "Verá todo lo que salga en la pantalla, hasta que dejes de compartir desde la propia app."
        })
        .xalign(0.0)
        .wrap(true)
        .max_width_chars(48)
        .build();
    explicacion.add_css_class("kaze-dialogo-texto");
    caja.append(&explicacion);

    if pantallas.len() > 1 {
        let lista = gtk::Box::new(gtk::Orientation::Vertical, 6);
        lista.set_margin_top(4);
        let mut grupo: Option<gtk::CheckButton> = None;
        for pantalla in &pantallas {
            let opcion = gtk::CheckButton::with_label(&pantalla.texto);
            opcion.add_css_class("compartir-opcion");
            opcion.set_group(grupo.as_ref());
            opcion.set_active(pantalla.nombre == *elegida.borrow());
            let (elegida, nombre) = (elegida.clone(), pantalla.nombre.clone());
            opcion.connect_toggled(move |opcion| {
                if opcion.is_active() {
                    elegida.replace(nombre.clone());
                }
            });
            lista.append(&opcion);
            grupo.get_or_insert(opcion);
        }
        caja.append(&lista);
    }

    let botones = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    botones.set_halign(gtk::Align::End);
    botones.set_margin_top(8);
    let cancelar = gtk::Button::with_label("Cancelar");
    cancelar.add_css_class("boton-secundario");
    let compartir = gtk::Button::with_label("Compartir");
    compartir.add_css_class("boton-principal");
    botones.append(&cancelar);
    botones.append(&compartir);
    caja.append(&botones);
    ventana.set_child(Some(&caja));

    // Sin respuesta es "no": cerrar la ventana, Cancelar o Esc
    cancelar.connect_clicked({
        let bucle = bucle.clone();
        move |_| bucle.quit()
    });
    ventana.connect_close_request({
        let bucle = bucle.clone();
        move |_| {
            bucle.quit();
            glib::Propagation::Proceed
        }
    });
    let teclas = gtk::EventControllerKey::new();
    teclas.connect_key_pressed({
        let bucle = bucle.clone();
        move |_, tecla, _, _| {
            if tecla == gdk::Key::Escape {
                bucle.quit();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }
    });
    ventana.add_controller(teclas);
    compartir.connect_clicked({
        let (bucle, elegida) = (bucle.clone(), elegida.clone());
        move |_| {
            println!("{}", elegida.borrow());
            bucle.quit();
        }
    });
    ventana.set_default_widget(Some(&compartir));
    ventana.present();
    bucle.run();
    glib::ExitCode::SUCCESS
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_pantallas_de_izquierda_a_derecha() {
        let pantallas = describir(vec![
            ("HDMI-A-1".into(), "AOC 27G2".into(), 1920),
            ("eDP-1".into(), "".into(), 0),
        ]);
        assert_eq!(pantallas[0], Pantalla { nombre: "eDP-1".into(), texto: "Pantalla 1 (eDP-1)".into() });
        assert_eq!(pantallas[1].texto, "Pantalla 2 · AOC 27G2 (HDMI-A-1)");
    }
}
