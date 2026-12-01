//! El selector de ventanas (Alt+Tab).
//!
//! Un panel con todas las ventanas abiertas, también las minimizadas: cada una con
//! su icono, su título y una miniatura en vivo. La elegida lleva un marco del color
//! de énfasis (se distingue igual en claro que en oscuro).
//!
//! Se maneja como en Windows: Alt+Tab avanza, Alt+Mayús+Tab retrocede, las flechas
//! también; al soltar Alt se va a la elegida. Con el ratón: pasar por encima la
//! marca y un clic la elige. Esc (o un clic fuera) lo cierra sin cambiar nada.

use std::cell::RefCell;

use kaze_ipc::Tema;
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                AsRenderElements, Kind,
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                surface::WaylandSurfaceRenderElement,
                utils::RescaleRenderElement,
            },
            gles::GlesRenderer,
        },
    },
    desktop::Window,
    utils::{IsAlive, Logical, Point, Rectangle, Size, Transform},
};

use crate::{
    Kaze,
    atajos::rectangulo_redondeado,
    decoracion::Lienzo,
    render::KazeElemento,
    ventana::Ventana,
};

/// Miniatura de cada ventana, a tamaño normal.
const ANCHO: i32 = 240;
const ALTO: i32 = 150;
/// La franja del icono y el título, encima de la miniatura.
const ETIQUETA: i32 = 30;
/// Aire entre el marco de cada ventana y su contenido.
const RELLENO: i32 = 10;
const SEPARACION: i32 = 8;
const MARGEN: i32 = 18;
/// Grosor del marco de la elegida.
const MARCO: i32 = 2;

/// El icono de una ventana (lo manda la shell, que es quien sabe de iconos).
#[derive(Default)]
pub struct Icono(pub RefCell<Option<image::RgbaImage>>);

/// Lo que define cómo se ve una etiqueta: si no cambia, no se repinta.
#[derive(Clone, PartialEq)]
struct Clave {
    titulo: String,
    ancho: i32,
    escala: i32,
    tema: Tema,
    elegida: bool,
    con_icono: bool,
}

pub struct Selector {
    /// Ventanas en orden: la más reciente primero, las minimizadas al final
    pub ventanas: Vec<Window>,
    /// La que está elegida ahora mismo
    pub elegida: usize,
    etiquetas: Vec<Option<(Clave, MemoryRenderBuffer)>>,
    /// Dónde estaba el ratón al abrirse (hasta que no se mueva, no elige nada)
    raton: Option<Point<f64, Logical>>,
}

/// Dónde va cada cosa del selector.
#[derive(Debug, Clone, PartialEq)]
pub struct Rejilla {
    pub panel: Rectangle<i32, Logical>,
    /// El recuadro de cada ventana (el que se ilumina)
    pub celdas: Vec<Rectangle<i32, Logical>>,
    /// Tamaño de las miniaturas
    pub miniatura: Size<i32, Logical>,
}

/// Reparte `total` ventanas en filas centradas. Si no caben a tamaño normal, las
/// miniaturas encogen hasta que quepan.
pub fn rejilla(pantalla: Rectangle<i32, Logical>, total: usize) -> Rejilla {
    let total = total.max(1) as i32;
    let ancho_maximo = (pantalla.size.w as f64 * 0.94) as i32;
    let alto_maximo = (pantalla.size.h as f64 * 0.90) as i32;
    let mut elegido = None;
    for factor in [1.0, 0.86, 0.72, 0.6, 0.5, 0.42, 0.34, 0.26] {
        let miniatura = Size::from(((ANCHO as f64 * factor) as i32, (ALTO as f64 * factor) as i32));
        let celda = Size::from((miniatura.w + 2 * RELLENO, ETIQUETA + miniatura.h + 2 * RELLENO));
        let caben = ((ancho_maximo - 2 * MARGEN + SEPARACION) / (celda.w + SEPARACION)).max(1);
        let columnas = total.min(caben);
        let filas = (total + columnas - 1) / columnas;
        let alto = filas * celda.h + (filas - 1) * SEPARACION + 2 * MARGEN;
        elegido = Some((miniatura, celda, columnas, filas, alto));
        if alto <= alto_maximo {
            break;
        }
    }
    let (miniatura, celda, columnas, filas, alto) = elegido.unwrap();
    let ancho = columnas * celda.w + (columnas - 1) * SEPARACION + 2 * MARGEN;
    let panel = Rectangle::new(
        pantalla.loc + Point::from(((pantalla.size.w - ancho) / 2, (pantalla.size.h - alto) / 2)),
        Size::from((ancho, alto)),
    );
    let celdas = (0..total)
        .map(|i| {
            let (fila, columna) = (i / columnas, i % columnas);
            // La última fila, si no está llena, también va centrada
            let en_fila = if fila == filas - 1 { total - fila * columnas } else { columnas };
            let sangria = (columnas - en_fila) * (celda.w + SEPARACION) / 2;
            Rectangle::new(
                panel.loc
                    + Point::from((
                        MARGEN + sangria + columna * (celda.w + SEPARACION),
                        MARGEN + fila * (celda.h + SEPARACION),
                    )),
                celda,
            )
        })
        .collect();
    Rejilla { panel, celdas, miniatura }
}

impl Kaze {
    /// Las ventanas para Alt+Tab: las visibles de arriba abajo y luego las
    /// minimizadas, de la última que se minimizó a la primera.
    fn ventanas_para_selector(&self) -> Vec<Window> {
        self.space
            .elements()
            .rev()
            .chain(self.ipc.minimizadas.iter().rev().map(|(v, _)| v))
            .filter(|v| v.alive() && v.en_barra())
            .cloned()
            .collect()
    }

    /// Alt+Tab (o Alt+Mayús+Tab): abre el selector o pasa a la siguiente.
    pub fn mover_selector(&mut self, hacia_atras: bool) {
        if self.atajos.selector.is_none() {
            let ventanas = self.ventanas_para_selector();
            if ventanas.is_empty() {
                return;
            }
            // Empieza en la ventana activa, para que la primera pulsación lleve a la
            // anterior. Si no hay ninguna activa (estabas en el escritorio), la
            // primera pulsación lleva a la de arriba del todo
            let activa = self.ventana_activa();
            let total = ventanas.len();
            let inicio = match ventanas.iter().position(|v| Some(v) == activa.as_ref()) {
                Some(i) => i,
                None if hacia_atras => 0,
                None => total - 1,
            };
            self.atajos.selector = Some(Selector {
                etiquetas: ventanas.iter().map(|_| None).collect(),
                ventanas,
                elegida: inicio,
                raton: self.seat.get_pointer().map(|p| p.current_location()),
            });
        }
        self.paso_selector(if hacia_atras { -1 } else { 1 });
    }

    /// Avanza o retrocede en el selector (Tab, flechas).
    pub fn paso_selector(&mut self, pasos: i32) {
        let Some(selector) = self.atajos.selector.as_mut() else { return };
        let total = selector.ventanas.len() as i32;
        if total == 0 {
            self.atajos.selector = None;
            return;
        }
        selector.elegida = (selector.elegida as i32 + pasos).rem_euclid(total) as usize;
        self.pedir_fotograma();
    }

    /// Cierra el selector y va a la ventana elegida.
    pub fn confirmar_selector(&mut self) {
        let Some(selector) = self.atajos.selector.take() else { return };
        self.pedir_fotograma();
        if let Some(ventana) = selector.ventanas.get(selector.elegida).cloned()
            && ventana.alive()
        {
            self.activar(&ventana);
        }
    }

    pub fn cancelar_selector(&mut self) {
        if self.atajos.selector.take().is_some() {
            self.pedir_fotograma();
        }
    }

    fn rejilla_selector(&self) -> Option<Rejilla> {
        let selector = self.atajos.selector.as_ref()?;
        let pantalla = self.space.output_geometry(&self.principal()?)?;
        Some(rejilla(pantalla, selector.ventanas.len()))
    }

    /// El ratón se mueve con el selector abierto: marca la ventana de debajo.
    pub fn raton_en_selector(&mut self, punto: Point<f64, Logical>) {
        let Some(rejilla) = self.rejilla_selector() else { return };
        let Some(selector) = self.atajos.selector.as_mut() else { return };
        // Si el ratón ya estaba ahí al abrir, no cuenta hasta que se mueva de verdad
        if let Some(inicio) = selector.raton {
            if (inicio.x - punto.x).abs() < 4.0 && (inicio.y - punto.y).abs() < 4.0 {
                return;
            }
            selector.raton = None;
        }
        if let Some(i) = rejilla.celdas.iter().position(|c| c.to_f64().contains(punto))
            && i != selector.elegida
        {
            selector.elegida = i;
            self.pedir_fotograma();
        }
    }

    /// Clic con el selector abierto: en una ventana, va a ella; fuera, se cierra.
    pub fn clic_en_selector(&mut self, punto: Point<f64, Logical>) {
        let Some(rejilla) = self.rejilla_selector() else { return };
        match rejilla.celdas.iter().position(|c| c.to_f64().contains(punto)) {
            Some(i) => {
                if let Some(selector) = self.atajos.selector.as_mut() {
                    selector.elegida = i;
                }
                self.confirmar_selector();
            }
            None if rejilla.panel.to_f64().contains(punto) => {}
            None => self.cancelar_selector(),
        }
    }

    /// Guarda el icono que manda la shell para una ventana.
    pub fn poner_icono(&mut self, id: u64, ruta: &str) {
        let Some(ventana) = self.buscar_ventana(id) else { return };
        let Ok(imagen) = image::open(ruta) else { return };
        let icono = ventana.user_data().get_or_insert(Icono::default);
        icono.0.replace(Some(imagen.to_rgba8()));
        if self.atajos.selector.is_some() {
            self.pedir_fotograma();
        }
    }

    /// Dibuja el selector. Devuelve los elementos de delante hacia atrás.
    pub fn dibujar_selector(&mut self, renderer: &mut GlesRenderer, escala: f64) -> Vec<KazeElemento> {
        let mut elementos = Vec::new();
        let Some(mut rejilla) = self.rejilla_selector() else { return elementos };
        // Se pinta en la pantalla principal: las posiciones, contadas desde su esquina
        let origen = self.principal().and_then(|s| self.space.output_geometry(&s)).map(|z| z.loc).unwrap_or_default();
        rejilla.panel.loc -= origen;
        for celda in &mut rejilla.celdas {
            celda.loc -= origen;
        }
        let Some(forma) = self.asegurar_forma(renderer) else { return elementos };
        let (tema, acento) = (self.tema, self.decoraciones.acento());
        let escala_entera = escala.ceil().max(1.0) as i32;

        // Las etiquetas (icono y título) que haya que pintar de nuevo
        let pendientes: Vec<(usize, Clave, Option<image::RgbaImage>)> = {
            let Some(selector) = self.atajos.selector.as_ref() else { return elementos };
            selector
                .ventanas
                .iter()
                .enumerate()
                .filter_map(|(i, ventana)| {
                    let (titulo, app) = ventana.titulo_y_app();
                    let icono = ventana.user_data().get::<Icono>().and_then(|icono| icono.0.borrow().clone());
                    let clave = Clave {
                        titulo: if titulo.is_empty() { app } else { titulo },
                        ancho: rejilla.miniatura.w,
                        escala: escala_entera,
                        tema,
                        elegida: i == selector.elegida,
                        con_icono: icono.is_some(),
                    };
                    let al_dia = selector.etiquetas[i].as_ref().is_some_and(|(c, _)| c == &clave);
                    (!al_dia).then_some((i, clave, icono))
                })
                .collect()
        };
        for (i, clave, icono) in pendientes {
            let pixeles = pintar_etiqueta(self.decoraciones.fuente(), &clave, icono.as_ref());
            let imagen = MemoryRenderBuffer::from_slice(
                &pixeles,
                Fourcc::Abgr8888,
                (clave.ancho * clave.escala, (ETIQUETA - 6) * clave.escala),
                clave.escala,
                Transform::Normal,
                None,
            );
            if let Some(selector) = self.atajos.selector.as_mut() {
                selector.etiquetas[i] = Some((clave, imagen));
            }
        }

        let Some(selector) = self.atajos.selector.as_ref() else { return elementos };
        let mut detras = Vec::new();
        for (i, ventana) in selector.ventanas.iter().enumerate() {
            let celda = rejilla.celdas[i];
            let contenido = celda.loc + Point::from((RELLENO, RELLENO));

            if let Some((_, imagen)) = &selector.etiquetas[i]
                && let Ok(etiqueta) = MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    contenido.to_f64().to_physical(escala),
                    imagen,
                    None,
                    None,
                    None,
                    Kind::Unspecified,
                )
            {
                elementos.push(KazeElemento::Barra(RescaleRenderElement::from_element(
                    etiqueta,
                    contenido.to_physical_precise_round(escala),
                    1.0,
                )));
            }

            // Miniatura: la ventana real, encogida para caber en su hueco
            let hueco = Rectangle::new(contenido + Point::from((0, ETIQUETA)), rejilla.miniatura);
            let geometria = ventana.geometry();
            if !geometria.size.is_empty() {
                let reduccion = (hueco.size.w as f64 / geometria.size.w as f64)
                    .min(hueco.size.h as f64 / geometria.size.h as f64)
                    .min(1.0);
                let ancho = (geometria.size.w as f64 * reduccion) as i32;
                let alto = (geometria.size.h as f64 * reduccion) as i32;
                let esquina = hueco.loc + Point::from(((hueco.size.w - ancho) / 2, (hueco.size.h - alto) / 2));
                let donde_pintar = (esquina - geometria.loc).to_physical_precise_round(escala);
                let origen = esquina.to_physical_precise_round(escala);
                let superficies: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                    ventana.render_elements(renderer, donde_pintar, escala.into(), 1.0);
                elementos.extend(superficies.into_iter().map(|superficie| {
                    KazeElemento::Ventana(RescaleRenderElement::from_element(superficie, origen, reduccion))
                }));
            }

            if i == selector.elegida {
                let (r, g, b) = acento.rgb(tema);
                let color_marco = [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0];
                let relleno = match tema {
                    Tema::Oscuro => [0.17, 0.18, 0.21, 1.0],
                    Tema::Claro => [1.0, 1.0, 1.0, 1.0],
                };
                let dentro = Rectangle::new(
                    celda.loc + Point::from((MARCO, MARCO)),
                    celda.size - Size::from((2 * MARCO, 2 * MARCO)),
                );
                detras.push(KazeElemento::Forma(rectangulo_redondeado(&forma, dentro, relleno, 10.0)));
                detras.push(KazeElemento::Forma(rectangulo_redondeado(&forma, celda, color_marco, 12.0)));
            }
        }
        elementos.extend(detras);

        // Al fondo, el panel (con un borde fino para que no se pierda sobre fondos
        // del mismo tono)
        let (color_panel, color_borde) = match tema {
            Tema::Oscuro => ([0.085, 0.088, 0.10, 0.94], [1.0, 1.0, 1.0, 0.10]),
            Tema::Claro => ([0.93, 0.935, 0.95, 0.95], [0.0, 0.0, 0.0, 0.12]),
        };
        elementos.push(KazeElemento::Forma(rectangulo_redondeado(&forma, rejilla.panel, color_panel, 18.0)));
        let borde = Rectangle::new(
            rejilla.panel.loc - Point::from((1, 1)),
            rejilla.panel.size + Size::from((2, 2)),
        );
        elementos.push(KazeElemento::Forma(rectangulo_redondeado(&forma, borde, color_borde, 19.0)));
        elementos
    }
}

/// Pinta el icono y el título de una ventana.
fn pintar_etiqueta(fuente: Option<&fontdue::Font>, clave: &Clave, icono: Option<&image::RgbaImage>) -> Vec<u8> {
    let s = clave.escala as f32;
    let alto = ETIQUETA - 6;
    let mut lienzo = Lienzo::nuevo(clave.ancho * clave.escala, alto * clave.escala);
    let mut x = 2.0 * s;
    if let Some(icono) = icono {
        let lado = (20 * clave.escala) as u32;
        let pequeno = image::imageops::resize(icono, lado, lado, image::imageops::FilterType::Lanczos3);
        let arriba = ((alto * clave.escala) - lado as i32) / 2;
        for (px, py, pixel) in pequeno.enumerate_pixels() {
            let [r, g, b, a] = pixel.0;
            let color = [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0];
            lienzo.mezclar(x as i32 + px as i32, arriba + py as i32, color, a as f32 / 255.0);
        }
        x += lado as f32 + 8.0 * s;
    }
    if let Some(fuente) = fuente {
        let color = match (clave.tema, clave.elegida) {
            (Tema::Oscuro, true) => [1.0, 1.0, 1.0, 1.0],
            (Tema::Oscuro, false) => [1.0, 1.0, 1.0, 0.72],
            (Tema::Claro, true) => [0.08, 0.08, 0.10, 1.0],
            (Tema::Claro, false) => [0.08, 0.08, 0.10, 0.70],
        };
        let maximo = (clave.ancho * clave.escala) as f32 - x - 2.0 * s;
        lienzo.texto(fuente, &clave.titulo, 13.0 * s, x, alto as f32 * s / 2.0, maximo, color);
    }
    lienzo.pixeles
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn pantalla() -> Rectangle<i32, Logical> {
        Rectangle::new(Point::from((0, 0)), Size::from((1920, 1080)))
    }

    #[test]
    fn pocas_ventanas_van_en_una_fila_centrada() {
        let r = rejilla(pantalla(), 3);
        assert_eq!(r.celdas.len(), 3);
        assert_eq!(r.miniatura, Size::from((ANCHO, ALTO)));
        assert!(r.celdas.iter().all(|c| c.loc.y == r.celdas[0].loc.y));
        // Centrado en la pantalla
        assert_eq!(r.panel.loc.x, (1920 - r.panel.size.w) / 2);
        assert_eq!(r.panel.loc.y, (1080 - r.panel.size.h) / 2);
        // Las celdas no se pisan
        assert!(r.celdas[0].loc.x + r.celdas[0].size.w <= r.celdas[1].loc.x);
    }

    #[test]
    fn muchas_ventanas_se_reparten_en_filas_sin_salirse() {
        for total in [8, 13, 20, 40, 80] {
            let r = rejilla(pantalla(), total);
            assert_eq!(r.celdas.len(), total);
            assert!(r.panel.size.w <= 1920 && r.panel.size.h <= 1080, "{total}: {:?}", r.panel);
            for celda in &r.celdas {
                assert!(r.panel.contains_rect(*celda), "{total}: {celda:?} fuera de {:?}", r.panel);
            }
        }
        // Con 8 ya no caben en una fila a tamaño normal
        let r = rejilla(pantalla(), 8);
        assert!(r.celdas.last().unwrap().loc.y > r.celdas[0].loc.y);
    }

    #[test]
    fn la_ultima_fila_va_centrada() {
        let r = rejilla(pantalla(), 8);
        let primera_fila: Vec<_> = r.celdas.iter().filter(|c| c.loc.y == r.celdas[0].loc.y).collect();
        let ultima = r.celdas.last().unwrap();
        let ultima_fila: Vec<_> = r.celdas.iter().filter(|c| c.loc.y == ultima.loc.y).collect();
        assert!(ultima_fila.len() < primera_fila.len());
        let centro = |fila: &[&Rectangle<i32, Logical>]| {
            (fila[0].loc.x + fila[fila.len() - 1].loc.x + fila[0].size.w) / 2
        };
        assert!((centro(&primera_fila) - centro(&ultima_fila)).abs() <= 1);
    }

    #[test]
    fn la_etiqueta_se_pinta_del_tamano_justo() {
        let clave = Clave { titulo: "Hola".into(), ancho: 240, escala: 2, tema: Tema::Oscuro, elegida: true, con_icono: false };
        assert_eq!(pintar_etiqueta(None, &clave, None).len(), (240 * 2 * (ETIQUETA - 6) * 2 * 4) as usize);
    }
}
