//! Animación de cierre de ventanas.
//!
//! Cuando una app cierra su ventana, sus imágenes desaparecen al instante.
//! Para poder animar la salida, justo antes de que se vaya le hacemos una
//! "foto" con la GPU (la pintamos en una textura aparte) y es esa foto la que
//! se encoge y se desvanece. Es la misma técnica que usan compositores como niri.

use std::time::{Duration, Instant};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Bind, Offscreen,
            damage::OutputDamageTracker,
            element::{
                AsRenderElements, Kind,
                surface::WaylandSurfaceRenderElement,
                texture::{TextureBuffer, TextureRenderElement},
                utils::RescaleRenderElement,
            },
            gles::{GlesRenderer, GlesTexture},
        },
    },
    desktop::Window,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Physical, Point, Size, Transform},
};

use crate::{Kaze, efectos::Animacion};

/// Cuánto dura la animación de cerrar. Cerrar debe ser más rápido que abrir:
/// cuando quieres que algo se vaya, que se vaya ya.
const DURACION_CIERRE: Duration = Duration::from_millis(200);
/// Tamaño final de la ventana al desaparecer (0.92 = se encoge hasta el 92%).
const ESCALA_FINAL: f64 = 0.92;
/// El cierre corto (estilo sencillo, modo ligero, con batería o jugando).
const CIERRE_CORTO: Duration = Duration::from_millis(110);
const ESCALA_CORTA: f64 = 0.97;

/// Una ventana que se está cerrando: su foto y desde cuándo.
pub struct Cierre {
    /// La ventana fotografiada (para no hacerle dos fotos)
    ventana: Window,
    foto: TextureBuffer<GlesTexture>,
    /// Dónde va la esquina de la foto en pantalla
    posicion: Point<f64, Physical>,
    /// Centro de la ventana: se encoge hacia aquí
    centro: Point<i32, Physical>,
    inicio: Instant,
    /// Lo que dura y hasta qué tamaño se encoge
    dura: Duration,
    hasta: f64,
    /// La pantalla donde estaba (la foto se pinta solo en ella)
    pub salida: Option<smithay::output::Output>,
}

impl Cierre {
    /// Hace la foto de una ventana que está a punto de cerrarse.
    /// `posicion` es donde está la ventana en el escritorio.
    pub fn foto(
        renderer: &mut GlesRenderer,
        ventana: &Window,
        posicion: Point<i32, Logical>,
        escala: f64,
    ) -> Option<Self> {
        let geometria = ventana.geometry();
        // Todo lo que pinta la ventana, incluidos menús y sombras
        let caja = smithay::desktop::space::SpaceElement::bbox(ventana);
        if caja.size.is_empty() {
            return None;
        }

        let tamano: Size<i32, Physical> = caja.size.to_physical_precise_round(escala);
        // Pintamos la ventana de forma que su caja empiece en la esquina (0,0) de la foto
        let origen = Point::<i32, Logical>::from((-caja.loc.x, -caja.loc.y)).to_physical_precise_round(escala);
        let superficies: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            ventana.render_elements(renderer, origen, escala.into(), 1.0);

        let mut textura: GlesTexture = renderer
            .create_buffer(Fourcc::Abgr8888, (tamano.w, tamano.h).into())
            .ok()?;
        {
            let mut lienzo = renderer.bind(&mut textura).ok()?;
            let mut pintor = OutputDamageTracker::new(tamano, escala, Transform::Normal);
            pintor
                .render_output(renderer, &mut lienzo, 0, &superficies, [0.0, 0.0, 0.0, 0.0])
                .ok()?;
        }
        let foto = TextureBuffer::from_texture(renderer, textura, 1, Transform::Normal, None);

        // Dónde estaba en pantalla la esquina de la caja
        let esquina = posicion - geometria.loc + caja.loc;
        let centro = posicion + Point::from((geometria.size.w / 2, geometria.size.h / 2));

        Some(Cierre {
            ventana: ventana.clone(),
            foto,
            posicion: esquina.to_physical_precise_round::<f64, i32>(escala).to_f64(),
            centro: centro.to_physical_precise_round(escala),
            inicio: Instant::now(),
            dura: DURACION_CIERRE,
            hasta: ESCALA_FINAL,
            salida: None,
        })
    }

    /// ¿Ha terminado ya la animación?
    pub fn terminado(&self) -> bool {
        self.inicio.elapsed() >= self.dura
    }

    /// Cómo se ve la foto en este fotograma: cada vez más pequeña y transparente.
    pub fn elemento(&self) -> RescaleRenderElement<TextureRenderElement<GlesTexture>> {
        let t = (self.inicio.elapsed().as_secs_f64() / self.dura.as_secs_f64()).clamp(0.0, 1.0);
        // Empieza rápido y frena al final
        let avance = 1.0 - (1.0 - t).powi(3);
        let opacidad = (1.0 - avance) as f32;
        let escala = 1.0 + (self.hasta - 1.0) * avance;

        let imagen = TextureRenderElement::from_texture_buffer(
            self.posicion,
            &self.foto,
            Some(opacidad),
            None,
            None,
            Kind::Unspecified,
        );
        RescaleRenderElement::from_element(imagen, self.centro, escala)
    }
}

impl Kaze {
    /// Hace la foto de despedida de la ventana de `superficie` y empieza su animación de cierre.
    pub fn fotografiar_cierre(&mut self, superficie: &WlSurface) {
        let animacion = self.animacion_ventanas();
        if animacion == Animacion::Ninguna {
            return;
        }
        let Some(ventana) = self
            .space
            .elements()
            .find(|v| crate::ventana::Ventana::es(*v, superficie))
            .cloned()
        else {
            return;
        };
        // Ya tiene foto: no repetimos
        if self.cierres.iter().any(|cierre| cierre.ventana == ventana) {
            return;
        }
        let Some(posicion) = self.space.element_location(&ventana) else {
            return;
        };
        // En la pantalla donde está (su centro), con la posición contada desde ella
        let centro = posicion + Point::from((ventana.geometry().size.w / 2, ventana.geometry().size.h / 2));
        let salida = self.salida_en(centro.to_f64());
        let origen = salida.as_ref().and_then(|s| self.space.output_geometry(s)).map(|z| z.loc).unwrap_or_default();
        let posicion = posicion - origen;
        let escala = salida.as_ref().map(|s| s.current_scale().fractional_scale()).unwrap_or(1.0);
        // La foto se hace con la GPU (en una ventana o en la sesión real)
        let foto = {
            let Some(renderer) = self.renderer() else { return };
            Cierre::foto(renderer, &ventana, posicion, escala)
        };
        if let Some(mut cierre) = foto {
            cierre.salida = salida;
            if animacion == Animacion::Corta {
                cierre.dura = CIERRE_CORTO;
                cierre.hasta = ESCALA_CORTA;
            }
            self.cierres.push(cierre);
        }
    }
}
