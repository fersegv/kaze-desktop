//! Arrastrar ventanas: efecto "levantar", encajar al borde (como el Aero Snap de
//! Windows) con vista previa animada, y "aterrizaje" suave al soltar.

use std::time::{Duration, Instant};

use smithay::{
    desktop::Window,
    utils::{Logical, Point, Rectangle, Size},
};

use crate::{Kaze, atajos::Colocacion};

/// Cuánto crece la ventana al levantarla (0.015 = un 1,5%).
const CRECER_AL_LEVANTAR: f64 = 0.0;
/// Cuánto se transparenta al levantarla (0.08 = un 8%).
const TRANSPARENTAR_AL_LEVANTAR: f32 = 0.08;
/// Lo que tarda en levantarse y en aterrizar.
const TIEMPO_LEVANTAR: f64 = 0.12;
const TIEMPO_ATERRIZAR: f64 = 0.22;
/// A cuántos píxeles del borde hay que llevar el ratón para encajar.
const DISTANCIA_BORDE: f64 = 6.0;
/// Lo que tarda en aparecer la vista previa de dónde va a encajar.
const TIEMPO_VISTA_PREVIA: f64 = 0.15;

/// Una ventana que se está arrastrando.
pub struct Arrastre {
    pub ventana: Window,
    inicio: Instant,
    /// Dónde encajaría si la soltaras ahora mismo
    zona: Option<Colocacion>,
    zona_desde: Instant,
    /// El tamaño que va a tener (si se ha desencajado y la app aún no lo ha aplicado)
    tamano: Option<Size<i32, Logical>>,
}

/// Curva suave: empieza rápido y frena al final.
fn frenada(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

impl Kaze {
    /// Empieza a arrastrar una ventana.
    pub fn empezar_arrastre(&mut self, ventana: &Window) {
        self.aterrizajes.retain(|(v, _)| v != ventana);
        self.arrastre = Some(Arrastre {
            ventana: ventana.clone(),
            inicio: Instant::now(),
            zona: None,
            zona_desde: Instant::now(),
            tamano: None,
        });
    }

    /// El ratón se ha movido durante el arrastre: ¿estamos en un borde? Cuenta la
    /// pantalla donde está el ratón; un lado que da a otra pantalla no es un borde
    /// (por ahí se pasa a la otra).
    pub fn mover_arrastre(&mut self, puntero: Point<f64, Logical>) {
        let Some(pantalla) = self.salida_en(puntero).and_then(|s| self.space.output_geometry(&s)) else {
            return;
        };
        let pantalla = pantalla.to_f64();
        let hay_otra = |x: f64| {
            let fuera = Point::from((x, puntero.y));
            self.space.outputs().filter_map(|s| self.space.output_geometry(s)).any(|z| z.to_f64().contains(fuera))
        };
        let (izquierda, derecha) = (pantalla.loc.x, pantalla.loc.x + pantalla.size.w);
        let zona = if puntero.y <= pantalla.loc.y + DISTANCIA_BORDE {
            Some(Colocacion::Maximizada)
        } else if puntero.x <= izquierda + DISTANCIA_BORDE && !hay_otra(izquierda - 2.0) {
            Some(Colocacion::Izquierda)
        } else if puntero.x >= derecha - DISTANCIA_BORDE && !hay_otra(derecha + 1.0) {
            Some(Colocacion::Derecha)
        } else {
            None
        };
        if let Some(arrastre) = self.arrastre.as_mut()
            && arrastre.zona != zona
        {
            arrastre.zona = zona;
            arrastre.zona_desde = Instant::now();
        }
    }

    /// Se ha soltado la ventana: encaja si estaba en un borde y "aterriza".
    pub fn terminar_arrastre(&mut self) {
        let Some(arrastre) = self.arrastre.take() else { return };
        let raton = self.seat.get_pointer().map(|p| p.current_location()).unwrap_or_default();
        if let Some(zona) = arrastre.zona
            && let Some(salida) = self.salida_en(raton)
        {
            self.colocar_ventana_en(&arrastre.ventana, zona, &salida);
        } else if let Some(donde) = self.space.element_location(&arrastre.ventana) {
            // Ninguna ventana se queda a medias fuera de la pantalla ni por detrás
            // de la barra de tareas: si la sueltas ahí, vuelve dentro
            let tamano = arrastre.tamano.unwrap_or_else(|| arrastre.ventana.geometry().size);
            self.llevar_dentro(&arrastre.ventana, Rectangle::new(donde, tamano));
            self.recordar_luego(&arrastre.ventana);
        }
        self.aterrizajes.push((arrastre.ventana, Instant::now()));
    }

    /// Si la ventana estaba maximizada o encajada, al empezar a arrastrarla
    /// recupera su tamaño de antes. Devuelve su nueva posición, calculada para que
    /// el ratón siga "agarrándola" por el mismo sitio de la barra de título.
    pub fn desencajar(&mut self, ventana: &Window, puntero: Point<f64, Logical>) -> Option<Point<i32, Logical>> {
        let indice = self.atajos.antes.iter().position(|(v, _)| v == ventana)?;
        let (_, antes) = self.atajos.antes.remove(indice);
        let posicion = self.space.element_location(ventana)?;
        let ancho_actual = ventana.geometry().size.w.max(1) as f64;

        // En qué parte de la barra la tenías agarrada (0 = izquierda, 1 = derecha)
        let proporcion = ((puntero.x - posicion.x as f64) / ancho_actual).clamp(0.0, 1.0);
        let nueva = Point::from((
            (puntero.x - proporcion * antes.size.w as f64).round() as i32,
            posicion.y,
        ));

        crate::ventana::Ventana::pedir_zona(ventana, Rectangle::new(nueva, antes.size), false);
        if let Some(arrastre) = self.arrastre.as_mut() {
            arrastre.tamano = Some(antes.size);
        }
        Some(nueva)
    }

    /// Efecto de levantar/aterrizar para una ventana: (opacidad, escala) a multiplicar.
    pub fn efecto_arrastre(&mut self, ventana: &Window) -> (f32, f64) {
        self.aterrizajes
            .retain(|(_, inicio)| inicio.elapsed() < Duration::from_secs_f64(TIEMPO_ATERRIZAR));

        let levantada = match &self.arrastre {
            Some(arrastre) if &arrastre.ventana == ventana => {
                frenada(arrastre.inicio.elapsed().as_secs_f64() / TIEMPO_LEVANTAR)
            }
            _ => match self.aterrizajes.iter().find(|(v, _)| v == ventana) {
                Some((_, inicio)) => 1.0 - frenada(inicio.elapsed().as_secs_f64() / TIEMPO_ATERRIZAR),
                None => 0.0,
            },
        };
        (
            1.0 - TRANSPARENTAR_AL_LEVANTAR * levantada as f32,
            1.0 + CRECER_AL_LEVANTAR * levantada,
        )
    }

    /// Vista previa de dónde encajará la ventana: (zona, cuánto se ve de 0 a 1).
    pub fn vista_previa_encaje(&self) -> Option<(Rectangle<i32, Logical>, f64)> {
        let arrastre = self.arrastre.as_ref()?;
        let raton = self.seat.get_pointer().map(|p| p.current_location())?;
        let zona = self.zona_de(arrastre.zona?, &self.salida_en(raton)?)?;
        let aparicion = frenada(arrastre.zona_desde.elapsed().as_secs_f64() / TIEMPO_VISTA_PREVIA);

        // Crece desde el 96% hasta su tamaño, con un margen de 10 píxeles
        let margen = 10;
        let base = Rectangle::new(
            zona.loc + Point::from((margen, margen)),
            Size::from((zona.size.w - 2 * margen, zona.size.h - 2 * margen)),
        );
        let escala = 0.96 + 0.04 * aparicion;
        let ancho = (base.size.w as f64 * escala) as i32;
        let alto = (base.size.h as f64 * escala) as i32;
        let rect = Rectangle::new(
            base.loc + Point::from(((base.size.w - ancho) / 2, (base.size.h - alto) / 2)),
            Size::from((ancho, alto)),
        );
        Some((rect, aparicion))
    }
}
