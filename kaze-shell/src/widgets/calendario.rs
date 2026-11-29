//! Widget del calendario: el mes entero (empezando en lunes) con hoy marcado.
//! Las flechas pasan de mes; clic en el nombre del mes vuelve a hoy.

use std::{cell::Cell, rc::Rc, time::Duration};

use gtk::prelude::*;

use super::{
    ajustes::Id,
    comun::{self, Tarjeta},
};

pub fn crear() -> gtk::Widget {
    let tarjeta = Tarjeta::nueva("widget-calendario", Id::Calendario.tamano());

    // Cabecera: "Noviembre de 2026"   ‹  ›
    let cabecera = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    cabecera.add_css_class("calendario-cabecera");
    let titulo = gtk::Button::new();
    titulo.add_css_class("calendario-titulo");
    titulo.set_hexpand(true);
    titulo.set_tooltip_text(Some("Volver a hoy"));
    let texto_titulo = comun::etiqueta("", &[]);
    titulo.set_child(Some(&texto_titulo));
    let anterior = kaze_ui::iconos::boton("atras", "Mes anterior");
    let siguiente = kaze_ui::iconos::boton("adelante", "Mes siguiente");
    for boton in [&anterior, &siguiente] {
        boton.add_css_class("widget-boton");
    }
    cabecera.append(&titulo);
    cabecera.append(&anterior);
    cabecera.append(&siguiente);
    tarjeta.caja.append(&cabecera);

    let rejilla = gtk::Grid::builder().column_homogeneous(true).row_homogeneous(true).build();
    rejilla.add_css_class("calendario-rejilla");
    rejilla.set_vexpand(true);
    for (columna, letra) in ["L", "M", "X", "J", "V", "S", "D"].iter().enumerate() {
        let etiqueta = gtk::Label::new(Some(letra));
        etiqueta.add_css_class("calendario-semana");
        rejilla.attach(&etiqueta, columna as i32, 0, 1, 1);
    }
    let mut dias = Vec::new();
    for fila in 0..6 {
        for columna in 0..7 {
            let etiqueta = gtk::Label::new(None);
            etiqueta.add_css_class("calendario-dia");
            etiqueta.set_halign(gtk::Align::Center);
            etiqueta.set_valign(gtk::Align::Center);
            rejilla.attach(&etiqueta, columna, fila + 1, 1, 1);
            dias.push(etiqueta);
        }
    }
    tarjeta.caja.append(&rejilla);

    let (ano, mes, _) = comun::hoy();
    let visto = Rc::new(Cell::new((ano, mes)));
    let pintado_hoy = Rc::new(Cell::new((0, 0, 0)));
    let pintar = {
        let visto = visto.clone();
        let pintado_hoy = pintado_hoy.clone();
        Rc::new(move || {
            let (ano, mes) = visto.get();
            let hoy = comun::hoy();
            pintado_hoy.set(hoy);
            let mes_texto = comun::MESES[(mes - 1) as usize];
            let mut letras = mes_texto.chars();
            let mes_texto: String = letras.next().map(|c| c.to_uppercase().chain(letras).collect()).unwrap_or_default();
            texto_titulo.set_label(&format!("{mes_texto} de {ano}"));

            let primero = comun::dia_de_la_semana(ano, mes, 1) as i32;
            let (ano_antes, mes_antes) = if mes == 1 { (ano - 1, 12) } else { (ano, mes - 1) };
            let dias_antes = comun::dias_del_mes(ano_antes, mes_antes) as i32;
            let dias_mes = comun::dias_del_mes(ano, mes) as i32;
            for (indice, etiqueta) in dias.iter().enumerate() {
                let n = indice as i32 - primero + 1;
                let (numero, fuera) = if n < 1 {
                    (dias_antes + n, true)
                } else if n > dias_mes {
                    (n - dias_mes, true)
                } else {
                    (n, false)
                };
                etiqueta.set_label(&numero.to_string());
                let es_hoy = !fuera && (ano, mes, numero as u32) == hoy;
                marcar(etiqueta, "fuera", fuera);
                marcar(etiqueta, "hoy", es_hoy);
                marcar(etiqueta, "finde", indice % 7 >= 5);
            }
        })
    };
    pintar();

    let mover = |pintar: Rc<dyn Fn()>, visto: Rc<Cell<(i32, u32)>>, paso: i32| {
        move |_: &gtk::Button| {
            let (ano, mes) = visto.get();
            let total = ano * 12 + mes as i32 - 1 + paso;
            visto.set((total.div_euclid(12), (total.rem_euclid(12) + 1) as u32));
            pintar();
        }
    };
    anterior.connect_clicked(mover(pintar.clone(), visto.clone(), -1));
    siguiente.connect_clicked(mover(pintar.clone(), visto.clone(), 1));
    {
        let (pintar, visto) = (pintar.clone(), visto.clone());
        titulo.connect_clicked(move |_| {
            let (ano, mes, _) = comun::hoy();
            visto.set((ano, mes));
            pintar();
        });
    }
    // A medianoche cambia el día marcado
    comun::repetir(&tarjeta.raiz, Duration::from_secs(30), move |_| {
        let hoy = comun::hoy();
        if hoy != pintado_hoy.get() {
            // Si estabas viendo el mes de ayer, pasa al de hoy
            let (ano, mes) = visto.get();
            let (ayer_ano, ayer_mes, _) = pintado_hoy.get();
            if (ano, mes) == (ayer_ano, ayer_mes) {
                visto.set((hoy.0, hoy.1));
            }
            pintar();
        }
    });
    tarjeta.raiz.upcast()
}

fn marcar(widget: &impl IsA<gtk::Widget>, clase: &str, si: bool) {
    if si {
        widget.add_css_class(clase);
    } else {
        widget.remove_css_class(clase);
    }
}
