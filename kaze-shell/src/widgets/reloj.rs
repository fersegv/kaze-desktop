//! Widget del reloj: la hora en grande, la fecha y un saludo con tu nombre.

use std::time::Duration;

use gtk::{glib, prelude::*};

use super::{
    ajustes::{self, Id},
    comun::{self, Tarjeta},
};

pub fn crear() -> gtk::Widget {
    let tarjeta = Tarjeta::nueva("widget-reloj", Id::Reloj.tamano());
    let saludo = comun::etiqueta("", &["widget-dim", "reloj-saludo"]);
    let hora = comun::etiqueta("", &["reloj-hora"]);
    let fecha = comun::etiqueta("", &["reloj-fecha"]);
    tarjeta.caja.set_valign(gtk::Align::Center);
    tarjeta.caja.append(&saludo);
    tarjeta.caja.append(&hora);
    tarjeta.caja.append(&fecha);

    let nombre = nombre_de_pila();
    let pintar = move |_: &gtk::Overlay| {
        let ajustes = ajustes::actuales();
        let Ok(ahora) = glib::DateTime::now_local() else { return };
        let formato = if ajustes.segundos { "%H:%M:%S" } else { "%H:%M" };
        if let Ok(texto) = ahora.format(formato) {
            hora.set_label(&texto);
        }
        let (ano, mes, dia) = (ahora.year(), ahora.month() as u32, ahora.day_of_month() as u32);
        fecha.set_label(&mayuscula(&comun::fecha_larga(ano, mes, dia)));
        saludo.set_visible(ajustes.saludo);
        saludo.set_label(&texto_saludo(ahora.hour(), &nombre));
    };
    pintar(&tarjeta.raiz);
    comun::repetir(&tarjeta.raiz, Duration::from_secs(1), pintar);
    tarjeta.raiz.upcast()
}

/// "Buenos días", "Buenas tardes" o "Buenas noches", con tu nombre si lo sabemos.
fn texto_saludo(hora: i32, nombre: &str) -> String {
    let saludo = match hora {
        6..=13 => "Buenos días",
        14..=20 => "Buenas tardes",
        _ => "Buenas noches",
    };
    if nombre.is_empty() {
        saludo.to_string()
    } else {
        format!("{saludo}, {nombre}")
    }
}

/// Tu nombre (el que pusiste al crear el usuario), solo la primera palabra.
fn nombre_de_pila() -> String {
    let completo = glib::real_name().to_string_lossy().to_string();
    let completo = if completo.trim().is_empty() || completo == "Unknown" {
        glib::user_name().to_string_lossy().to_string()
    } else {
        completo
    };
    // Los usuarios de sistema (root…) no se saludan por su nombre
    if completo == "root" {
        return String::new();
    }
    mayuscula(completo.split_whitespace().next().unwrap_or(""))
}

fn mayuscula(texto: &str) -> String {
    let mut letras = texto.chars();
    match letras.next() {
        Some(primera) => primera.to_uppercase().chain(letras).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn saludos() {
        assert_eq!(texto_saludo(9, "Ferran"), "Buenos días, Ferran");
        assert_eq!(texto_saludo(16, ""), "Buenas tardes");
        assert_eq!(texto_saludo(2, "Ferran"), "Buenas noches, Ferran");
        assert_eq!(mayuscula("domingo, 29"), "Domingo, 29");
    }
}
