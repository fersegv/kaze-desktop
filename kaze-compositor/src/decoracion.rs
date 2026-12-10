//! Las barras de título que dibuja Kaze.
//!
//! Muchas apps no dibujan su propia barra (las de KDE y Qt, las de Electron como
//! Spotify o Discord, las antiguas de X11, Wine…): le piden al escritorio que se la
//! ponga. Antes cada una se apañaba como podía (barras feas, o ninguna). Ahora Kaze
//! les pone la misma barra a todas, con el estilo de Kaze, y se puede personalizar
//! en Configuración → Ventanas: botones como Windows o como Mac, alto, título
//! centrado, sombras.
//!
//! Las apps que sí traen su barra (las de GTK como Archivos, Chrome, Steam…) se
//! quedan con la suya.
//!
//! La barra se pinta con el procesador en una imagen (texto incluido) y solo se
//! vuelve a pintar cuando cambia algo: el título, el tamaño, pasar el ratón por un
//! botón… El resto del tiempo es gratis.

use std::time::{Duration, Instant};

use kaze_ipc::{Acento, Apariencia, BotonesVentana, Tema, Ventanas};
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                Kind,
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                utils::RescaleRenderElement,
            },
            gles::{GlesPixelProgram, GlesRenderer, Uniform, UniformName, UniformType, UniformValue, element::PixelShaderElement},
        },
    },
    desktop::Window,
    reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as ModoDecoracion,
    utils::{Logical, Physical, Point, Rectangle, Size, Transform},
    xwayland::xwm::{MwmDecorationsHint, WmWindowType},
};

use crate::{Kaze, render::KazeElemento, ventana::Ventana};

/// Las partes de la barra donde se puede hacer clic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parte {
    Titulo,
    Minimizar,
    Maximizar,
    Cerrar,
}

/// Cuánto sobresale la sombra alrededor de la ventana.
const MARGEN_SOMBRA: i32 = 28;
/// Dos clics en la barra en menos de esto: maximizar o restaurar.
const DOBLE_CLIC: Duration = Duration::from_millis(400);

/// Lo que define cómo se ve una barra: si nada de esto cambia, no se repinta.
#[derive(Debug, Clone, PartialEq)]
struct Clave {
    ancho: i32,
    escala: i32,
    titulo: String,
    activa: bool,
    maximizada: bool,
    encima: Option<Parte>,
    pulsada: Option<Parte>,
    opciones: Ventanas,
    tema: Tema,
    acento: Acento,
}

struct Barra {
    ventana: Window,
    clave: Clave,
    imagen: MemoryRenderBuffer,
}

/// La sombra ya hecha de una ventana. Mientras nada cambie se pinta la misma:
/// una nueva en cada imagen obligaría a repintar su trozo de pantalla siempre.
struct Sombra {
    ventana: Window,
    marco: Rectangle<i32, Logical>,
    opacidad: f32,
    fuerza: f32,
    elemento: PixelShaderElement,
}

pub struct Decoraciones {
    pub opciones: Ventanas,
    tema: Tema,
    acento: Acento,
    /// La fuente del título (se carga la primera vez que hace falta)
    fuente: Option<Option<fontdue::Font>>,
    barras: Vec<Barra>,
    sombra: Option<GlesPixelProgram>,
    sombras: Vec<Sombra>,
    /// Botón (o título) bajo el ratón
    pub encima: Option<(Window, Parte)>,
    /// Botón que se ha pulsado (se ejecuta al soltar encima, como en Windows)
    pub pulsada: Option<(Window, Parte)>,
    ultimo_clic: Option<(Window, Instant)>,
}

impl Decoraciones {
    pub fn nuevas() -> Self {
        let apariencia = apariencia_guardada();
        Decoraciones {
            opciones: apariencia.ventanas,
            tema: apariencia.tema,
            acento: apariencia.acento,
            fuente: None,
            barras: Vec::new(),
            sombra: None,
            sombras: Vec::new(),
            encima: None,
            pulsada: None,
            ultimo_clic: None,
        }
    }

    /// Ha cambiado la apariencia (desde Configuración). true si afecta a las ventanas.
    pub fn cambiar(&mut self, apariencia: &Apariencia) -> bool {
        let cambia = self.opciones != apariencia.ventanas
            || self.tema != apariencia.tema
            || self.acento != apariencia.acento;
        self.opciones = apariencia.ventanas;
        self.tema = apariencia.tema;
        self.acento = apariencia.acento;
        cambia
    }

    pub fn acento(&self) -> Acento {
        self.acento
    }

    pub(crate) fn fuente(&mut self) -> Option<&fontdue::Font> {
        self.fuente.get_or_insert_with(cargar_fuente).as_ref()
    }
}

fn apariencia_guardada() -> Apariencia {
    let ruta = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default()
        .join(".config/kaze/apariencia.json");
    std::fs::read_to_string(ruta)
        .ok()
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default()
}

/// La fuente de Kaze (Inter) o, si no está, la que tenga el sistema.
fn cargar_fuente() -> Option<fontdue::Font> {
    let mut rutas: Vec<std::path::PathBuf> = Vec::new();
    for patron in ["Inter:medium", "Inter", "sans-serif:medium", "sans-serif"] {
        if let Ok(salida) = std::process::Command::new("fc-match").args(["-f", "%{file}", patron]).output()
            && salida.status.success()
        {
            let ruta = String::from_utf8_lossy(&salida.stdout).trim().to_string();
            if !ruta.is_empty() {
                rutas.push(ruta.into());
            }
        }
    }
    rutas.extend(
        [
            "/usr/share/fonts/rsms-inter-fonts/Inter-Medium.otf",
            "/usr/share/fonts/rsms-inter-fonts/InterVariable.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Medium.ttf",
            "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]
        .map(std::path::PathBuf::from),
    );
    for ruta in rutas {
        let Ok(datos) = std::fs::read(&ruta) else { continue };
        if let Ok(fuente) = fontdue::Font::from_bytes(datos, fontdue::FontSettings::default()) {
            return Some(fuente);
        }
    }
    eprintln!("Kaze: no encuentro ninguna fuente para las barras de título");
    None
}

impl Kaze {
    /// ¿Le pone Kaze la barra de título a esta ventana?
    pub fn lleva_barra(&self, ventana: &Window) -> bool {
        if ventana.a_pantalla_completa() {
            return false;
        }
        if let Some(x11) = ventana.x11_surface() {
            // Las X11 que no traen la suya (y que son ventanas de verdad, no menús,
            // avisos o pantallas de carga)
            // La app dice qué adornos quiere: sin título, sin barra
            let sin_titulo = x11.motif_hints().decorations.is_some_and(|adornos| {
                !adornos.intersects(MwmDecorationsHint::ALL | MwmDecorationsHint::TITLE)
            });
            // Una ventana que no dice qué es ni se deja cambiar de tamaño es una
            // pantalla de carga (la de "Actualizando Steam…"): va sin barra
            let de_carga = x11.window_type().is_none()
                && x11.motif_hints().decorations.is_none()
                && x11.is_transient_for().is_none()
                && ventana.de_tamano_fijo();
            return !x11.is_override_redirect()
                && !sin_titulo
                && !de_carga
                && matches!(
                    x11.window_type(),
                    None | Some(WmWindowType::Normal) | Some(WmWindowType::Dialog) | Some(WmWindowType::Utility)
                );
        }
        // Las Wayland que nos la han pedido (protocolo xdg-decoration)
        ventana.toplevel().is_some_and(|t| {
            t.with_committed_state(|estado| {
                estado.is_some_and(|e| e.decoration_mode == Some(ModoDecoracion::ServerSide))
            })
        })
    }

    /// Alto de la barra de título de esta ventana (0 si no lleva).
    pub fn alto_barra(&self, ventana: &Window) -> i32 {
        if self.lleva_barra(ventana) {
            self.decoraciones.opciones.alto.pixeles()
        } else {
            0
        }
    }

    /// La parte de una zona que le toca al contenido de la ventana (quitando su barra).
    pub fn zona_contenido(&self, ventana: &Window, zona: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
        let alto = self.alto_barra(ventana);
        Rectangle::new(
            zona.loc + Point::from((0, alto)),
            Size::from((zona.size.w, (zona.size.h - alto).max(1))),
        )
    }

    /// Dónde está la barra de una ventana (en coordenadas globales).
    pub fn zona_barra(&self, ventana: &Window) -> Option<Rectangle<i32, Logical>> {
        let alto = self.alto_barra(ventana);
        if alto == 0 {
            return None;
        }
        let donde = self.space.element_location(ventana)?;
        let ancho = ventana.geometry().size.w;
        Some(Rectangle::new(donde - Point::from((0, alto)), Size::from((ancho, alto))))
    }

    /// ¿Qué barra (y qué parte) hay bajo el ratón? Respeta qué ventana está encima
    /// de cuál: si otra ventana tapa la barra, no cuenta.
    pub fn decoracion_en(&self, punto: Point<f64, Logical>) -> Option<(Window, Parte)> {
        for ventana in self.space.elements().rev() {
            // Si cae dentro de esta ventana, la de debajo no cuenta
            if let Some(donde) = self.space.element_location(ventana) {
                let caja = Rectangle::new(donde, ventana.geometry().size).to_f64();
                if caja.contains(punto) {
                    return None;
                }
            }
            if let Some(barra) = self.zona_barra(ventana)
                && barra.to_f64().contains(punto)
            {
                let x = punto.x - barra.loc.x as f64;
                let parte = parte_en(&self.decoraciones.opciones, barra.size, x, punto.y - barra.loc.y as f64);
                return Some((ventana.clone(), parte));
            }
        }
        None
    }

    /// El ratón se ha movido: ¿sobre qué botón está? (para iluminarlo)
    pub fn mover_sobre_barras(&mut self, punto: Point<f64, Logical>) {
        let ahora = self.decoracion_en(punto);
        if ahora != self.decoraciones.encima {
            self.decoraciones.encima = ahora.clone();
            self.pedir_fotograma();
        }
        // Encima de una barra, la flecha normal (no la "I" de escribir de la app de debajo)
        if ahora.is_some() {
            self.cambiar_cursor(smithay::input::pointer::CursorImageStatus::default_named());
        }
    }

    /// Clic en una barra. Devuelve true si era en una barra (y ya está gestionado).
    pub fn pulsar_barra(&mut self, punto: Point<f64, Logical>, pulsado: bool, boton: u32) -> bool {
        const BTN_IZQUIERDO: u32 = 0x110;
        const BTN_CENTRAL: u32 = 0x112;
        if !pulsado {
            // Al soltar: si sigues encima del mismo botón, se ejecuta
            let Some((ventana, parte)) = self.decoraciones.pulsada.take() else { return false };
            self.pedir_fotograma();
            if self.decoracion_en(punto) == Some((ventana.clone(), parte)) {
                match parte {
                    Parte::Cerrar => ventana.cerrar(),
                    Parte::Minimizar => self.minimizar(&ventana),
                    Parte::Maximizar => self.alternar_maximizada(&ventana),
                    Parte::Titulo => {}
                }
            }
            return true;
        }
        let Some((ventana, parte)) = self.decoracion_en(punto) else { return false };
        self.enfocar(&ventana);
        // Clic con la rueda en la barra: cerrar (como en muchas apps)
        if boton == BTN_CENTRAL && parte == Parte::Titulo {
            ventana.cerrar();
            return true;
        }
        if boton != BTN_IZQUIERDO {
            return true;
        }
        if parte != Parte::Titulo {
            self.decoraciones.pulsada = Some((ventana, parte));
            self.pedir_fotograma();
            return true;
        }
        // Doble clic en el título: maximizar o restaurar
        let doble = self
            .decoraciones
            .ultimo_clic
            .as_ref()
            .is_some_and(|(v, cuando)| v == &ventana && cuando.elapsed() < DOBLE_CLIC);
        if doble {
            self.decoraciones.ultimo_clic = None;
            self.alternar_maximizada(&ventana);
            return true;
        }
        self.decoraciones.ultimo_clic = Some((ventana.clone(), Instant::now()));
        // Arrastrar la barra: mover la ventana (con encaje a los bordes)
        let Some(puntero) = self.seat.get_pointer() else { return true };
        let Some(donde) = self.space.element_location(&ventana) else { return true };
        self.empezar_arrastre(&ventana);
        let grab = crate::grabs::MoveSurfaceGrab {
            start_data: smithay::input::pointer::GrabStartData {
                focus: None,
                button: boton,
                location: punto,
            },
            window: ventana,
            initial_window_location: donde,
            desencajada: false,
        };
        puntero.set_grab(
            self,
            grab,
            smithay::utils::SERIAL_COUNTER.next_serial(),
            smithay::input::pointer::Focus::Clear,
        );
        true
    }

    /// Maximizar si no lo está; si lo está (o está encajada), volver a como estaba.
    pub fn alternar_maximizada(&mut self, ventana: &Window) {
        if !self.restaurar_ventana(ventana) {
            self.colocar_ventana(ventana, crate::atajos::Colocacion::Maximizada);
        }
    }

    /// Una ventana se ha cerrado: olvidamos su barra.
    pub fn olvidar_barra(&mut self, ventana: &Window) {
        self.decoraciones.barras.retain(|b| &b.ventana != ventana);
        self.decoraciones.sombras.retain(|s| &s.ventana != ventana);
        if self.decoraciones.encima.as_ref().is_some_and(|(v, _)| v == ventana) {
            self.decoraciones.encima = None;
        }
        if self.decoraciones.pulsada.as_ref().is_some_and(|(v, _)| v == ventana) {
            self.decoraciones.pulsada = None;
        }
    }

    /// La barra y la sombra de una ventana, listas para pintar.
    /// `local` es dónde está la ventana dentro de la pantalla; `centro` y
    /// `escala_ventana`, la animación de abrir/cerrar/arrastrar.
    #[allow(clippy::too_many_arguments)]
    pub fn elementos_decoracion(
        &mut self,
        renderer: &mut GlesRenderer,
        ventana: &Window,
        local: Point<i32, Logical>,
        escala: f64,
        centro: Point<i32, Physical>,
        escala_ventana: f64,
        opacidad: f32,
    ) -> (Vec<KazeElemento>, Vec<KazeElemento>) {
        let mut delante = Vec::new();
        let mut detras = Vec::new();
        let alto = self.alto_barra(ventana);
        let tamano = ventana.geometry().size;

        // La barra
        if alto > 0 && tamano.w > 0 {
            let escala_entera = escala.ceil().max(1.0) as i32;
            let activa = self.es_la_activa(ventana);
            let (titulo, _) = ventana.titulo_y_app();
            let clave = Clave {
                ancho: tamano.w,
                escala: escala_entera,
                titulo,
                activa,
                maximizada: self.atajos.antes.iter().any(|(v, _)| v == ventana),
                encima: self.decoraciones.encima.as_ref().filter(|(v, _)| v == ventana).map(|(_, p)| *p),
                pulsada: self.decoraciones.pulsada.as_ref().filter(|(v, _)| v == ventana).map(|(_, p)| *p),
                opciones: self.decoraciones.opciones,
                tema: self.decoraciones.tema,
                acento: self.decoraciones.acento,
            };
            let ya_esta = self
                .decoraciones
                .barras
                .iter()
                .any(|b| &b.ventana == ventana && b.clave == clave);
            if !ya_esta {
                let pixeles = pintar_barra(self.decoraciones.fuente(), &clave, alto);
                let imagen = MemoryRenderBuffer::from_slice(
                    &pixeles,
                    Fourcc::Abgr8888,
                    (tamano.w * escala_entera, alto * escala_entera),
                    escala_entera,
                    Transform::Normal,
                    None,
                );
                self.decoraciones.barras.retain(|b| &b.ventana != ventana);
                self.decoraciones.barras.push(Barra { ventana: ventana.clone(), clave, imagen });
            }
            if let Some(barra) = self.decoraciones.barras.iter().find(|b| &b.ventana == ventana) {
                let donde = (local - Point::from((0, alto))).to_f64().to_physical(escala);
                if let Ok(elemento) = MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    donde,
                    &barra.imagen,
                    Some(opacidad),
                    None,
                    None,
                    Kind::Unspecified,
                ) {
                    delante.push(KazeElemento::Barra(RescaleRenderElement::from_element(
                        elemento,
                        centro,
                        escala_ventana,
                    )));
                }
            }
        }

        // La sombra (solo para las que lleva Kaze: las demás traen la suya)
        if alto > 0 && self.decoraciones.opciones.sombras && !self.es_encajada(ventana) {
            if self.decoraciones.sombra.is_none() {
                self.decoraciones.sombra = compilar_sombra(renderer);
            }
            if let Some(programa) = self.decoraciones.sombra.clone() {
                let marco = Rectangle::new(
                    local - Point::from((MARGEN_SOMBRA, alto + MARGEN_SOMBRA)),
                    Size::from((tamano.w + 2 * MARGEN_SOMBRA, tamano.h + alto + 2 * MARGEN_SOMBRA)),
                );
                let activa = self.es_la_activa(ventana);
                let fuerza = match (self.decoraciones.tema, activa) {
                    (Tema::Oscuro, true) => 0.55,
                    (Tema::Oscuro, false) => 0.35,
                    (Tema::Claro, true) => 0.28,
                    (Tema::Claro, false) => 0.16,
                };
                let hecha = self
                    .decoraciones
                    .sombras
                    .iter()
                    .find(|s| &s.ventana == ventana && s.marco == marco && s.opacidad == opacidad && s.fuerza == fuerza)
                    .map(|s| s.elemento.clone());
                let elemento = hecha.unwrap_or_else(|| {
                    let elemento = PixelShaderElement::new(
                        programa,
                        marco,
                        None,
                        opacidad,
                        vec![
                            Uniform::new("margen", UniformValue::_1f(MARGEN_SOMBRA as f32)),
                            Uniform::new("radio", UniformValue::_1f(8.0)),
                            Uniform::new("fuerza", UniformValue::_1f(fuerza)),
                        ],
                        Kind::Unspecified,
                    );
                    self.decoraciones.sombras.retain(|s| &s.ventana != ventana && smithay::utils::IsAlive::alive(&s.ventana));
                    self.decoraciones.sombras.push(Sombra {
                        ventana: ventana.clone(),
                        marco,
                        opacidad,
                        fuerza,
                        elemento: elemento.clone(),
                    });
                    elemento
                });
                detras.push(KazeElemento::Sombra(RescaleRenderElement::from_element(
                    elemento,
                    centro,
                    escala_ventana,
                )));
            }
        }
        (delante, detras)
    }

    fn es_la_activa(&self, ventana: &Window) -> bool {
        let foco = self.seat.get_keyboard().and_then(|t| t.current_focus());
        foco.is_some() && foco == ventana.foco()
    }

    /// Maximizada o pegada a media pantalla (sin sombra: toca los bordes)
    fn es_encajada(&self, ventana: &Window) -> bool {
        self.atajos.antes.iter().any(|(v, _)| v == ventana)
    }
}

/// Qué parte de la barra hay en (x, y), en píxeles lógicos desde su esquina.
fn parte_en(opciones: &Ventanas, tamano: Size<i32, Logical>, x: f64, y: f64) -> Parte {
    for (parte, zona) in zonas_clic(opciones, tamano.w, tamano.h) {
        if zona.to_f64().contains(Point::from((x, y))) {
            return parte;
        }
    }
    Parte::Titulo
}

/// Dónde se puede pulsar cada botón: algo más que lo que se ve. Cada botón vale de
/// arriba abajo de la barra, y el de la esquina llega hasta el borde: con la ventana
/// maximizada, llevar el ratón a la esquina de la pantalla y pulsar la cierra, sin
/// apuntar (como en Windows).
fn zonas_clic(opciones: &Ventanas, ancho: i32, alto: i32) -> Vec<(Parte, Rectangle<i32, Logical>)> {
    let pintados = zonas_botones(opciones, ancho, alto);
    let (izquierda, derecha) = pintados.iter().fold((i32::MAX, i32::MIN), |(i, d), (_, z)| {
        (i.min(z.loc.x), d.max(z.loc.x + z.size.w))
    });
    pintados
        .into_iter()
        .map(|(parte, zona)| {
            let (mut x0, mut x1) = (zona.loc.x, zona.loc.x + zona.size.w);
            match opciones.botones {
                BotonesVentana::Windows if x1 == derecha => x1 = ancho,
                BotonesVentana::Mac if x0 == izquierda => x0 = 0,
                _ => {}
            }
            (parte, Rectangle::new(Point::from((x0, 0)), Size::from((x1 - x0, alto))))
        })
        .collect()
}

/// Dónde va cada botón (en píxeles lógicos dentro de la barra).
fn zonas_botones(opciones: &Ventanas, ancho: i32, alto: i32) -> Vec<(Parte, Rectangle<i32, Logical>)> {
    match opciones.botones {
        BotonesVentana::Windows => {
            // Tres botones a la derecha, con un poco de margen, como los de Archivos
            let (boton_ancho, boton_alto) = (44, (alto - 8).max(16));
            let y = (alto - boton_alto) / 2;
            let derecha = ancho - 4;
            [Parte::Cerrar, Parte::Maximizar, Parte::Minimizar]
                .into_iter()
                .enumerate()
                .map(|(i, parte)| {
                    let x = derecha - boton_ancho * (i as i32 + 1);
                    (parte, Rectangle::new(Point::from((x, y)), Size::from((boton_ancho, boton_alto))))
                })
                .collect()
        }
        BotonesVentana::Mac => {
            // Tres círculos a la izquierda (la zona de clic es algo mayor que el círculo)
            let lado = 20;
            let y = (alto - lado) / 2;
            [Parte::Cerrar, Parte::Minimizar, Parte::Maximizar]
                .into_iter()
                .enumerate()
                .map(|(i, parte)| {
                    let x = 8 + i as i32 * 20;
                    (parte, Rectangle::new(Point::from((x, y)), Size::from((lado, lado))))
                })
                .collect()
        }
    }
}

// ───────────── Pintar la barra (con el procesador) ─────────────

pub(crate) type Color = [f32; 4];

fn rgb(r: u8, g: u8, b: u8) -> Color {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

fn con_alfa(c: Color, a: f32) -> Color {
    [c[0], c[1], c[2], c[3] * a]
}

/// Un lienzo RGBA con transparencia "premultiplicada" (como la quiere la GPU).
pub(crate) struct Lienzo {
    ancho: i32,
    alto: i32,
    pub(crate) pixeles: Vec<u8>,
}

impl Lienzo {
    pub(crate) fn nuevo(ancho: i32, alto: i32) -> Self {
        Lienzo {
            ancho,
            alto,
            pixeles: vec![0; (ancho.max(0) * alto.max(0) * 4) as usize],
        }
    }

    /// Mezcla un color con una cobertura (0..1) en un píxel.
    pub(crate) fn mezclar(&mut self, x: i32, y: i32, color: Color, cobertura: f32) {
        if x < 0 || y < 0 || x >= self.ancho || y >= self.alto || cobertura <= 0.0 {
            return;
        }
        let a = (color[3] * cobertura.min(1.0)).clamp(0.0, 1.0);
        let i = ((y * self.ancho + x) * 4) as usize;
        let p = &mut self.pixeles[i..i + 4];
        for (canal, valor) in [color[0], color[1], color[2]].into_iter().enumerate() {
            let antes = p[canal] as f32 / 255.0;
            p[canal] = ((valor * a + antes * (1.0 - a)) * 255.0).round() as u8;
        }
        let antes = p[3] as f32 / 255.0;
        p[3] = ((a + antes * (1.0 - a)) * 255.0).round() as u8;
    }

    /// Rellena con una forma dada por su "distancia con signo" (negativa dentro).
    fn forma(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Color, distancia: impl Fn(f32, f32) -> f32) {
        for y in y0.max(0)..y1.min(self.alto) {
            for x in x0.max(0)..x1.min(self.ancho) {
                let d = distancia(x as f32 + 0.5, y as f32 + 0.5);
                self.mezclar(x, y, color, (0.5 - d).clamp(0.0, 1.0));
            }
        }
    }

    /// Rectángulo con esquinas redondeadas (radio arriba y abajo por separado).
    #[allow(clippy::too_many_arguments)]
    fn rectangulo(&mut self, x: f32, y: f32, ancho: f32, alto: f32, radio_arriba: f32, radio_abajo: f32, color: Color) {
        let (cx, cy) = (x + ancho / 2.0, y + alto / 2.0);
        let (mx, my) = (ancho / 2.0, alto / 2.0);
        self.forma(x.floor() as i32, y.floor() as i32, (x + ancho).ceil() as i32, (y + alto).ceil() as i32, color, |px, py| {
            let r = if py < cy { radio_arriba } else { radio_abajo };
            let qx = (px - cx).abs() - (mx - r);
            let qy = (py - cy).abs() - (my - r);
            (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - r
        });
    }

    fn circulo(&mut self, cx: f32, cy: f32, radio: f32, color: Color) {
        self.forma(
            (cx - radio - 1.0) as i32,
            (cy - radio - 1.0) as i32,
            (cx + radio + 2.0) as i32,
            (cy + radio + 2.0) as i32,
            color,
            |px, py| (px - cx).hypot(py - cy) - radio,
        );
    }

    /// Línea con grosor y puntas redondeadas.
    fn linea(&mut self, a: (f32, f32), b: (f32, f32), grosor: f32, color: Color) {
        let (minx, maxx) = (a.0.min(b.0) - grosor, a.0.max(b.0) + grosor);
        let (miny, maxy) = (a.1.min(b.1) - grosor, a.1.max(b.1) + grosor);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let largo2 = (dx * dx + dy * dy).max(1e-6);
        self.forma(minx as i32, miny as i32, maxx.ceil() as i32 + 1, maxy.ceil() as i32 + 1, color, |px, py| {
            let t = (((px - a.0) * dx + (py - a.1) * dy) / largo2).clamp(0.0, 1.0);
            (px - (a.0 + t * dx)).hypot(py - (a.1 + t * dy)) - grosor / 2.0
        });
    }

    /// Contorno de un cuadrado.
    fn cuadrado(&mut self, x: f32, y: f32, lado: f32, grosor: f32, radio: f32, color: Color) {
        let (cx, cy, m) = (x + lado / 2.0, y + lado / 2.0, lado / 2.0);
        self.forma((x - 2.0) as i32, (y - 2.0) as i32, (x + lado + 3.0) as i32, (y + lado + 3.0) as i32, color, |px, py| {
            let qx = (px - cx).abs() - (m - radio);
            let qy = (py - cy).abs() - (m - radio);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radio;
            d.abs() - grosor / 2.0
        });
    }

    /// Escribe un texto; si no cabe en `maximo`, lo corta con "…". Devuelve el ancho.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn texto(&mut self, fuente: &fontdue::Font, texto: &str, tamano: f32, x: f32, centro_y: f32, maximo: f32, color: Color) -> f32 {
        let medir = |t: &str| -> f32 {
            let mut ancho = 0.0;
            let mut anterior = None;
            for c in t.chars() {
                if let Some(a) = anterior {
                    ancho += fuente.horizontal_kern(a, c, tamano).unwrap_or(0.0);
                }
                ancho += fuente.metrics(c, tamano).advance_width;
                anterior = Some(c);
            }
            ancho
        };
        let mut cabe: String = texto.to_string();
        if medir(&cabe) > maximo {
            let mut letras: Vec<char> = texto.chars().collect();
            while !letras.is_empty() && medir(&format!("{}…", letras.iter().collect::<String>())) > maximo {
                letras.pop();
            }
            cabe = if letras.is_empty() { String::new() } else { format!("{}…", letras.iter().collect::<String>().trim_end()) };
        }
        let lineas = fuente.horizontal_line_metrics(tamano);
        let (sube, baja) = lineas.map(|l| (l.ascent, l.descent)).unwrap_or((tamano * 0.8, -tamano * 0.2));
        let base = (centro_y + (sube + baja) / 2.0).round();
        let mut cursor = x;
        let mut anterior = None;
        for c in cabe.chars() {
            if let Some(a) = anterior {
                cursor += fuente.horizontal_kern(a, c, tamano).unwrap_or(0.0);
            }
            let (metricas, cobertura) = fuente.rasterize(c, tamano);
            let gx = (cursor + metricas.xmin as f32).round() as i32;
            let gy = (base - metricas.height as f32 - metricas.ymin as f32).round() as i32;
            for fila in 0..metricas.height {
                for columna in 0..metricas.width {
                    let valor = cobertura[fila * metricas.width + columna] as f32 / 255.0;
                    self.mezclar(gx + columna as i32, gy + fila as i32, color, valor);
                }
            }
            cursor += metricas.advance_width;
            anterior = Some(c);
        }
        cursor - x
    }
}

/// Pinta la barra entera: fondo, título y botones.
fn pintar_barra(fuente: Option<&fontdue::Font>, clave: &Clave, alto: i32) -> Vec<u8> {
    let s = clave.escala as f32;
    let mut lienzo = Lienzo::nuevo(clave.ancho * clave.escala, alto * clave.escala);
    let oscuro = clave.tema == Tema::Oscuro;
    // Los mismos colores que la barra de las apps de Kaze (kaze-ui: @kaze_lateral)
    let fondo = if oscuro { rgb(0x16, 0x16, 0x19) } else { rgb(0xee, 0xee, 0xf2) };
    let texto = if oscuro { rgb(0xec, 0xec, 0xf0) } else { rgb(0x1c, 0x1c, 0x21) };
    let texto = if clave.activa { texto } else { con_alfa(texto, 0.5) };
    let peligro = rgb(0xc4, 0x2b, 0x1c);
    let (ancho, alto_f) = (clave.ancho as f32 * s, alto as f32 * s);

    // Fondo, con las esquinas de arriba redondeadas (rectas si está maximizada)
    let radio = if clave.maximizada { 0.0 } else { 8.0 * s };
    lienzo.rectangulo(0.0, 0.0, ancho, alto_f, radio, 0.0, fondo);
    // Una línea finísima abajo, para separar la barra del contenido
    lienzo.rectangulo(0.0, alto_f - s, ancho, s, 0.0, 0.0, con_alfa(texto, 0.06));
    // La ventana activa puede llevar una rayita del color de énfasis arriba
    if clave.activa && clave.opciones.raya_activa {
        let (r, g, b) = clave.acento.rgb(clave.tema);
        let acento = rgb(r, g, b);
        lienzo.rectangulo(radio, 0.0, ancho - 2.0 * radio, 2.0 * s, 0.0, 0.0, con_alfa(acento, 0.9));
    }

    // Botones
    let zonas = zonas_botones(&clave.opciones, clave.ancho, alto);
    let mut titulo_desde = 14.0 * s;
    let mut titulo_hasta = ancho - 14.0 * s;
    match clave.opciones.botones {
        BotonesVentana::Windows => {
            for (parte, zona) in &zonas {
                let (x, y, w, h) = (zona.loc.x as f32 * s, zona.loc.y as f32 * s, zona.size.w as f32 * s, zona.size.h as f32 * s);
                titulo_hasta = titulo_hasta.min(x - 8.0 * s);
                let encima = clave.encima == Some(*parte);
                let pulsada = clave.pulsada == Some(*parte);
                let mut color_icono = texto;
                if encima || pulsada {
                    let relleno = if *parte == Parte::Cerrar {
                        color_icono = rgb(0xff, 0xff, 0xff);
                        if pulsada { con_alfa(peligro, 0.8) } else { peligro }
                    } else {
                        con_alfa(texto, if pulsada { 0.05 } else { 0.09 })
                    };
                    lienzo.rectangulo(x, y, w, h, 6.0 * s, 6.0 * s, relleno);
                }
                let (cx, cy) = ((x + w / 2.0).round(), (y + h / 2.0).round());
                let l = 5.0 * s; // medio lado del icono (10 px)
                let g = s; // 1 px
                match parte {
                    Parte::Minimizar => lienzo.linea((cx - l, cy), (cx + l, cy), g, color_icono),
                    Parte::Maximizar if clave.maximizada => {
                        // "Restaurar": dos cuadrados
                        let lado = 8.0 * s;
                        lienzo.cuadrado(cx - l, cy - l + 2.0 * s, lado, g, 1.5 * s, color_icono);
                        lienzo.linea((cx - l + 2.0 * s, cy - l), (cx + l - 1.0 * s, cy - l), g, color_icono);
                        lienzo.linea((cx + l, cy - l + 1.0 * s), (cx + l, cy + l - 2.0 * s), g, color_icono);
                    }
                    Parte::Maximizar => lienzo.cuadrado(cx - l, cy - l, 2.0 * l, g, 1.5 * s, color_icono),
                    Parte::Cerrar => {
                        lienzo.linea((cx - l, cy - l), (cx + l, cy + l), g, color_icono);
                        lienzo.linea((cx + l, cy - l), (cx - l, cy + l), g, color_icono);
                    }
                    Parte::Titulo => {}
                }
            }
        }
        BotonesVentana::Mac => {
            for (parte, zona) in &zonas {
                let (cx, cy) = (
                    (zona.loc.x as f32 + zona.size.w as f32 / 2.0) * s,
                    (zona.loc.y as f32 + zona.size.h as f32 / 2.0) * s,
                );
                titulo_desde = titulo_desde.max(cx + 18.0 * s);
                let color = if !clave.activa && clave.encima.is_none() {
                    con_alfa(texto, 0.35)
                } else {
                    match parte {
                        Parte::Cerrar => rgb(0xff, 0x5f, 0x57),
                        Parte::Minimizar => rgb(0xfe, 0xbc, 0x2e),
                        _ => rgb(0x28, 0xc8, 0x40),
                    }
                };
                let color = if clave.pulsada == Some(*parte) { con_alfa(color, 0.7) } else { color };
                lienzo.circulo(cx, cy, 6.0 * s, color);
                // Al pasar por encima de cualquiera, los tres enseñan su símbolo
                if clave.encima.is_some_and(|p| p != Parte::Titulo) {
                    let icono = [0.0, 0.0, 0.0, 0.55];
                    let l = 2.8 * s;
                    match parte {
                        Parte::Cerrar => {
                            lienzo.linea((cx - l, cy - l), (cx + l, cy + l), 1.2 * s, icono);
                            lienzo.linea((cx + l, cy - l), (cx - l, cy + l), 1.2 * s, icono);
                        }
                        Parte::Minimizar => lienzo.linea((cx - l, cy), (cx + l, cy), 1.2 * s, icono),
                        _ => {
                            lienzo.linea((cx - l, cy), (cx + l, cy), 1.2 * s, icono);
                            lienzo.linea((cx, cy - l), (cx, cy + l), 1.2 * s, icono);
                        }
                    }
                }
            }
        }
    }

    // El título
    if let Some(fuente) = fuente
        && titulo_hasta > titulo_desde
    {
        let tamano = 13.0 * s;
        let maximo = titulo_hasta - titulo_desde;
        let centro_y = alto_f / 2.0;
        let x = if clave.opciones.titulo_centrado {
            // Centrado en la barra (o lo más centrado que dejen los botones)
            let mut prueba = Lienzo::nuevo(0, 0);
            let ancho_texto = prueba.texto(fuente, &clave.titulo, tamano, 0.0, 0.0, maximo, texto);
            ((ancho - ancho_texto) / 2.0).clamp(titulo_desde, (titulo_hasta - ancho_texto).max(titulo_desde))
        } else {
            titulo_desde
        };
        lienzo.texto(fuente, &clave.titulo, tamano, x, centro_y, titulo_hasta - x, texto);
    }
    lienzo.pixeles
}

// ───────────── La sombra (en la GPU) ─────────────

/// Sombra suave alrededor de un rectángulo redondeado: más oscura cerca del borde y
/// desvaneciéndose hacia fuera. Por dentro no pinta nada (la ventana va encima).
const SHADER_SOMBRA: &str = r#"
precision mediump float;
uniform float alpha;
uniform vec2 size;
varying vec2 v_coords;
uniform float margen;
uniform float radio;
uniform float fuerza;

void main() {
    vec2 p = v_coords * size;
    vec2 mitad = size * 0.5;
    // La ventana: el rectángulo sin el margen (un poco más abajo, como si la luz
    // viniera de arriba)
    vec2 q = abs(p - mitad - vec2(0.0, margen * 0.18)) - (mitad - vec2(margen) - vec2(radio));
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radio;
    float fuera = clamp(d / (margen * 0.9), 0.0, 1.0);
    float sombra = (1.0 - fuera);
    sombra = sombra * sombra * sombra;
    // Por dentro, nada
    sombra *= smoothstep(-1.0, 1.0, d);
    gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0) * sombra * fuerza * alpha;
}
"#;

fn compilar_sombra(renderer: &mut GlesRenderer) -> Option<GlesPixelProgram> {
    renderer
        .compile_custom_pixel_shader(
            SHADER_SOMBRA,
            &[
                UniformName::new("margen", UniformType::_1f),
                UniformName::new("radio", UniformType::_1f),
                UniformName::new("fuerza", UniformType::_1f),
            ],
        )
        .map_err(|error| eprintln!("Kaze: no se pudo compilar el shader de sombras: {error:?}"))
        .ok()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn botones_windows_a_la_derecha() {
        let opciones = Ventanas::default();
        let tamano = Size::from((800, 40));
        assert_eq!(parte_en(&opciones, tamano, 790.0, 20.0), Parte::Cerrar);
        assert_eq!(parte_en(&opciones, tamano, 740.0, 20.0), Parte::Maximizar);
        assert_eq!(parte_en(&opciones, tamano, 700.0, 20.0), Parte::Minimizar);
        assert_eq!(parte_en(&opciones, tamano, 300.0, 20.0), Parte::Titulo);
    }

    #[test]
    fn la_esquina_de_la_pantalla_cierra() {
        let opciones = Ventanas::default();
        // Una ventana maximizada en 1920 px: el último píxel de arriba a la derecha
        assert_eq!(parte_en(&opciones, Size::from((1920, 40)), 1919.0, 0.0), Parte::Cerrar);
        assert_eq!(parte_en(&opciones, Size::from((1920, 40)), 1919.9, 39.0), Parte::Cerrar);
        // El borde de arriba, encima de los otros botones, también vale
        assert_eq!(parte_en(&opciones, Size::from((1920, 40)), 1850.0, 0.0), Parte::Maximizar);
        assert_eq!(parte_en(&opciones, Size::from((1920, 40)), 1800.0, 0.0), Parte::Minimizar);
        assert_eq!(parte_en(&opciones, Size::from((1920, 40)), 900.0, 0.0), Parte::Titulo);
        let mac = Ventanas { botones: BotonesVentana::Mac, ..Ventanas::default() };
        assert_eq!(parte_en(&mac, Size::from((1920, 40)), 0.0, 0.0), Parte::Cerrar);
    }

    #[test]
    fn botones_mac_a_la_izquierda() {
        let opciones = Ventanas {
            botones: BotonesVentana::Mac,
            ..Ventanas::default()
        };
        let tamano = Size::from((800, 40));
        assert_eq!(parte_en(&opciones, tamano, 18.0, 20.0), Parte::Cerrar);
        assert_eq!(parte_en(&opciones, tamano, 38.0, 20.0), Parte::Minimizar);
        assert_eq!(parte_en(&opciones, tamano, 58.0, 20.0), Parte::Maximizar);
        assert_eq!(parte_en(&opciones, tamano, 790.0, 20.0), Parte::Titulo);
    }

    #[test]
    fn la_barra_se_pinta_del_tamano_justo() {
        let clave = Clave {
            ancho: 300,
            escala: 2,
            titulo: "Una ventana con un título muy largo que no cabe".into(),
            activa: true,
            maximizada: false,
            encima: Some(Parte::Cerrar),
            pulsada: None,
            opciones: Ventanas::default(),
            tema: Tema::Oscuro,
            acento: Acento::Azul,
        };
        let pixeles = pintar_barra(cargar_fuente().as_ref(), &clave, 40);
        assert_eq!(pixeles.len(), (300 * 2 * 40 * 2 * 4) as usize);
        // La esquina de arriba a la izquierda es transparente (redondeada)…
        assert_eq!(pixeles[3], 0);
        // …y el centro de la barra no
        let centro = ((40 * 300 * 2 + 300) * 4 + 3) as usize;
        assert_eq!(pixeles[centro], 255);
    }
}
