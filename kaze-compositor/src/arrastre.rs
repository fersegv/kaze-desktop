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
    /// Dónde estaba el ratón al agarrarla
    agarrada: Point<f64, Logical>,
    /// Desde cuándo está levantada: desde que el ratón se mueve de verdad (un clic
    /// en la barra de título sin arrastrar no la levanta)
    levantada: Option<Instant>,
    /// Dónde encajaría si la soltaras ahora mismo
    zona: Option<Colocacion>,
    zona_desde: Instant,
    /// El tamaño que va a tener (si se ha desencajado y la app aún no lo ha aplicado)
    tamano: Option<Size<i32, Logical>>,
}

/// Lo que tiene que moverse el ratón (en píxeles) para que cuente como arrastrar.
const HOLGURA: f64 = 4.0;

/// Cuánto hay que empujar contra el borde (en píxeles de movimiento del ratón)
/// para pasar a la pantalla de al lado mientras se arrastra una ventana.
const FRENO: f64 = 140.0;

/// El ratón está en `pantalla` y quiere ir a `pos`: si se sale, se queda en el
/// borde hasta que lo empujado contra él (`empuje`) pasa de `FRENO`.
pub fn frenar(
    pantalla: Rectangle<f64, Logical>,
    pos: Point<f64, Logical>,
    movido: Point<f64, Logical>,
    empuje: &mut f64,
) -> Point<f64, Logical> {
    let (derecha, abajo) = (pantalla.loc.x + pantalla.size.w - 1.0, pantalla.loc.y + pantalla.size.h - 1.0);
    let fuera_x = pos.x < pantalla.loc.x || pos.x > derecha;
    let fuera_y = pos.y < pantalla.loc.y || pos.y > abajo;
    if !fuera_x && !fuera_y {
        // Lejos del borde se olvida lo empujado
        let lejos = pos.x > pantalla.loc.x + 2.0 && pos.x < derecha - 2.0 && pos.y > pantalla.loc.y + 2.0 && pos.y < abajo - 2.0;
        if lejos {
            *empuje = 0.0;
        }
        return pos;
    }
    *empuje += if fuera_x { movido.x.abs() } else { 0.0 } + if fuera_y { movido.y.abs() } else { 0.0 };
    if *empuje >= FRENO {
        *empuje = 0.0;
        return pos;
    }
    Point::from((pos.x.clamp(pantalla.loc.x, derecha), pos.y.clamp(pantalla.loc.y, abajo)))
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
        let agarrada = self.seat.get_pointer().map(|p| p.current_location()).unwrap_or_default();
        self.arrastre = Some(Arrastre {
            ventana: ventana.clone(),
            agarrada,
            levantada: None,
            zona: None,
            zona_desde: Instant::now(),
            tamano: None,
        });
    }

    /// El ratón se ha movido durante el arrastre: ¿estamos en un borde de la
    /// pantalla donde está? También vale el lado que da a otra pantalla: ahí el
    /// ratón se frena un momento (`frenar_en_borde`) para que dé tiempo a encajar.
    pub fn mover_arrastre(&mut self, puntero: Point<f64, Logical>) {
        if let Some(arrastre) = self.arrastre.as_mut()
            && arrastre.levantada.is_none()
        {
            let movido = puntero - arrastre.agarrada;
            if movido.x.abs().max(movido.y.abs()) >= HOLGURA {
                arrastre.levantada = Some(Instant::now());
            }
        }
        let Some(pantalla) = self.salida_en(puntero).and_then(|s| self.space.output_geometry(&s)) else {
            return;
        };
        let pantalla = pantalla.to_f64();
        let zona = if puntero.y <= pantalla.loc.y + DISTANCIA_BORDE {
            Some(Colocacion::Maximizada)
        } else if puntero.x <= pantalla.loc.x + DISTANCIA_BORDE {
            Some(Colocacion::Izquierda)
        } else if puntero.x >= pantalla.loc.x + pantalla.size.w - DISTANCIA_BORDE {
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

    /// Arrastrando una ventana, el ratón no salta a la pantalla de al lado a la
    /// primera: se queda en el borde hasta que sigues empujando un poco. Así se
    /// puede encajar una ventana en el lado que da a otra pantalla (como en
    /// Windows) y, si lo que quieres es pasarla, basta con no parar.
    pub fn frenar_en_borde(
        &mut self,
        antes: Point<f64, Logical>,
        pos: Point<f64, Logical>,
        movido: Point<f64, Logical>,
    ) -> Point<f64, Logical> {
        if self.arrastre.is_none() {
            self.empuje = 0.0;
            return pos;
        }
        let Some(pantalla) = self.salida_en(antes).and_then(|s| self.space.output_geometry(&s)) else {
            return pos;
        };
        frenar(pantalla.to_f64(), pos, movido, &mut self.empuje)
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
        if arrastre.levantada.is_some() {
            self.aterrizajes.push((arrastre.ventana, Instant::now()));
        }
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
        if !self.se_levanta_al_arrastrar() {
            self.aterrizajes.clear();
            return (1.0, 1.0);
        }
        self.aterrizajes
            .retain(|(_, inicio)| inicio.elapsed() < Duration::from_secs_f64(TIEMPO_ATERRIZAR));

        let levantada = match &self.arrastre {
            Some(arrastre) if &arrastre.ventana == ventana => arrastre
                .levantada
                .map_or(0.0, |desde| frenada(desde.elapsed().as_secs_f64() / TIEMPO_LEVANTAR)),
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

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_borde_entre_pantallas_frena() {
        let pantalla = Rectangle::new(Point::from((1536.0, 0.0)), Size::from((1920.0, 1080.0)));
        let mut empuje = 0.0;
        // Dentro: no se toca
        let dentro = Point::from((2000.0, 500.0));
        assert_eq!(frenar(pantalla, dentro, Point::from((-10.0, 0.0)), &mut empuje), dentro);
        // Contra el borde izquierdo: se queda en él…
        let fuera = Point::from((1500.0, 500.0));
        let frenado = frenar(pantalla, fuera, Point::from((-40.0, 0.0)), &mut empuje);
        assert_eq!(frenado, Point::from((1536.0, 500.0)));
        // …hasta que se empuja lo bastante
        assert_eq!(frenar(pantalla, fuera, Point::from((-40.0, 0.0)), &mut empuje), frenado);
        assert_eq!(frenar(pantalla, fuera, Point::from((-40.0, 0.0)), &mut empuje), frenado);
        assert_eq!(frenar(pantalla, fuera, Point::from((-40.0, 0.0)), &mut empuje), fuera);
        assert_eq!(empuje, 0.0);
        // Si te apartas del borde, lo empujado se olvida
        let _ = frenar(pantalla, fuera, Point::from((-40.0, 0.0)), &mut empuje);
        assert!(empuje > 0.0);
        let _ = frenar(pantalla, dentro, Point::from((400.0, 0.0)), &mut empuje);
        assert_eq!(empuje, 0.0);
    }
}
