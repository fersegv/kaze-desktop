//! Atajos de teclado del sistema (los de Windows) y el selector de ventanas (Alt+Tab).
//!
//! Ojo: Ctrl+C, Ctrl+V, Ctrl+Tab, Ctrl+Z… NO son del sistema: los gestiona cada
//! app. Kaze se los pasa tal cual. Aquí solo están los que son del escritorio.
//!
//! En modo desarrollo (Kaze dentro de una ventana de KDE), KDE se queda con
//! Alt+Tab, Alt+F4 y las combinaciones con la tecla Windows antes de que lleguen
//! a Kaze. Por eso, en ese modo, Ctrl+Alt hace de tecla Windows:
//!
//! | Acción                     | Sesión real          | En ventana (desarrollo) |
//! |----------------------------|----------------------|-------------------------|
//! | Menú inicio                | Windows (sola)       | Ctrl+Alt+Espacio        |
//! | Cambiar de ventana         | Alt+Tab (+Mayús)     | Ctrl+Alt+Tab (+Mayús)   |
//! | Cerrar ventana             | Alt+F4 · Win+Q       | Ctrl+Alt+Q              |
//! | Abrir terminal             | Win+Intro            | Ctrl+Alt+Intro          |
//! | Explorador de archivos     | Win+E                | Ctrl+Alt+E              |
//! | Mostrar escritorio         | Win+D                | Ctrl+Alt+D              |
//! | Maximizar / restaurar      | Win+↑ / Win+↓        | Ctrl+Alt+↑ / ↓          |
//! | Minimizar (ventana normal) | Win+↓                | Ctrl+Alt+↓              |
//! | Media pantalla izq. / der. | Win+← / Win+→        | Ctrl+Alt+← / →          |
//! | Bloquear la pantalla       | Win+L                | Ctrl+Alt+L              |
//! | Centro de notificaciones   | Win+N                | Ctrl+Alt+N              |
//! | Captura: pantalla entera   | Impr Pant            | Impr Pant               |
//! | Captura: ventana activa    | Alt+Impr Pant        | Alt+Impr Pant           |
//! | Captura: recortar          | Win+Mayús+S          | Ctrl+Alt+Mayús+S        |

use smithay::{
    backend::{
        input::KeyState,
        renderer::{
            element::{AsRenderElements, Kind, surface::WaylandSurfaceRenderElement, utils::RescaleRenderElement},
            gles::{GlesPixelProgram, GlesRenderer, Uniform, UniformName, UniformType, UniformValue, element::PixelShaderElement},
        },
    },
    desktop::Window,
    input::keyboard::{FilterResult, Keysym, KeysymHandle, ModifiersState},
    utils::{Logical, Point, Rectangle, SERIAL_COUNTER, Size},
};

use crate::{Kaze, render::KazeElemento, ventana::Ventana};

/// Lo que puede hacer un atajo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Accion {
    AlternarMenu,
    /// Windows+A: el centro de control (wifi, sonido…)
    AlternarCentro,
    CambiarVentana { hacia_atras: bool },
    CancelarSelector,
    CerrarVentana,
    AbrirTerminal,
    AbrirArchivos,
    MostrarEscritorio,
    Maximizar,
    Restaurar,
    MitadIzquierda,
    MitadDerecha,
    /// Ctrl+Alt+F1…F12 (sesión real): cambiar a otra terminal
    CambiarTerminal(i32),
    /// Ctrl+Alt+Retroceso: salir de Kaze (por si algo se queda colgado)
    Salir,
    /// Windows+L: bloquear la pantalla
    Bloquear,
    /// Windows+N: el centro de notificaciones
    AlternarAvisos,
    /// Impr Pant y compañía: captura de pantalla
    Capturar(kaze_ipc::ModoCaptura),
}

/// El selector de Alt+Tab mientras está abierto.
pub struct Selector {
    /// Ventanas en orden: la de arriba primero
    pub ventanas: Vec<Window>,
    /// La que está elegida ahora mismo
    pub elegida: usize,
}

/// Estado de los atajos que Kaze necesita recordar.
#[derive(Default)]
pub struct Atajos {
    pub selector: Option<Selector>,
    /// Se ha soltado Alt: hay que confirmar el selector al acabar de procesar la tecla
    confirmar_pendiente: bool,
    /// La tecla Windows está pulsada y no se ha pulsado nada más con ella
    windows_sola: bool,
    /// Se ha soltado la tecla Windows "sola": hay que abrir/cerrar el menú
    menu_pendiente: bool,
    /// Ventanas escondidas con "Mostrar escritorio" y dónde estaban
    escondidas: Vec<(Window, Point<i32, Logical>)>,
    /// Tamaño y posición de las ventanas antes de maximizarlas o pegarlas a un lado
    pub antes: Vec<(Window, Rectangle<i32, Logical>)>,
    /// Shader de rectángulos con esquinas redondeadas (se compila una vez)
    pub forma_redondeada: Option<GlesPixelProgram>,
}

impl Kaze {
    /// Decide qué hacer con cada tecla: ¿es un atajo de Kaze o es para la app?
    pub fn filtrar_tecla(
        &mut self,
        mods: &ModifiersState,
        tecla: KeysymHandle<'_>,
        estado_tecla: KeyState,
        modo_ventana: bool,
    ) -> FilterResult<Accion> {
        // La tecla "sin modificar" (Tab y no ISO_Left_Tab, 'e' y no 'E'…)
        let sym = tecla.raw_latin_sym_or_raw_current_sym().unwrap_or(tecla.modified_sym());

        let es_tecla_windows = sym == Keysym::Super_L || sym == Keysym::Super_R;

        if estado_tecla == KeyState::Released {
            // Al soltar Alt con el selector abierto, se elige la ventana marcada
            if self.atajos.selector.is_some() && !mods.alt {
                self.atajos.confirmar_pendiente = true;
            }
            // Tecla Windows pulsada y soltada sin nada más: menú inicio (como en Windows)
            if es_tecla_windows && std::mem::take(&mut self.atajos.windows_sola) {
                self.atajos.menu_pendiente = true;
            }
            return FilterResult::Forward;
        }

        // Si se pulsa otra tecla con Windows, ya no es "Windows sola" (es un atajo)
        self.atajos.windows_sola = es_tecla_windows;

        let tecla_windows = mods.logo || (modo_ventana && mods.ctrl && mods.alt);

        // Ctrl+Alt+F1…F12: cambiar de terminal (solo en la sesión real)
        let modificada = tecla.modified_sym().raw();
        let primera_terminal = Keysym::XF86_Switch_VT_1.raw();
        let terminal = if (primera_terminal..=Keysym::XF86_Switch_VT_12.raw()).contains(&modificada) {
            Some((modificada - primera_terminal + 1) as i32)
        } else if mods.ctrl && mods.alt && (Keysym::F1.raw()..=Keysym::F12.raw()).contains(&sym.raw()) {
            Some((sym.raw() - Keysym::F1.raw() + 1) as i32)
        } else {
            None
        };

        let accion = if let Some(numero) = terminal.filter(|_| !modo_ventana) {
            Some(Accion::CambiarTerminal(numero))
        } else if sym == Keysym::BackSpace && mods.ctrl && mods.alt {
            Some(Accion::Salir)
        } else if self.bloqueo.activo {
            // Con la pantalla bloqueada no hay más atajos: todo va a la contraseña
            None
        } else if sym == Keysym::Print || sym == Keysym::Sys_Req {
            Some(Accion::Capturar(if mods.alt {
                kaze_ipc::ModoCaptura::Ventana
            } else {
                kaze_ipc::ModoCaptura::Pantalla
            }))
        } else if sym == Keysym::space && modo_ventana && mods.ctrl && mods.alt {
            // En desarrollo, KDE se queda la tecla Windows: Ctrl+Alt+Espacio abre el menú
            Some(Accion::AlternarMenu)
        } else if sym == Keysym::Tab && mods.alt {
            Some(Accion::CambiarVentana { hacia_atras: mods.shift })
        } else if sym == Keysym::Escape && self.atajos.selector.is_some() {
            Some(Accion::CancelarSelector)
        } else if sym == Keysym::F4 && mods.alt && !mods.ctrl {
            Some(Accion::CerrarVentana)
        } else if !tecla_windows {
            None
        } else if sym == Keysym::q {
            Some(Accion::CerrarVentana)
        } else if sym == Keysym::Return || sym == Keysym::KP_Enter {
            Some(Accion::AbrirTerminal)
        } else if sym == Keysym::e {
            Some(Accion::AbrirArchivos)
        } else if sym == Keysym::a {
            Some(Accion::AlternarCentro)
        } else if sym == Keysym::l {
            Some(Accion::Bloquear)
        } else if sym == Keysym::n {
            Some(Accion::AlternarAvisos)
        } else if sym == Keysym::s && mods.shift {
            Some(Accion::Capturar(kaze_ipc::ModoCaptura::Recorte))
        } else if sym == Keysym::d {
            Some(Accion::MostrarEscritorio)
        } else if sym == Keysym::Up {
            Some(Accion::Maximizar)
        } else if sym == Keysym::Down {
            Some(Accion::Restaurar)
        } else if sym == Keysym::Left {
            Some(Accion::MitadIzquierda)
        } else if sym == Keysym::Right {
            Some(Accion::MitadDerecha)
        } else {
            None
        };

        match accion {
            Some(accion) => FilterResult::Intercept(accion),
            None => FilterResult::Forward,
        }
    }

    /// Hace lo que toque después de procesar una tecla.
    pub fn despues_de_tecla(&mut self, accion: Option<Accion>) {
        if let Some(accion) = accion {
            self.ejecutar(accion);
        }
        if std::mem::take(&mut self.atajos.menu_pendiente) {
            self.ejecutar(Accion::AlternarMenu);
        }
        if std::mem::take(&mut self.atajos.confirmar_pendiente)
            && let Some(selector) = self.atajos.selector.take()
                && let Some(ventana) = selector.ventanas.get(selector.elegida).cloned() {
                    self.enfocar(&ventana);
                }
    }

    fn ejecutar(&mut self, accion: Accion) {
        match accion {
            Accion::AlternarMenu => self.enviar_evento(&kaze_ipc::Evento::AlternarMenu),
            Accion::AlternarCentro => self.enviar_evento(&kaze_ipc::Evento::AlternarCentro),
            Accion::CambiarTerminal(numero) => crate::sesion::cambiar_terminal(self, numero),
            Accion::Salir => self.loop_signal.stop(),
            Accion::CambiarVentana { hacia_atras } => self.mover_selector(hacia_atras),
            Accion::CancelarSelector => self.atajos.selector = None,
            Accion::CerrarVentana => {
                if let Some(ventana) = self.ventana_activa() {
                    // Pedimos a la app que se cierre (puede preguntar "¿guardar cambios?")
                    ventana.cerrar();
                }
            }
            Accion::AbrirTerminal => lanzar(&[&["foot"], &["konsole"]], "konsole", &self.socket_name),
            Accion::AbrirArchivos => {
                // Kaze Archivos (junto al compositor, donde lo deja cargo build); si no, el del sistema
                let archivos = std::env::current_exe()
                    .ok()
                    .and_then(|r| r.parent().map(|c| c.join("kaze-archivos")))
                    .filter(|r| r.is_file())
                    .map(|r| r.to_string_lossy().to_string())
                    .unwrap_or_else(|| "kaze-archivos".into());
                lanzar(&[&[archivos.as_str()], &["dolphin"], &["nautilus"]], "dolphin", &self.socket_name)
            }
            Accion::MostrarEscritorio => self.mostrar_escritorio(),
            Accion::Maximizar => self.colocar(Colocacion::Maximizada),
            Accion::Restaurar => self.restaurar(),
            Accion::MitadIzquierda => self.colocar(Colocacion::Izquierda),
            Accion::MitadDerecha => self.colocar(Colocacion::Derecha),
            Accion::Bloquear => self.bloquear(),
            Accion::AlternarAvisos => self.enviar_evento(&kaze_ipc::Evento::AlternarAvisos),
            Accion::Capturar(modo) => self.capturar(modo),
        }
    }

    /// La ventana que tiene el foco del teclado ahora mismo.
    pub fn ventana_activa(&self) -> Option<Window> {
        let foco = self.seat.get_keyboard()?.current_focus()?;
        self.space.elements().find(|v| v.foco().as_ref() == Some(&foco)).cloned()
    }

    /// Sube una ventana arriba del todo y le da el teclado.
    pub fn enfocar(&mut self, ventana: &Window) {
        self.space.raise_element(ventana, true);
        // Con la pantalla bloqueada, el teclado no se mueve de la contraseña
        if self.bloqueo.activo {
            return;
        }
        // En X11, además, al frente también para su servidor X
        if let (Some(xwm), Some(x11)) = (self.xwm.as_mut(), ventana.x11_surface())
            && let Err(error) = xwm.raise_window(x11)
        {
            eprintln!("Kaze: no se pudo subir la ventana X11: {error}");
        }
        // Los menús sueltos de X11 siguen por encima
        self.subir_sueltas();
        if let (Some(teclado), Some(foco)) = (self.seat.get_keyboard(), ventana.foco()) {
            teclado.set_focus(self, Some(foco), SERIAL_COUNTER.next_serial());
        }
        self.space.elements().for_each(|v| v.enviar_pendiente());
    }

    fn mover_selector(&mut self, hacia_atras: bool) {
        let selector = self.atajos.selector.get_or_insert_with(|| Selector {
            ventanas: self.space.elements().rev().filter(|v| !v.es_suelta()).cloned().collect(),
            elegida: 0,
        });
        let total = selector.ventanas.len();
        if total == 0 {
            self.atajos.selector = None;
            return;
        }
        selector.elegida = if hacia_atras {
            (selector.elegida + total - 1) % total
        } else {
            (selector.elegida + 1) % total
        };
    }

    fn mostrar_escritorio(&mut self) {
        if self.atajos.escondidas.is_empty() {
            let ventanas: Vec<Window> = self.space.elements().cloned().collect();
            for ventana in ventanas {
                if let Some(posicion) = self.space.element_location(&ventana) {
                    self.space.unmap_elem(&ventana);
                    self.atajos.escondidas.push((ventana, posicion));
                }
            }
        } else {
            // Volvemos a mostrarlas en el mismo orden en que estaban
            for (ventana, posicion) in std::mem::take(&mut self.atajos.escondidas) {
                self.space.map_element(ventana, posicion, false);
            }
            if let Some(ventana) = self.space.elements().last().cloned() {
                self.enfocar(&ventana);
            }
        }
    }

    /// Zona útil de la pantalla.
    fn zona_pantalla(&self) -> Option<Rectangle<i32, Logical>> {
        let salida = self.space.outputs().next()?;
        let pantalla = self.space.output_geometry(salida)?;
        // Sin contar lo que ocupan las barras (la barra de tareas, por ejemplo)
        let mut libre = smithay::desktop::layer_map_for_output(salida).non_exclusive_zone();
        libre.loc += pantalla.loc;
        Some(libre)
    }

    fn colocar(&mut self, colocacion: Colocacion) {
        if let Some(ventana) = self.ventana_activa() {
            self.colocar_ventana(&ventana, colocacion);
        }
    }

    /// El rectángulo de pantalla que corresponde a cada colocación.
    pub fn zona_de(&self, colocacion: Colocacion) -> Option<Rectangle<i32, Logical>> {
        let pantalla = self.zona_pantalla()?;
        let mitad = pantalla.size.w / 2;
        Some(match colocacion {
            Colocacion::Maximizada => pantalla,
            Colocacion::Izquierda => Rectangle::new(pantalla.loc, Size::from((mitad, pantalla.size.h))),
            Colocacion::Derecha => Rectangle::new(
                pantalla.loc + Point::from((mitad, 0)),
                Size::from((pantalla.size.w - mitad, pantalla.size.h)),
            ),
        })
    }

    /// Maximiza una ventana o la pega a media pantalla.
    pub fn colocar_ventana(&mut self, ventana: &Window, colocacion: Colocacion) {
        let Some(destino) = self.zona_de(colocacion) else { return };
        // Si Kaze le pone barra de título, la barra también tiene que caber
        let destino = self.zona_contenido(ventana, destino);
        if ventana.es_suelta() {
            return;
        }

        // Recordamos cómo estaba, para poder restaurarla
        if !self.atajos.antes.iter().any(|(v, _)| v == ventana)
            && let Some(posicion) = self.space.element_location(ventana)
        {
            let tamano = ventana.geometry().size;
            self.atajos.antes.push((ventana.clone(), Rectangle::new(posicion, tamano)));
        }

        ventana.pedir_zona(destino, colocacion == Colocacion::Maximizada);
        self.space.map_element(ventana.clone(), destino.loc, true);
    }

    fn restaurar(&mut self) {
        let Some(ventana) = self.ventana_activa() else { return };
        if !self.restaurar_ventana(&ventana) {
            // Como en Windows: Win+↓ sobre una ventana normal la minimiza
            self.minimizar(&ventana);
        }
    }

    /// Devuelve una ventana maximizada o encajada a como estaba. false si no lo estaba.
    pub fn restaurar_ventana(&mut self, ventana: &Window) -> bool {
        let Some(indice) = self.atajos.antes.iter().position(|(v, _)| v == ventana) else {
            return false;
        };
        let ventana = ventana.clone();
        let (_, antes) = self.atajos.antes.remove(indice);
        ventana.pedir_zona(antes, false);
        self.space.map_element(ventana, antes.loc, true);
        true
    }

    /// Prepara el shader de formas redondeadas (solo la primera vez).
    pub fn asegurar_forma(&mut self, renderer: &mut GlesRenderer) -> Option<GlesPixelProgram> {
        if self.atajos.forma_redondeada.is_none() {
            self.atajos.forma_redondeada = compilar_forma_redondeada(renderer);
        }
        self.atajos.forma_redondeada.clone()
    }

    /// Dibuja el selector de Alt+Tab: un panel con miniaturas de todas las ventanas.
    /// Devuelve los elementos de delante hacia atrás.
    pub fn dibujar_selector(&mut self, renderer: &mut GlesRenderer, escala: f64) -> Vec<KazeElemento> {
        let mut elementos = Vec::new();
        if self.atajos.selector.is_none() {
            return elementos;
        }
        let Some(forma) = self.asegurar_forma(renderer) else {
            return elementos;
        };
        let Some(selector) = &self.atajos.selector else {
            return elementos;
        };
        let Some(pantalla) = self.zona_pantalla() else {
            return elementos;
        };

        const HUECO_ANCHO: i32 = 240;
        const HUECO_ALTO: i32 = 160;
        const SEPARACION: i32 = 20;
        const MARGEN: i32 = 28;

        let total = selector.ventanas.len() as i32;
        let ancho_panel = total * HUECO_ANCHO + (total - 1).max(0) * SEPARACION + 2 * MARGEN;
        let alto_panel = HUECO_ALTO + 2 * MARGEN;
        let panel = Rectangle::new(
            pantalla.loc
                + Point::from(((pantalla.size.w - ancho_panel) / 2, (pantalla.size.h - alto_panel) / 2)),
            Size::from((ancho_panel, alto_panel)),
        );

        let mut marco = None;
        for (i, ventana) in selector.ventanas.iter().enumerate() {
            let hueco = panel.loc
                + Point::from((MARGEN + i as i32 * (HUECO_ANCHO + SEPARACION), MARGEN));
            let geometria = ventana.geometry();
            if geometria.size.is_empty() {
                continue;
            }
            // Miniatura: la ventana real, encogida para caber en su hueco
            let reduccion = (HUECO_ANCHO as f64 / geometria.size.w as f64)
                .min(HUECO_ALTO as f64 / geometria.size.h as f64)
                .min(1.0);
            let ancho = (geometria.size.w as f64 * reduccion) as i32;
            let alto = (geometria.size.h as f64 * reduccion) as i32;
            let esquina = hueco + Point::from(((HUECO_ANCHO - ancho) / 2, (HUECO_ALTO - alto) / 2));

            let donde_pintar = (esquina - geometria.loc).to_physical_precise_round(escala);
            let origen = esquina.to_physical_precise_round(escala);
            let superficies: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                ventana.render_elements(renderer, donde_pintar, escala.into(), 1.0);
            elementos.extend(superficies.into_iter().map(|superficie| {
                KazeElemento::Ventana(RescaleRenderElement::from_element(superficie, origen, reduccion))
            }));

            if i == selector.elegida {
                marco = Some(Rectangle::new(
                    hueco - Point::from((10, 10)),
                    Size::from((HUECO_ANCHO + 20, HUECO_ALTO + 20)),
                ));
            }
        }

        // Detrás de las miniaturas: el marco de la elegida y, al fondo, el panel
        // Colores ya multiplicados por la opacidad, según el modo claro u oscuro
        let (color_marco, color_panel) = match self.tema {
            kaze_ipc::Tema::Oscuro => ([0.14, 0.14, 0.14, 0.14], [0.07, 0.07, 0.08, 0.88]),
            kaze_ipc::Tema::Claro => ([0.0, 0.0, 0.0, 0.10], [0.85, 0.85, 0.87, 0.90]),
        };
        if let Some(marco) = marco {
            elementos.push(KazeElemento::Forma(rectangulo_redondeado(&forma, marco, color_marco, 12.0)));
        }
        elementos.push(KazeElemento::Forma(rectangulo_redondeado(&forma, panel, color_panel, 20.0)));
        elementos
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Colocacion {
    Maximizada,
    Izquierda,
    Derecha,
}

/// Abre un programa. Prueba varias opciones en orden; si estamos dentro de la
/// "caja" de desarrollo y no existe, lo lanza desde el sistema principal.
fn lanzar(opciones: &[&[&str]], del_sistema: &str, socket: &std::ffi::OsStr) {
    for opcion in opciones {
        if std::process::Command::new(opcion[0]).args(&opcion[1..]).spawn().is_ok() {
            return;
        }
    }
    let _ = std::process::Command::new("flatpak-spawn")
        .arg("--host")
        .arg(format!("--env=WAYLAND_DISPLAY={}", socket.to_string_lossy()))
        .arg(del_sistema)
        .spawn();
}

/// Shader (programa de la GPU) que pinta rectángulos con esquinas redondeadas
/// y bordes suavizados.
const SHADER_FORMA_REDONDEADA: &str = r#"
precision mediump float;
uniform float alpha;
uniform vec2 size;
varying vec2 v_coords;
uniform vec4 color;
uniform float radio;

void main() {
    vec2 p = v_coords * size;
    vec2 mitad = size * 0.5;
    vec2 q = abs(p - mitad) - (mitad - vec2(radio));
    float distancia = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radio;
    float cobertura = clamp(0.5 - distancia, 0.0, 1.0);
    gl_FragColor = color * cobertura * alpha;
}
"#;

pub fn compilar_forma_redondeada(renderer: &mut GlesRenderer) -> Option<GlesPixelProgram> {
    renderer
        .compile_custom_pixel_shader(
            SHADER_FORMA_REDONDEADA,
            &[
                UniformName::new("color", UniformType::_4f),
                UniformName::new("radio", UniformType::_1f),
            ],
        )
        .map_err(|error| eprintln!("Kaze: no se pudo compilar el shader de formas: {error:?}"))
        .ok()
}

/// Un rectángulo redondeado. `color` es [r, g, b, opacidad].
pub fn rectangulo_redondeado(
    forma: &GlesPixelProgram,
    zona: Rectangle<i32, Logical>,
    color: [f32; 4],
    radio: f32,
) -> PixelShaderElement {
    let [r, g, b, a] = color;
    PixelShaderElement::new(
        forma.clone(),
        zona,
        None,
        1.0,
        vec![
            // Colores "premultiplicados": así es como la GPU mezcla transparencias
            Uniform::new("color", UniformValue::_4f(r * a, g * a, b * a, a)),
            Uniform::new("radio", UniformValue::_1f(radio)),
        ],
        Kind::Unspecified,
    )
}
