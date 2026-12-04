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
            element::Kind,
            gles::{GlesPixelProgram, GlesRenderer, Uniform, UniformName, UniformType, UniformValue, element::PixelShaderElement},
        },
    },
    desktop::Window,
    input::keyboard::{FilterResult, Keysym, KeysymHandle, ModifiersState},
    utils::{Logical, Point, Rectangle, SERIAL_COUNTER, Size},
};

use crate::{Kaze, ventana::Ventana};

/// Lo que puede hacer un atajo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Accion {
    AlternarMenu,
    /// Windows+A: el centro de control (wifi, sonido…)
    AlternarCentro,
    CambiarVentana { hacia_atras: bool },
    CancelarSelector,
    ConfirmarSelector,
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
    /// Windows+P: qué hacer con varias pantallas (ampliar, duplicar, solo una)
    ElegirPantallas,
    /// Impr Pant y compañía: captura de pantalla
    Capturar(kaze_ipc::ModoCaptura),
    /// Windows+Alt+R: grabar la pantalla (o parar)
    Grabar,
}

/// Estado de los atajos que Kaze necesita recordar.
#[derive(Default)]
pub struct Atajos {
    pub selector: Option<crate::selector::Selector>,
    /// Hay un clic a medias que se quedó el selector (su "soltar" tampoco va a las apps)
    pub clic_del_selector: bool,
    /// Se ha soltado Alt: hay que confirmar el selector al acabar de procesar la tecla
    confirmar_pendiente: bool,
    /// La tecla Windows está pulsada y no se ha pulsado nada más con ella
    windows_sola: bool,
    /// Se ha soltado la tecla Windows "sola": hay que abrir/cerrar el menú
    menu_pendiente: bool,
    /// Ventanas que se minimizaron con "Mostrar escritorio" (para devolverlas)
    escondidas: Vec<Window>,
    /// Tamaño y posición de las ventanas antes de maximizarlas o pegarlas a un lado
    pub antes: Vec<(Window, Rectangle<i32, Logical>)>,
    /// Cómo está encajada cada una (maximizada, a un lado) y en qué zona se quedó su
    /// contenido: si la zona cambia (le llega su barra de título, cambia el tamaño
    /// de la barra de tareas…), se recoloca
    encajes: Vec<(Window, Colocacion, Rectangle<i32, Logical>)>,
    /// Clic a medias en la esquina de cerrar de una ventana maximizada
    pub esquina: Option<Window>,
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
        } else if self.atajos.selector.is_some() && mods.alt {
            // Con el selector abierto: flechas para moverse, Intro para elegir
            if sym == Keysym::Escape {
                Some(Accion::CancelarSelector)
            } else if sym == Keysym::Right || sym == Keysym::Down {
                Some(Accion::CambiarVentana { hacia_atras: false })
            } else if sym == Keysym::Left || sym == Keysym::Up {
                Some(Accion::CambiarVentana { hacia_atras: true })
            } else if sym == Keysym::Return || sym == Keysym::KP_Enter || sym == Keysym::space {
                Some(Accion::ConfirmarSelector)
            } else {
                None
            }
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
        } else if sym == Keysym::p {
            Some(Accion::ElegirPantallas)
        } else if sym == Keysym::r && mods.alt {
            Some(Accion::Grabar)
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
        if std::mem::take(&mut self.atajos.confirmar_pendiente) {
            self.confirmar_selector();
        }
    }

    fn ejecutar(&mut self, accion: Accion) {
        match accion {
            Accion::AlternarMenu => self.enviar_evento(&kaze_ipc::Evento::AlternarMenu),
            Accion::AlternarCentro => self.enviar_evento(&kaze_ipc::Evento::AlternarCentro),
            Accion::CambiarTerminal(numero) => crate::sesion::cambiar_terminal(self, numero),
            Accion::Salir => self.loop_signal.stop(),
            Accion::CambiarVentana { hacia_atras } => self.mover_selector(hacia_atras),
            Accion::CancelarSelector => self.cancelar_selector(),
            Accion::ConfirmarSelector => self.confirmar_selector(),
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
            Accion::ElegirPantallas => self.enviar_evento(&kaze_ipc::Evento::ElegirPantallas),
            Accion::Capturar(modo) => self.capturar(modo),
            Accion::Grabar => self.grabar(),
        }
    }

    /// La ventana que tiene el foco del teclado ahora mismo.
    pub fn ventana_activa(&self) -> Option<Window> {
        let foco = self.seat.get_keyboard()?.current_focus()?;
        self.space.elements().find(|v| v.foco().as_ref() == Some(&foco)).cloned()
    }

    /// Sube una ventana arriba del todo y le da el teclado.
    pub fn enfocar(&mut self, ventana: &Window) {
        if let Some(x11) = ventana.x11_surface() {
            crate::espia::nota(format_args!("Kaze enfoca «{}»", x11.class()));
        }
        // Sus diálogos van siempre por encima; y si hay uno que contestar antes
        // de seguir, el teclado es para él
        let hijas = self.hijas_de(ventana);
        let destino = self.dialogo_de(ventana).unwrap_or_else(|| ventana.clone());
        self.space.raise_element(ventana, true);
        for hija in &hijas {
            self.space.raise_element(hija, hija == &destino);
        }
        // Con la pantalla bloqueada, el teclado no se mueve de la contraseña
        if self.bloqueo.activo {
            return;
        }
        // En X11, además, al frente también para su servidor X
        for subida in std::iter::once(ventana).chain(&hijas) {
            if let (Some(xwm), Some(x11)) = (self.xwm.as_mut(), subida.x11_surface())
                && let Err(error) = xwm.raise_window(x11)
            {
                eprintln!("Kaze: no se pudo subir la ventana X11: {error}");
            }
        }
        // Los menús sueltos de X11 siguen por encima
        self.subir_sueltas(true);
        if let (Some(teclado), Some(foco)) = (self.seat.get_keyboard(), destino.foco()) {
            teclado.set_focus(self, Some(foco), SERIAL_COUNTER.next_serial());
        }
        self.space.elements().for_each(|v| v.enviar_pendiente());
    }

    /// Win+D: minimiza todo para ver el escritorio; otra vez, lo devuelve.
    pub fn mostrar_escritorio(&mut self) {
        if !self.devolver_escondidas() {
            self.esconder_todas();
        }
    }

    /// Lo mismo, pero diciendo qué se quiere (lo pide la shell, por ejemplo para
    /// colocar los widgets): ver el escritorio o dejar las ventanas como estaban.
    pub fn ver_escritorio(&mut self, ver: bool) {
        if ver {
            if self.atajos.escondidas.is_empty() {
                self.esconder_todas();
            }
        } else {
            self.devolver_escondidas();
        }
    }

    /// Devuelve las ventanas apartadas para ver el escritorio. `false` si no había.
    fn devolver_escondidas(&mut self) -> bool {
        let escondidas = std::mem::take(&mut self.atajos.escondidas);
        let por_volver: Vec<Window> = escondidas
            .into_iter()
            .filter(|v| self.ipc.minimizadas.iter().any(|(m, _)| m == v))
            .collect();
        // Vuelven en el mismo orden en que estaban (la de arriba, la última)
        for ventana in &por_volver {
            self.sacar_de_minimizadas(ventana);
        }
        if let Some(ventana) = por_volver.last() {
            self.enfocar(ventana);
        }
        !por_volver.is_empty()
    }

    fn esconder_todas(&mut self) {
        let visibles: Vec<Window> = self.space.elements().filter(|v| !v.es_suelta()).cloned().collect();
        for ventana in &visibles {
            if let Some(posicion) = self.space.element_location(ventana) {
                self.space.unmap_elem(ventana);
                self.ipc.minimizadas.push((ventana.clone(), posicion));
            }
        }
        self.atajos.escondidas = visibles;
        match self.seat.get_pointer().and_then(|p| self.escritorio_bajo(p.current_location())) {
            Some(escritorio) => {
                if let Some(teclado) = self.seat.get_keyboard() {
                    teclado.set_focus(self, Some(escritorio.into()), SERIAL_COUNTER.next_serial());
                }
            }
            None => {
                if let Some(teclado) = self.seat.get_keyboard() {
                    teclado.set_focus(self, None, SERIAL_COUNTER.next_serial());
                }
            }
        }
    }

    /// Devuelve a la pantalla una ventana minimizada, donde estaba. false si no lo estaba.
    pub fn sacar_de_minimizadas(&mut self, ventana: &Window) -> bool {
        let Some(indice) = self.ipc.minimizadas.iter().position(|(v, _)| v == ventana) else {
            return false;
        };
        let (ventana, posicion) = self.ipc.minimizadas.remove(indice);
        // Vuelve a su sitio, no al centro como una ventana nueva
        self.aperturas.reaparece(&ventana);
        self.space.map_element(ventana, posicion, true);
        true
    }

    /// Trae una ventana al frente pase lo que pase: si estaba minimizada, vuelve; si
    /// se había quedado fuera de la pantalla, entra. Y recibe el teclado.
    pub fn activar(&mut self, ventana: &Window) {
        self.sacar_de_minimizadas(ventana);
        self.meter_en_pantalla(ventana);
        self.enfocar(ventana);
        self.pedir_fotograma();
    }

    /// La pantalla que le toca a una ventana: donde está su centro (mientras se
    /// arrastra, o si aún no está en ninguna, donde está el ratón).
    pub fn salida_de(&self, ventana: &Window) -> Option<smithay::output::Output> {
        let raton = || self.seat.get_pointer().map(|p| p.current_location());
        let arrastrada = self.arrastre.as_ref().is_some_and(|a| &a.ventana == ventana);
        let punto = match self.space.element_location(ventana) {
            Some(donde) if !arrastrada && !ventana.geometry().size.is_empty() => {
                let tamano = ventana.geometry().size;
                Some((donde + Point::from((tamano.w / 2, tamano.h / 2))).to_f64())
            }
            _ => raton(),
        };
        match punto {
            Some(punto) => self.salida_en(punto),
            None => self.principal(),
        }
    }

    fn colocar(&mut self, colocacion: Colocacion) {
        if let Some(ventana) = self.ventana_activa() {
            self.colocar_ventana(&ventana, colocacion);
        }
    }

    /// El rectángulo de una pantalla que corresponde a cada colocación (sin
    /// contar lo que ocupan las barras: la barra de tareas, por ejemplo).
    pub fn zona_de(&self, colocacion: Colocacion, salida: &smithay::output::Output) -> Option<Rectangle<i32, Logical>> {
        let mut pantalla = smithay::desktop::layer_map_for_output(salida).non_exclusive_zone();
        pantalla.loc += self.space.output_geometry(salida)?.loc;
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

    /// Maximiza una ventana o la pega a media pantalla, en la pantalla donde está.
    pub fn colocar_ventana(&mut self, ventana: &Window, colocacion: Colocacion) {
        if let Some(salida) = self.salida_de(ventana) {
            self.colocar_ventana_en(ventana, colocacion, &salida);
        }
    }

    /// Maximiza una ventana o la pega a media pantalla, en la pantalla que se diga.
    pub fn colocar_ventana_en(&mut self, ventana: &Window, colocacion: Colocacion, salida: &smithay::output::Output) {
        let Some(destino) = self.zona_de(colocacion, salida) else { return };
        // Si Kaze le pone barra de título, la barra también tiene que caber
        let destino = self.zona_contenido(ventana, destino);
        if ventana.es_suelta() || ventana.de_tamano_fijo() {
            return;
        }

        // Recordamos cómo estaba, para poder restaurarla
        if !self.atajos.antes.iter().any(|(v, _)| v == ventana)
            && let Some(posicion) = self.space.element_location(ventana)
        {
            let tamano = ventana.geometry().size;
            let antes = if tamano.is_empty() {
                // Una ventana que nace maximizada: al restaurarla, como la última
                // vez que no lo estuvo (o, si es nueva, centrada a un tamaño cómodo)
                crate::memoria::clave_de(ventana)
                    .and_then(|clave| self.memoria.de(&clave))
                    .map(|recuerdo| recuerdo.zona())
                    .or_else(|| {
                        let libre = self.zona_de(Colocacion::Maximizada, salida)?;
                        let tamano = Size::from((libre.size.w * 2 / 3, libre.size.h * 3 / 4));
                        let donde = libre.loc
                            + Point::from(((libre.size.w - tamano.w) / 2, (libre.size.h - tamano.h) / 2));
                        Some(Rectangle::new(donde, tamano))
                    })
                    .unwrap_or(destino)
            } else {
                Rectangle::new(posicion, tamano)
            };
            self.atajos.antes.push((ventana.clone(), antes));
        }

        ventana.pedir_encaje(destino, colocacion);
        self.space.map_element(ventana.clone(), destino.loc, true);
        self.atajos.encajes.retain(|(v, _, _)| v != ventana);
        self.atajos.encajes.push((ventana.clone(), colocacion, destino));
        self.recordar_ventana(ventana);
    }

    /// Las ventanas maximizadas o pegadas a un lado siguen ocupando justo su zona
    /// aunque esta cambie: cuando a una ventana que nace maximizada le llega su
    /// barra de título, o si cambia el alto de la barra de tareas. Se mira en cada
    /// fotograma (no cuesta nada: casi nunca hay nada que hacer).
    pub fn reajustar_encajadas(&mut self) {
        let antes = &self.atajos.antes;
        self.atajos.encajes.retain(|(v, _, _)| antes.iter().any(|(a, _)| a == v));
        for i in 0..self.atajos.encajes.len() {
            let (ventana, colocacion, puesta) = self.atajos.encajes[i].clone();
            if self.space.element_location(&ventana).is_none() || ventana.a_pantalla_completa() {
                continue;
            }
            let Some(zona) = self.salida_de(&ventana).and_then(|s| self.zona_de(colocacion, &s)) else { continue };
            let destino = self.zona_contenido(&ventana, zona);
            if destino != puesta {
                ventana.pedir_encaje(destino, colocacion);
                self.space.map_element(ventana, destino.loc, false);
                self.atajos.encajes[i].2 = destino;
                self.pedir_fotograma();
            }
        }
    }

    /// La esquina de arriba a la derecha de la pantalla, con una ventana maximizada
    /// debajo: ahí se cierra sin apuntar, dibuje quien dibuje la barra de título.
    pub fn ventana_en_esquina(&self, punto: Point<f64, Logical>) -> Option<Window> {
        let salida = self.salida_en(punto)?;
        let pantalla = self.space.output_geometry(&salida)?.to_f64();
        let derecha = pantalla.loc.x + pantalla.size.w;
        if punto.x < derecha - 2.0 || punto.y > pantalla.loc.y + 1.0 {
            return None;
        }
        let ventana = self.space.element_under(punto).map(|(v, _)| v.clone())?;
        let encajada = self
            .atajos
            .encajes
            .iter()
            .any(|(v, colocacion, _)| v == &ventana && *colocacion == Colocacion::Maximizada);
        (encajada && !ventana.es_suelta() && !ventana.a_pantalla_completa()).then_some(ventana)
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
        // Por si donde estaba ya no hay pantalla (o ahora la tapa la barra de tareas)
        let antes = self.zona_dentro(&ventana, antes);
        ventana.pedir_zona(antes, false);
        self.space.map_element(ventana.clone(), antes.loc, true);
        self.recordar_zona(&ventana, antes, false);
        true
    }

    /// Prepara el shader de formas redondeadas (solo la primera vez).
    pub fn asegurar_forma(&mut self, renderer: &mut GlesRenderer) -> Option<GlesPixelProgram> {
        if self.atajos.forma_redondeada.is_none() {
            self.atajos.forma_redondeada = compilar_forma_redondeada(renderer);
        }
        self.atajos.forma_redondeada.clone()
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
