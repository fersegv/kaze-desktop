//! Configuración → Pantalla, con varias pantallas: el dibujo donde se colocan
//! (arrastrándolas, como en Windows), cuál es la principal y qué se hace con
//! ellas (ampliar, duplicar o usar solo una).
//!
//! Aquí solo se dibuja y se calcula dónde quedaría cada una; quien las mueve de
//! verdad es el compositor, al recibir la orden.

use std::{cell::RefCell, rc::Rc};

use gtk::prelude::*;
use kaze_ipc::{InfoMonitor, ModoPantallas};

/// Un rectángulo en el escritorio: x, y, ancho, alto.
pub type Zona = (i32, i32, i32, i32);

/// A menos de esto (en píxeles del escritorio), dos bordes se alinean solos.
const IMAN: i32 = 90;
/// Lo mínimo que dos pantallas tienen que compartir de lado para que el ratón pase.
const CONTACTO: i32 = 120;

fn se_pisan(a: Zona, b: Zona) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// Coloca `movida` pegada a un lado de `fija`, lo más cerca posible de donde se
/// ha soltado. Los bordes que quedan casi alineados se alinean del todo.
fn pegar(movida: Zona, fija: Zona) -> [Zona; 4] {
    let (x, y, ancho, alto) = movida;
    let alinear = |valor: i32, opciones: [i32; 2]| {
        opciones.into_iter().find(|opcion| (valor - opcion).abs() <= IMAN).unwrap_or(valor)
    };
    // Al lado: se puede subir y bajar mientras compartan un trozo de borde
    let y_lado = alinear(y, [fija.1, fija.1 + fija.3 - alto])
        .clamp(fija.1 - alto + CONTACTO.min(alto), fija.1 + fija.3 - CONTACTO.min(alto));
    // Encima o debajo: lo mismo, a izquierda y derecha
    let x_pila = alinear(x, [fija.0, fija.0 + fija.2 - ancho])
        .clamp(fija.0 - ancho + CONTACTO.min(ancho), fija.0 + fija.2 - CONTACTO.min(ancho));
    [
        (fija.0 - ancho, y_lado, ancho, alto),
        (fija.0 + fija.2, y_lado, ancho, alto),
        (x_pila, fija.1 - alto, ancho, alto),
        (x_pila, fija.1 + fija.3, ancho, alto),
    ]
}

/// Dónde queda la pantalla `cual` al soltarla en (`x`, `y`): pegada a la pantalla
/// más cercana, sin montarse en ninguna. Devuelve todas, con la de más arriba a
/// la izquierda en (0, 0).
pub fn soltar(zonas: &[Zona], cual: usize, x: i32, y: i32) -> Vec<Zona> {
    let Some(&(_, _, ancho, alto)) = zonas.get(cual) else { return zonas.to_vec() };
    let movida = (x, y, ancho, alto);
    let otras: Vec<Zona> = zonas.iter().enumerate().filter(|(i, _)| *i != cual).map(|(_, z)| *z).collect();
    let mejor = otras
        .iter()
        .flat_map(|fija| pegar(movida, *fija))
        .filter(|candidata| !otras.iter().any(|otra| se_pisan(*candidata, *otra)))
        .min_by_key(|candidata| {
            let (dx, dy) = ((candidata.0 - x) as i64, (candidata.1 - y) as i64);
            dx * dx + dy * dy
        });
    let mut resultado = zonas.to_vec();
    if let Some(mejor) = mejor {
        resultado[cual] = mejor;
    }
    let x0 = resultado.iter().map(|z| z.0).min().unwrap_or(0);
    let y0 = resultado.iter().map(|z| z.1).min().unwrap_or(0);
    resultado.into_iter().map(|(x, y, ancho, alto)| (x - x0, y - y0, ancho, alto)).collect()
}

/// Cómo llamar a una pantalla.
pub fn nombre(monitor: &InfoMonitor) -> String {
    if monitor.interna {
        "Pantalla del portátil".into()
    } else if monitor.nombre.starts_with("HDMI") {
        "Monitor (HDMI)".into()
    } else if monitor.nombre.starts_with("DP") {
        "Monitor (DisplayPort)".into()
    } else {
        format!("Monitor ({})", monitor.nombre)
    }
}

/// El número de cada pantalla: la del portátil es la 1.
pub fn numeros(monitores: &[InfoMonitor]) -> Vec<usize> {
    let mut orden: Vec<usize> = (0..monitores.len()).collect();
    orden.sort_by_key(|&i| (!monitores[i].interna, monitores[i].nombre.clone()));
    let mut numeros = vec![0; monitores.len()];
    for (numero, indice) in orden.into_iter().enumerate() {
        numeros[indice] = numero + 1;
    }
    numeros
}

/// Lo que el dibujo necesita saber para pintarse y para arrastrar.
#[derive(Default)]
struct Estado {
    monitores: Vec<InfoMonitor>,
    elegida: Option<String>,
    /// Todas enseñan lo mismo: se dibujan como una sola
    duplicar: bool,
    /// La pantalla que se arrastra y cuánto se ha movido (en píxeles del dibujo)
    arrastre: Option<(usize, f64, f64)>,
}

impl Estado {
    /// Las encendidas (las que se pueden colocar), con su índice en `monitores`.
    fn encendidas(&self) -> Vec<(usize, Zona)> {
        self.monitores
            .iter()
            .enumerate()
            .filter(|(_, m)| m.encendida && m.ancho > 0 && m.alto > 0)
            .map(|(i, m)| (i, (m.x, m.y, m.ancho, m.alto)))
            .collect()
    }

    /// Cómo se pasa del escritorio al dibujo: escala y desplazamiento.
    fn encaje(&self, ancho: f64, alto: f64) -> (f64, f64, f64) {
        let zonas = self.encendidas();
        let derecha = zonas.iter().map(|(_, z)| z.0 + z.2).max().unwrap_or(1) as f64;
        let abajo = zonas.iter().map(|(_, z)| z.1 + z.3).max().unwrap_or(1) as f64;
        // Con sitio alrededor, para poder arrastrar una pantalla al otro lado
        let escala = ((ancho * 0.62) / derecha.max(1.0)).min((alto * 0.62) / abajo.max(1.0));
        ((ancho - derecha * escala) / 2.0, (alto - abajo * escala) / 2.0, escala)
    }
}

/// El dibujo de las pantallas y sus botones.
#[derive(Clone)]
pub struct Monitores {
    pub caja: gtk::Box,
    dibujo: gtk::DrawingArea,
    modos: gtk::Box,
    principal: gtk::Button,
    cual: gtk::Label,
    estado: Rc<RefCell<Estado>>,
    al_cambiar_modo: Rc<dyn Fn(ModoPantallas)>,
}

impl Monitores {
    /// `al_elegir`: se ha pulsado una pantalla (su resolución y frecuencia pasan a
    /// ser las que se enseñan debajo). `al_colocar`: se ha soltado una pantalla en
    /// otro sitio, o se ha elegido otra principal. `al_cambiar_modo`: ampliar,
    /// duplicar o solo una.
    pub fn nuevos(
        al_elegir: impl Fn(String) + 'static,
        al_colocar: impl Fn(Vec<(String, i32, i32)>, Option<String>) + 'static,
        al_cambiar_modo: impl Fn(ModoPantallas) + 'static,
    ) -> Monitores {
        let caja = gtk::Box::new(gtk::Orientation::Vertical, 8);
        caja.set_visible(false);
        let dibujo = gtk::DrawingArea::builder().content_height(230).hexpand(true).build();
        dibujo.add_css_class("monitores-dibujo");
        let estado: Rc<RefCell<Estado>> = Default::default();

        let para_pintar = estado.clone();
        dibujo.set_draw_func(move |zona, cr, ancho, alto| {
            let estado = para_pintar.borrow();
            let (dx, dy, escala) = estado.encaje(ancho as f64, alto as f64);
            let color = zona.color();
            let apariencia = kaze_ui::tema::apariencia_actual();
            let (rojo, verde, azul) = apariencia.acento.rgb(apariencia.tema);
            let acento = gtk::gdk::RGBA::new(rojo as f32 / 255.0, verde as f32 / 255.0, azul as f32 / 255.0, 1.0);
            let numeros = numeros(&estado.monitores);
            let mut encendidas = estado.encendidas();
            // Duplicando son una sola pantalla con los números de todas
            let juntas = estado.duplicar.then(|| {
                let mut todos: Vec<usize> = encendidas.iter().map(|(i, _)| numeros[*i]).collect();
                todos.sort_unstable();
                todos.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" | ")
            });
            if juntas.is_some() {
                encendidas.truncate(1);
            }
            // La que se arrastra, la última: queda por encima
            let mut orden: Vec<&(usize, Zona)> = encendidas.iter().collect();
            orden.sort_by_key(|(i, _)| estado.arrastre.is_some_and(|(a, _, _)| a == *i));
            for (indice, (x, y, w, h)) in orden {
                let monitor = &estado.monitores[*indice];
                let (mut px, mut py) = (dx + *x as f64 * escala, dy + *y as f64 * escala);
                if let Some((arrastrada, mx, my)) = estado.arrastre
                    && arrastrada == *indice
                {
                    px += mx;
                    py += my;
                }
                let (pw, ph) = (*w as f64 * escala, *h as f64 * escala);
                let elegida = juntas.is_some() || estado.elegida.as_deref() == Some(monitor.nombre.as_str());
                let radio = 6.0;
                cr.new_sub_path();
                cr.arc(px + pw - radio - 1.5, py + radio + 1.5, radio, -std::f64::consts::FRAC_PI_2, 0.0);
                cr.arc(px + pw - radio - 1.5, py + ph - radio - 1.5, radio, 0.0, std::f64::consts::FRAC_PI_2);
                cr.arc(px + radio + 1.5, py + ph - radio - 1.5, radio, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
                cr.arc(px + radio + 1.5, py + radio + 1.5, radio, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
                cr.close_path();
                let fondo = if elegida { acento } else { color };
                cr.set_source_rgba(
                    fondo.red() as f64,
                    fondo.green() as f64,
                    fondo.blue() as f64,
                    if elegida { 0.30 } else { 0.10 },
                );
                let _ = cr.fill_preserve();
                cr.set_source_rgba(
                    fondo.red() as f64,
                    fondo.green() as f64,
                    fondo.blue() as f64,
                    if elegida { 0.95 } else { 0.35 },
                );
                cr.set_line_width(if elegida { 2.0 } else { 1.0 });
                let _ = cr.stroke();

                cr.set_source_rgba(color.red() as f64, color.green() as f64, color.blue() as f64, 0.95);
                let numero = juntas.clone().unwrap_or_else(|| numeros[*indice].to_string());
                cr.set_font_size((ph * 0.34).clamp(14.0, 34.0));
                if let Ok(medida) = cr.text_extents(&numero) {
                    cr.move_to(px + (pw - medida.width()) / 2.0 - medida.x_bearing(), py + ph / 2.0 + medida.height() / 2.0);
                    let _ = cr.show_text(&numero);
                }
                if monitor.principal && juntas.is_none() {
                    cr.set_font_size(10.5);
                    cr.set_source_rgba(color.red() as f64, color.green() as f64, color.blue() as f64, 0.7);
                    cr.move_to(px + 8.0, py + ph - 8.0);
                    let _ = cr.show_text("Principal");
                }
            }
        });

        // Pulsar elige; arrastrar coloca
        let arrastrar = gtk::GestureDrag::new();
        let (para_empezar, lienzo) = (estado.clone(), dibujo.downgrade());
        let al_elegir = Rc::new(al_elegir);
        let elegir = al_elegir.clone();
        arrastrar.connect_drag_begin(move |_, x, y| {
            let Some(lienzo) = lienzo.upgrade() else { return };
            if para_empezar.borrow().duplicar {
                return;
            }
            let pulsada = {
                let estado = para_empezar.borrow();
                let (dx, dy, escala) = estado.encaje(lienzo.width() as f64, lienzo.height() as f64);
                estado.encendidas().into_iter().find(|(_, z)| {
                    let (px, py) = (dx + z.0 as f64 * escala, dy + z.1 as f64 * escala);
                    x >= px && x < px + z.2 as f64 * escala && y >= py && y < py + z.3 as f64 * escala
                })
            };
            if let Some((indice, _)) = pulsada {
                let nombre = {
                    let mut estado = para_empezar.borrow_mut();
                    estado.arrastre = Some((indice, 0.0, 0.0));
                    estado.elegida = Some(estado.monitores[indice].nombre.clone());
                    estado.monitores[indice].nombre.clone()
                };
                elegir(nombre);
                lienzo.queue_draw();
            }
        });
        let (para_mover, lienzo) = (estado.clone(), dibujo.downgrade());
        arrastrar.connect_drag_update(move |_, mx, my| {
            if let Some((_, x, y)) = para_mover.borrow_mut().arrastre.as_mut() {
                (*x, *y) = (mx, my);
            }
            if let Some(lienzo) = lienzo.upgrade() {
                lienzo.queue_draw();
            }
        });
        let (para_soltar, lienzo) = (estado.clone(), dibujo.downgrade());
        let al_colocar = Rc::new(al_colocar);
        let colocar = al_colocar.clone();
        arrastrar.connect_drag_end(move |_, mx, my| {
            let Some(lienzo) = lienzo.upgrade() else { return };
            let posiciones = {
                let mut estado = para_soltar.borrow_mut();
                let Some((indice, _, _)) = estado.arrastre.take() else { return };
                let (_, _, escala) = estado.encaje(lienzo.width() as f64, lienzo.height() as f64);
                let encendidas = estado.encendidas();
                // Un clic (o un arrastre mínimo) no mueve nada
                if encendidas.len() < 2 || (mx.abs() < 4.0 && my.abs() < 4.0) || escala <= 0.0 {
                    None
                } else {
                    let zonas: Vec<Zona> = encendidas.iter().map(|(_, z)| *z).collect();
                    let cual = encendidas.iter().position(|(i, _)| *i == indice).unwrap_or(0);
                    let (x, y) = (zonas[cual].0 + (mx / escala) as i32, zonas[cual].1 + (my / escala) as i32);
                    let nuevas = soltar(&zonas, cual, x, y);
                    // Se ve ya en su sitio nuevo, sin esperar al compositor
                    for ((i, _), zona) in encendidas.iter().zip(&nuevas) {
                        (estado.monitores[*i].x, estado.monitores[*i].y) = (zona.0, zona.1);
                    }
                    Some(
                        encendidas
                            .iter()
                            .zip(&nuevas)
                            .map(|((i, _), zona)| (estado.monitores[*i].nombre.clone(), zona.0, zona.1))
                            .collect::<Vec<_>>(),
                    )
                }
            };
            lienzo.queue_draw();
            if let Some(posiciones) = posiciones {
                colocar(posiciones, None);
            }
        });
        dibujo.add_controller(arrastrar);

        let pie = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let cual = gtk::Label::new(None);
        cual.add_css_class("ajustes-nota");
        cual.set_hexpand(true);
        cual.set_xalign(0.0);
        let principal = gtk::Button::with_label("Usar como pantalla principal");
        principal.add_css_class("ajustes-opcion");
        let (para_principal, colocar) = (estado.clone(), al_colocar.clone());
        principal.connect_clicked(move |_| {
            let elegida = para_principal.borrow().elegida.clone();
            if elegida.is_some() {
                colocar(Vec::new(), elegida);
            }
        });
        pie.append(&cual);
        pie.append(&principal);

        let modos = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        modos.add_css_class("ajustes-opciones");

        let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 10);
        tarjeta.add_css_class("ajustes-tarjeta");
        tarjeta.append(&dibujo);
        tarjeta.append(&pie);
        caja.append(&tarjeta);
        caja.append(&modos);

        Monitores { caja, dibujo, modos, principal, cual, estado, al_cambiar_modo: Rc::new(al_cambiar_modo) }
    }

    /// La pantalla elegida en el dibujo (si no se ha elegido, la principal).
    pub fn elegida(&self) -> Option<String> {
        let estado = self.estado.borrow();
        estado
            .elegida
            .clone()
            .filter(|nombre| estado.monitores.iter().any(|m| &m.nombre == nombre))
            .or_else(|| estado.monitores.iter().find(|m| m.principal).map(|m| m.nombre.clone()))
    }

    /// Lo que cuenta el compositor: qué pantallas hay y cómo están.
    pub fn pintar(&self, lista: &[InfoMonitor], modo: &ModoPantallas) {
        self.caja.set_visible(lista.len() > 1);
        {
            let mut estado = self.estado.borrow_mut();
            // Mientras se arrastra, el dibujo manda (si no, la pantalla saltaría)
            if estado.arrastre.is_none() {
                estado.monitores = lista.to_vec();
            }
            estado.duplicar = *modo == ModoPantallas::Duplicar;
        }
        let elegida = self.elegida();
        self.estado.borrow_mut().elegida = elegida.clone();
        let numeros = numeros(lista);
        let de_la_elegida = lista.iter().position(|m| Some(&m.nombre) == elegida.as_ref());
        match de_la_elegida {
            Some(i) => {
                let detalle = if lista[i].encendida { "" } else { " · apagada" };
                self.cual.set_text(&format!("Pantalla {}: {}{detalle}", numeros[i], nombre(&lista[i])));
                self.principal.set_visible(lista[i].encendida && !lista[i].principal && *modo == ModoPantallas::Ampliar);
            }
            None => {
                self.cual.set_text("");
                self.principal.set_visible(false);
            }
        }

        while let Some(boton) = self.modos.first_child() {
            self.modos.remove(&boton);
        }
        let mut opciones = vec![("Ampliar".to_string(), ModoPantallas::Ampliar), ("Duplicar".to_string(), ModoPantallas::Duplicar)];
        let mut por_numero: Vec<usize> = (0..lista.len()).collect();
        por_numero.sort_by_key(|&i| numeros[i]);
        for i in por_numero {
            opciones.push((format!("Solo la {}", numeros[i]), ModoPantallas::Solo { pantalla: lista[i].nombre.clone() }));
        }
        for (texto, opcion) in opciones {
            let boton = gtk::Button::with_label(&texto);
            boton.add_css_class("ajustes-opcion");
            if &opcion == modo {
                boton.add_css_class("elegida");
            }
            let (al_cambiar, actual) = (self.al_cambiar_modo.clone(), modo.clone());
            boton.connect_clicked(move |_| {
                if opcion != actual {
                    al_cambiar(opcion.clone());
                }
            });
            self.modos.append(&boton);
        }
        self.dibujo.queue_draw();
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const PORTATIL: Zona = (0, 0, 1536, 864);
    const MONITOR: Zona = (1536, 0, 1920, 1080);

    #[test]
    fn soltar_al_otro_lado() {
        // El portátil, arrastrado a la derecha del monitor
        let nuevas = soltar(&[PORTATIL, MONITOR], 0, 3600, 40);
        assert_eq!(nuevas[1], (0, 0, 1920, 1080));
        assert_eq!(nuevas[0], (1920, 0, 1536, 864));
    }

    #[test]
    fn soltar_debajo() {
        let nuevas = soltar(&[PORTATIL, MONITOR], 0, 1700, 1300);
        assert_eq!(nuevas[1].1, 0);
        assert_eq!(nuevas[0].1, 1080);
        // Queda debajo del monitor, compartiendo borde
        assert!(nuevas[0].0 < nuevas[1].0 + nuevas[1].2 && nuevas[1].0 < nuevas[0].0 + nuevas[0].2);
    }

    #[test]
    fn nunca_se_montan() {
        // Soltada justo encima de la otra: acaba pegada a un lado
        let nuevas = soltar(&[PORTATIL, MONITOR], 0, 1700, 100);
        assert!(!se_pisan(nuevas[0], nuevas[1]));
        // Y siguen tocándose
        let (a, b) = (nuevas[0], nuevas[1]);
        let pegadas = a.0 + a.2 == b.0 || b.0 + b.2 == a.0 || a.1 + a.3 == b.1 || b.1 + b.3 == a.1;
        assert!(pegadas);
    }

    #[test]
    fn se_puede_bajar_un_poco() {
        // El portátil a la izquierda, pero más abajo que el monitor
        let nuevas = soltar(&[PORTATIL, MONITOR], 0, -100, 400);
        assert_eq!(nuevas[0].0 + nuevas[0].2, nuevas[1].0);
        assert_eq!(nuevas[0].1 - nuevas[1].1, 400);
    }

    #[test]
    fn los_bordes_casi_alineados_se_alinean() {
        let nuevas = soltar(&[PORTATIL, MONITOR], 0, -50, 60);
        assert_eq!(nuevas[0].1, nuevas[1].1);
        // Por abajo también
        let nuevas = soltar(&[PORTATIL, MONITOR], 0, -50, 1080 - 864 - 40);
        assert_eq!(nuevas[0].1 + nuevas[0].3, nuevas[1].1 + nuevas[1].3);
    }

    #[test]
    fn el_portatil_es_la_uno() {
        let monitor = |nombre: &str, interna| InfoMonitor {
            nombre: nombre.into(),
            interna,
            encendida: true,
            principal: !interna,
            x: 0,
            y: 0,
            ancho: 1920,
            alto: 1080,
            actual: kaze_ipc::Modo { ancho: 1920, alto: 1080 },
            modos: Vec::new(),
            frecuencia: 60,
            frecuencias: Vec::new(),
            variable: kaze_ipc::Variable::No,
        };
        let lista = [monitor("HDMI-A-1", false), monitor("eDP-1", true)];
        assert_eq!(numeros(&lista), vec![2, 1]);
        assert_eq!(nombre(&lista[0]), "Monitor (HDMI)");
        assert_eq!(nombre(&lista[1]), "Pantalla del portátil");
    }
}
