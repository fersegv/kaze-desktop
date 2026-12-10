//! Qué se dibuja en cada pantalla y cuándo.
//!
//! Lo comparten los dos modos de Kaze: dentro de una ventana (desarrollo, `winit.rs`)
//! y la sesión real sobre la tarjeta gráfica (`sesion.rs`).
//!
//! Kaze solo pinta cuando algo cambia: una app que se redibuja, el ratón, una
//! animación… Cuando todo está quieto, no gasta nada. Cada vez que pasa algo se
//! llama a `pedir_fotograma()`, y durante un momento se sigue pintando por si hay
//! animaciones en marcha (abrir y cerrar ventanas, fundido del fondo…).

use std::time::{Duration, Instant};

use smithay::{
    backend::renderer::{
        element::{
            AsRenderElements,
            memory::MemoryRenderBufferRenderElement,
            surface::WaylandSurfaceRenderElement,
            texture::TextureRenderElement,
            utils::RescaleRenderElement,
        },
        gles::{GlesRenderer, GlesTexture},
    },
    desktop::Window,
    output::Output,
    utils::{Logical, Point, Rectangle},
    wayland::shell::wlr_layer::Layer,
};

use crate::{Kaze, ventana::Ventana};

smithay::backend::renderer::element::render_elements! {
    /// Todo lo que Kaze sabe dibujar.
    pub KazeElemento<=GlesRenderer>;
    Ventana=RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>,
    Cierre=RescaleRenderElement<TextureRenderElement<GlesTexture>>,
    Forma=smithay::backend::renderer::gles::element::PixelShaderElement,
    Fondo=TextureRenderElement<GlesTexture>,
    Capa=WaylandSurfaceRenderElement<GlesRenderer>,
    Cursor=MemoryRenderBufferRenderElement<GlesRenderer>,
    Repintar=smithay::backend::renderer::element::solid::SolidColorRenderElement,
    Barra=RescaleRenderElement<MemoryRenderBufferRenderElement<GlesRenderer>>,
    Sombra=RescaleRenderElement<smithay::backend::renderer::gles::element::PixelShaderElement>,
}

/// Color de reserva si el fondo no se pudiera cargar (gris casi negro).
/// Formato: [rojo, verde, azul, opacidad], cada uno de 0.0 a 1.0.
pub const KAZE_FONDO: [f32; 4] = [0.055, 0.055, 0.063, 1.0];

/// Tras cualquier cambio, seguimos pintando este rato (cubre todas las animaciones,
/// la más larga es abrir una ventana: 0,7 s).
const GRACIA: Duration = Duration::from_millis(900);

impl Kaze {
    /// Algo ha cambiado: hay que pintar (y seguir pintando un momento, por las animaciones).
    pub fn pedir_fotograma(&mut self) {
        let hasta = Instant::now() + GRACIA;
        if hasta > self.animar_hasta {
            self.animar_hasta = hasta;
        }
        // Despertamos al modo que esté funcionando
        crate::winit::despertar(self);
        crate::sesion::despertar(self);
    }

    /// Hay que pintar una vez, sin animaciones de por medio (lo pide quien graba
    /// la pantalla).
    pub fn pedir_un_fotograma(&mut self) {
        let hasta = Instant::now() + Duration::from_millis(50);
        if hasta > self.animar_hasta {
            self.animar_hasta = hasta;
        }
        crate::winit::despertar(self);
        crate::sesion::despertar(self);
    }

    /// ¿Hay algo que pintar ahora mismo?
    pub fn hay_que_dibujar(&self) -> bool {
        Instant::now() < self.animar_hasta
    }

    /// Lo que se hace una vez por fotograma, antes de pintar las pantallas:
    /// olvidar animaciones acabadas y colocar las ventanas recién abiertas.
    pub fn preparar_fotograma(&mut self) {
        self.aperturas.limpiar(&self.space);
        self.cierres.retain(|cierre| !cierre.terminado());
        // Una ventana minimizada puede cerrarse sin avisar (su app se ha cerrado)
        self.ipc.minimizadas.retain(|(v, _)| smithay::utils::IsAlive::alive(v));
        self.reajustar_encajadas();
        self.sueltas_arriba();
        self.refrescar_puntero();

        let ventanas: Vec<Window> = self.space.elements().cloned().collect();
        let animacion = self.animacion_ventanas();
        for ventana in ventanas {
            if !self.aperturas.progreso(&ventana, animacion).recien_abierta {
                continue;
            }
            // A pantalla completa o maximizada ya está en su sitio: solo le damos el teclado
            let colocada = ventana.a_pantalla_completa()
                || self.antes_completa.iter().any(|(v, _)| v == &ventana)
                || self.atajos.antes.iter().any(|(v, _)| v == &ventana);
            if colocada {
                self.enfocar(&ventana);
                continue;
            }
            self.colocar_nueva(&ventana);
        }
    }

    /// Una ventana recién abierta: donde la dejaste la última vez; si es la primera
    /// vez, centrada en la pantalla del ratón. Los diálogos, centrados sobre su
    /// ventana. Y siempre entera dentro de la pantalla, por encima de la barra.
    fn colocar_nueva(&mut self, ventana: &Window) {
        use crate::memoria::{clave_de, en_cascada, meter_en};
        let raton = self.seat.get_pointer().map(|p| p.current_location()).unwrap_or_default();
        let alto_barra = self.alto_barra(ventana);
        let barra = smithay::utils::Size::from((0, alto_barra));
        let actual = ventana.geometry().size;

        self.adoptar(ventana);
        let padre = self.madre_de(ventana).and_then(|p| self.zona_entera(&p));
        let recuerdo = clave_de(ventana).and_then(|clave| self.memoria.de(&clave));

        let (zona, libre) = if let Some(padre) = padre {
            let tamano = actual + barra;
            let donde = padre.loc + Point::from(((padre.size.w - tamano.w) / 2, (padre.size.h - tamano.h) / 2));
            let centro = (padre.loc + Point::from((padre.size.w / 2, padre.size.h / 2))).to_f64();
            (Rectangle::new(donde, tamano), self.zona_libre_en(centro))
        } else if let Some(recuerdo) = recuerdo {
            let contenido = recuerdo.zona();
            let centro = (contenido.loc + Point::from((contenido.size.w / 2, contenido.size.h / 2))).to_f64();
            // Si ya no hay pantalla donde estaba, en la del ratón
            let libre = self
                .space
                .outputs()
                .filter_map(|s| self.space.output_geometry(s))
                .any(|z| z.to_f64().contains(centro))
                .then(|| self.zona_libre_en(centro))
                .flatten()
                .or_else(|| self.zona_libre_en(raton));
            (Rectangle::new(contenido.loc - Point::from((0, alto_barra)), contenido.size + barra), libre)
        } else {
            let libre = self.zona_libre_en(raton);
            let tamano = actual + barra;
            let donde = libre
                .map(|l| l.loc + Point::from(((l.size.w - tamano.w) / 2, (l.size.h - tamano.h) / 2)))
                .unwrap_or_default();
            (Rectangle::new(donde, tamano), libre)
        };
        let Some(libre) = libre else { return };

        let mut zona = meter_en(libre, zona);
        // Una ventana que llena toda la pantalla es una ventana maximizada: así la
        // app lo sabe (sus botones llegan a la esquina y no deja bordes para estirarla)
        if padre.is_none()
            && zona.size.w >= libre.size.w
            && zona.size.h >= libre.size.h
            && !ventana.es_suelta()
            && !ventana.de_tamano_fijo()
        {
            let comoda = smithay::utils::Size::from((libre.size.w * 2 / 3, libre.size.h * 3 / 4));
            let donde = libre.loc + Point::from(((libre.size.w - comoda.w) / 2, (libre.size.h - comoda.h) / 2));
            self.atajos.antes.retain(|(v, _)| v != ventana);
            self.atajos.antes.push((ventana.clone(), self.zona_contenido(ventana, Rectangle::new(donde, comoda))));
            self.space.map_element(ventana.clone(), libre.loc, true);
            self.colocar_ventana(ventana, crate::atajos::Colocacion::Maximizada);
            self.enfocar(ventana);
            return;
        }
        if padre.is_none() {
            // Que no caiga justo encima de otra ventana (se taparían del todo)
            let ocupadas: Vec<Point<i32, Logical>> = self
                .space
                .elements()
                .filter(|v| *v != ventana && !v.es_suelta())
                .filter_map(|v| self.zona_entera(v).map(|z| z.loc))
                .collect();
            zona = en_cascada(libre, zona, &ocupadas);
        }
        let contenido = self.zona_contenido(ventana, zona);
        if contenido.size != actual {
            ventana.pedir_zona(contenido, false);
        }
        self.space.map_element(ventana.clone(), contenido.loc, true);
        // La ventana nueva recibe el teclado
        self.enfocar(ventana);
    }

    /// La pantalla que contiene un punto (o la principal, si el punto cae fuera de todas).
    pub fn salida_en(&self, punto: Point<f64, Logical>) -> Option<Output> {
        self.space
            .outputs()
            .find(|salida| {
                self.space
                    .output_geometry(salida)
                    .is_some_and(|zona| zona.to_f64().contains(punto))
            })
            .cloned()
            .or_else(|| self.principal())
    }

    /// ¿Es la pantalla principal? (la de la barra, el selector de Alt+Tab…)
    pub fn es_principal(&self, salida: &Output) -> bool {
        self.principal().as_ref() == Some(salida)
    }

    /// Todo lo que hay que pintar en una pantalla, de delante hacia atrás.
    pub fn elementos_salida(&mut self, renderer: &mut GlesRenderer, salida: &Output) -> Vec<KazeElemento> {
        let escala = salida.current_scale().fractional_scale();
        let Some(zona) = self.space.output_geometry(salida) else { return Vec::new() };
        let principal = self.es_principal(salida);
        let mut elementos: Vec<KazeElemento> = Vec::new();

        // Delante de todo: el puntero (solo en la sesión real; en una ventana lo pinta tu escritorio)
        if !self.modo_ventana {
            elementos.extend(self.elementos_cursor(renderer, salida));
        }

        // Pantalla bloqueada: solo el bloqueo y el fondo (nada de ventanas ni barras)
        if self.bloqueo.activo {
            elementos.extend(self.elementos_bloqueo(renderer, salida, escala));
            if let Some(modo) = salida.current_mode() {
                elementos.extend(self.elementos_fondo(renderer, modo.size, escala));
            }
            return elementos;
        }

        // El selector de Alt+Tab (si está abierto)
        if principal {
            elementos.extend(self.dibujar_selector(renderer, escala));
        }

        // Las ventanas que se están cerrando van por encima de las demás
        elementos.extend(
            self.cierres
                .iter()
                .rev()
                .filter(|cierre| cierre.salida.as_ref().is_none_or(|s| s == salida))
                .map(|cierre| KazeElemento::Cierre(cierre.elemento())),
        );

        // Encima de las ventanas: menús y barras. Una ventana a pantalla completa (un
        // juego, un vídeo) tapa la barra de tareas; los menús de Kaze siguen encima.
        elementos.extend(elementos_capa(renderer, salida, Layer::Overlay, escala));
        let barras = elementos_capa(renderer, salida, Layer::Top, escala);
        let mut ventanas_normales: Vec<KazeElemento> = Vec::new();
        let mut completa: Vec<KazeElemento> = Vec::new();

        // La de pantalla completa que está arriba va por encima de la barra (con
        // sus menús sueltos); si otra ventana se le pone delante, vuelve a su sitio
        let arriba = self.completa_arriba(salida);
        let mut pasada = false;
        let animacion = self.animacion_ventanas();
        let ventanas: Vec<Window> = self.space.elements().rev().cloned().collect();
        for ventana in ventanas {
            let es_la_completa = arriba.as_ref() == Some(&ventana);
            let sobre_barras = es_la_completa || (arriba.is_some() && !pasada && ventana.es_suelta());
            pasada |= es_la_completa;
            let destino = if sobre_barras { &mut completa } else { &mut ventanas_normales };
            let Some(posicion) = self.space.element_location(&ventana) else { continue };
            let geometria = ventana.geometry();
            // Solo las que se ven en esta pantalla (con su barra de título, si lleva)
            let alto_barra = self.alto_barra(&ventana);
            let caja = Rectangle::new(
                posicion - Point::from((0, alto_barra)),
                geometria.size + smithay::utils::Size::from((0, alto_barra)),
            );
            if !caja.overlaps(zona) {
                continue;
            }
            let estado = self.aperturas.progreso(&ventana, animacion);
            // Apertura × efecto de levantar/aterrizar al arrastrar
            let (opacidad_arrastre, escala_arrastre) = self.efecto_arrastre(&ventana);
            let opacidad = estado.opacidad * opacidad_arrastre;
            let escala_ventana = estado.escala * escala_arrastre * self.latido_de(&ventana);

            // Las ventanas crecen desde su centro (contando su barra de título)
            let local = posicion - zona.loc;
            let centro = (local + Point::from((geometria.size.w / 2, (geometria.size.h - alto_barra) / 2)))
                .to_physical_precise_round(escala);
            let donde_pintar = (local - geometria.loc).to_physical_precise_round(escala);

            let superficies: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                ventana.render_elements(renderer, donde_pintar, escala.into(), opacidad);
            destino.extend(superficies.into_iter().map(|superficie| {
                KazeElemento::Ventana(RescaleRenderElement::from_element(superficie, centro, escala_ventana))
            }));
            // Su barra de título (si se la pone Kaze) y, detrás de todo, su sombra
            let (barra, sombra) =
                self.elementos_decoracion(renderer, &ventana, local, escala, centro, escala_ventana, opacidad);
            let destino = if sobre_barras { &mut completa } else { &mut ventanas_normales };
            destino.extend(barra);
            destino.extend(sombra);

            // Justo debajo de la ventana que arrastras: dónde va a encajar
            let es_la_arrastrada = self.arrastre.as_ref().map(|a| a.ventana == ventana).unwrap_or(false);
            if es_la_arrastrada
                && let Some((mut zona_encaje, aparicion)) = self.vista_previa_encaje()
                && zona_encaje.overlaps(zona)
                && let Some(forma) = self.asegurar_forma(renderer)
            {
                zona_encaje.loc -= zona.loc;
                let a = aparicion as f32;
                ventanas_normales.push(KazeElemento::Forma(crate::atajos::rectangulo_redondeado(
                    &forma,
                    zona_encaje,
                    [0.85, 0.85, 0.9, 0.16 * a],
                    16.0,
                )));
            }
        }

        elementos.extend(completa);
        elementos.extend(barras);
        elementos.extend(ventanas_normales);

        // Debajo de las ventanas: el escritorio y lo que vaya pegado al fondo
        elementos.extend(elementos_capa(renderer, salida, Layer::Bottom, escala));
        elementos.extend(elementos_capa(renderer, salida, Layer::Background, escala));

        // Al fondo de todo: el fondo de pantalla
        if let Some(modo) = salida.current_mode() {
            elementos.extend(self.elementos_fondo(renderer, modo.size, escala));
        }
        elementos
    }

    /// Avisa a las apps de esta pantalla de que ya pueden pintar su siguiente fotograma.
    pub fn enviar_fotogramas(&mut self, salida: &Output) {
        let ahora = self.start_time.elapsed();
        for ventana in self.space.elements() {
            if self.space.outputs_for_element(ventana).contains(salida) {
                ventana.send_frame(salida, ahora, Some(Duration::ZERO), |_, _| Some(salida.clone()));
            }
        }
        let mapa = smithay::desktop::layer_map_for_output(salida);
        for capa in mapa.layers() {
            capa.send_frame(salida, ahora, Some(Duration::ZERO), |_, _| Some(salida.clone()));
        }
        drop(mapa);
        // El puntero de las apps (por ejemplo, la "I" de escribir) también se anima
        if let smithay::input::pointer::CursorImageStatus::Surface(superficie) = &self.cursor {
            smithay::desktop::utils::send_frames_surface_tree(
                superficie,
                salida,
                ahora,
                Some(Duration::ZERO),
                |_, _| Some(salida.clone()),
            );
        }
    }

    /// Lo que se hace después de pintar: avisar a la shell, ordenar y mandar todo a las apps.
    pub fn despues_de_pintar(&mut self) {
        self.atender_fotos();
        self.apuntar_pantalla_del_raton();
        self.actualizar_escalas();
        self.publicar_ipc();
        self.space.refresh();
        self.popups.cleanup();
        let _ = self.display_handle.flush_clients();
    }
}

/// Elementos de una capa (Overlay, Top, Bottom o Background) en este fotograma.
fn elementos_capa(renderer: &mut GlesRenderer, salida: &Output, capa: Layer, escala: f64) -> Vec<KazeElemento> {
    let mapa = smithay::desktop::layer_map_for_output(salida);
    let mut elementos = Vec::new();
    // De delante hacia atrás
    for superficie in mapa.layers_on(capa).rev() {
        let Some(geometria) = mapa.layer_geometry(superficie) else { continue };
        let donde = geometria.loc.to_physical_precise_round(escala);
        let partes: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            superficie.render_elements(renderer, donde, escala.into(), 1.0);
        elementos.extend(partes.into_iter().map(KazeElemento::Capa));
    }
    elementos
}
