use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent,
        KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
    },
    input::pointer::{AxisFrame, ButtonEvent, MotionEvent, RelativeMotionEvent},
    utils::{Logical, Point, SERIAL_COUNTER},
};

use smithay::{
    reexports::wayland_server::{Resource, protocol::wl_surface::WlSurface},
    wayland::{
        compositor::RegionAttributes,
        pointer_constraints::{PointerConstraint, with_pointer_constraint},
        seat::WaylandFocus,
    },
};

use crate::{state::Kaze, ventana::Ventana};

/// Lo que una app le ha pedido al ratón (lo piden los juegos).
pub enum Restriccion {
    Ninguna,
    /// Quieto en el sitio: la app recibe solo cuánto se mueve (mover la cámara)
    Fijo((WlSurface, Point<f64, Logical>)),
    /// Sin salir de su ventana, o de un trozo de ella
    Dentro(Zona),
}

pub struct Zona {
    superficie: WlSurface,
    origen: Point<f64, Logical>,
    region: Option<RegionAttributes>,
}

impl Kaze {
    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>) {
        // Cualquier tecla o movimiento puede cambiar algo en pantalla
        self.pedir_fotograma();
        self.hay_actividad();
        match event {
            InputEvent::Keyboard { event, .. } => {
                // Bloqueada: las teclas solo van a la pantalla de bloqueo
                if self.bloqueo.activo {
                    self.dar_teclado_al_bloqueo();
                }
                let serial = SERIAL_COUNTER.next_serial();
                let time = Event::time(&event);

                let estado_tecla = event.state();
                let modo_ventana = self.modo_ventana;
                // Cada tecla pasa primero por los atajos de Kaze; si no es un atajo, va a la app
                let accion = self.seat.get_keyboard().unwrap().input(
                    self,
                    event.key_code(),
                    estado_tecla,
                    serial,
                    time,
                    |kaze, mods, tecla| kaze.filtrar_tecla(mods, tecla, estado_tecla, modo_ventana),
                );
                self.despues_de_tecla(accion);
            }
            InputEvent::PointerMotion { event, .. } => {
                // Ratón y touchpad de verdad (sesión real): llegan movimientos relativos
                let puntero = self.seat.get_pointer().unwrap();
                let antes = puntero.current_location();
                let relativo = RelativeMotionEvent {
                    delta: event.delta(),
                    delta_unaccel: event.delta_unaccel(),
                    time: event.time(),
                };
                let pos = match self.restriccion() {
                    // Un juego se ha quedado con el ratón: el puntero no se mueve del
                    // sitio y el juego recibe solo cuánto se ha movido la mano
                    Restriccion::Fijo(foco) => {
                        puntero.relative_motion(self, Some(foco), &relativo);
                        puntero.frame(self);
                        return;
                    }
                    Restriccion::Dentro(zona) => self.dentro_de_zona(&zona, antes, event.delta()),
                    Restriccion::Ninguna => {
                        let pos = self.dentro_de_pantallas(antes + event.delta());
                        self.frenar_en_borde(antes, pos, event.delta())
                    }
                };
                let serial = SERIAL_COUNTER.next_serial();
                let under = self.surface_under(pos);
                puntero.motion(
                    self,
                    under.clone(),
                    &MotionEvent {
                        location: pos,
                        serial,
                        time: event.time(),
                    },
                );
                // Los juegos usan el movimiento "en crudo" (sin aceleración)
                puntero.relative_motion(self, under, &relativo);
                puntero.frame(self);
                self.activar_restriccion();
                if !self.bloqueo.activo {
                    self.mover_sobre_barras(pos);
                    self.raton_en_selector(pos);
                }
            }
            InputEvent::PointerMotionAbsolute { event, .. } => {
                let Some(output) = self.space.outputs().next() else { return };

                let output_geo = self.space.output_geometry(output).unwrap();

                let pos = event.position_transformed(output_geo.size) + output_geo.loc.to_f64();

                let serial = SERIAL_COUNTER.next_serial();

                let pointer = self.seat.get_pointer().unwrap();

                // En una ventana de desarrollo el ratón es el de tu escritorio y
                // no se puede sujetar: al menos el juego recibe lo que se mueve
                let movido = pos - self.raton_anterior.replace(pos).unwrap_or(pos);
                if let Restriccion::Fijo(foco) = self.restriccion() {
                    let relativo = RelativeMotionEvent { delta: movido, delta_unaccel: movido, time: event.time() };
                    pointer.relative_motion(self, Some(foco), &relativo);
                    pointer.frame(self);
                    return;
                }

                let under = self.surface_under(pos);

                pointer.motion(
                    self,
                    under,
                    &MotionEvent {
                        location: pos,
                        serial,
                        time: event.time(),
                    },
                );
                pointer.frame(self);
                self.activar_restriccion();
                if !self.bloqueo.activo {
                    self.mover_sobre_barras(pos);
                    self.raton_en_selector(pos);
                }
            }
            InputEvent::PointerButton { event, .. } => {
                let pointer = self.seat.get_pointer().unwrap();
                let keyboard = self.seat.get_keyboard().unwrap();

                let serial = SERIAL_COUNTER.next_serial();

                let button = event.button_code();

                let button_state = event.state();

                // Bloqueada: el clic va a la pantalla de bloqueo y nada más
                if self.bloqueo.activo {
                    pointer.button(
                        self,
                        &ButtonEvent {
                            button,
                            state: button_state,
                            serial,
                            time: event.time(),
                        },
                    );
                    pointer.frame(self);
                    return;
                }

                // Con el selector de Alt+Tab abierto, el clic es para él (elegir una
                // ventana, o cerrarlo si cae fuera) y no llega a ninguna app
                if self.atajos.selector.is_some() || self.atajos.clic_del_selector {
                    if button_state == ButtonState::Pressed {
                        self.atajos.clic_del_selector = true;
                        self.clic_en_selector(pointer.current_location());
                    } else {
                        self.atajos.clic_del_selector = false;
                    }
                    return;
                }

                // Tecla Windows + arrastrar con el botón izquierdo: mover cualquier ventana
                // cogiéndola por donde sea (sirve para las apps X11 sin barra de título).
                // En una ventana de desarrollo, Ctrl+Alt hace de tecla Windows.
                const BTN_IZQUIERDO: u32 = 0x110;
                let mods = keyboard.modifier_state();
                let tecla_windows = mods.logo || (self.modo_ventana && mods.ctrl && mods.alt);
                if ButtonState::Pressed == button_state
                    && button == BTN_IZQUIERDO
                    && tecla_windows
                    && !pointer.is_grabbed()
                    && !self.sobre_capa_superior(pointer.current_location())
                    && let Some(ventana) = self
                        .space
                        .element_under(pointer.current_location())
                        .map(|(v, _)| v.clone())
                    && !crate::ventana::Ventana::es_suelta(&ventana)
                    && let Some(donde) = self.space.element_location(&ventana)
                {
                    self.enfocar(&ventana);
                    self.empezar_arrastre(&ventana);
                    let start_data = smithay::input::pointer::GrabStartData {
                        focus: None,
                        button,
                        location: pointer.current_location(),
                    };
                    let grab = crate::grabs::MoveSurfaceGrab {
                        start_data,
                        window: ventana,
                        initial_window_location: donde,
                        desencajada: false,
                    };
                    pointer.set_grab(self, grab, serial, smithay::input::pointer::Focus::Clear);
                    pointer.frame(self);
                    return;
                }

                // Las barras de título que pone Kaze: botones, arrastrar, doble clic
                let en_barra = if button_state == ButtonState::Pressed {
                    !pointer.is_grabbed()
                        && !self.sobre_capa_superior(pointer.current_location())
                        && self.pulsar_barra(pointer.current_location(), true, button)
                } else {
                    self.pulsar_barra(pointer.current_location(), false, button)
                };
                if en_barra {
                    if button_state == ButtonState::Pressed && self.teclado_en_capa() {
                        self.enviar_evento(&kaze_ipc::Evento::CerrarMenu);
                    }
                    if button_state == ButtonState::Pressed {
                        self.cerrar_menus_x11();
                    }
                    pointer.button(
                        self,
                        &ButtonEvent {
                            button,
                            state: button_state,
                            serial,
                            time: event.time(),
                        },
                    );
                    pointer.frame(self);
                    return;
                }

                // La esquina de cerrar de una ventana maximizada que se dibuja su barra
                if button == BTN_IZQUIERDO {
                    if button_state == ButtonState::Pressed {
                        if !pointer.is_grabbed()
                            && !self.sobre_capa_superior(pointer.current_location())
                            && let Some(ventana) = self.ventana_en_esquina(pointer.current_location())
                        {
                            self.enfocar(&ventana);
                            self.atajos.esquina = Some(ventana);
                            return;
                        }
                    } else if let Some(ventana) = self.atajos.esquina.take() {
                        if self.ventana_en_esquina(pointer.current_location()).as_ref() == Some(&ventana) {
                            crate::ventana::Ventana::cerrar(&ventana);
                        }
                        return;
                    }
                }

                if ButtonState::Pressed == button_state && !pointer.is_grabbed() {
                    let sobre_capa = self.sobre_capa_superior(pointer.current_location());
                    // Clic fuera de un menú que tenía el teclado: le decimos que se cierre
                    if !sobre_capa && self.teclado_en_capa() {
                        self.enviar_evento(&kaze_ipc::Evento::CerrarMenu);
                    }
                    if sobre_capa {
                        // Clic en la barra o en un menú: la ventana activa sigue activa
                        // (como en Windows: pulsar la barra de tareas no le quita el foco)
                        self.cerrar_menus_x11();
                    } else if let Some((window, _loc)) = self
                        .space
                        .element_under(pointer.current_location())
                        .map(|(w, l)| (w.clone(), l))
                    {
                        // Un menú suelto de X11 se gestiona solo: no cambia la ventana activa
                        if crate::ventana::Ventana::es_suelta(&window) {
                            self.pulsar_suelta(&window);
                        } else {
                            self.enfocar(&window);
                            self.cerrar_menus_x11();
                            // Tiene un diálogo esperando respuesta: palpita
                            if let Some(dialogo) = self.dialogo_de(&window) {
                                self.palpitar(&dialogo);
                            }
                        }
                    } else if let Some(escritorio) = self.escritorio_bajo(pointer.current_location()) {
                        // Clic en el escritorio: él recibe el teclado (Supr, F2, Ctrl+A…)
                        self.desactivar_ventanas();
                        keyboard.set_focus(self, Some(escritorio.into()), serial);
                    } else {
                        self.desactivar_ventanas();
                        keyboard.set_focus(self, None, serial);
                    }
                };

                pointer.button(
                    self,
                    &ButtonEvent {
                        button,
                        state: button_state,
                        serial,
                        time: event.time(),
                    },
                );
                pointer.frame(self);
            }
            InputEvent::PointerAxis { event, .. } => {
                let source = event.source();

                let horizontal_amount = event
                    .amount(Axis::Horizontal)
                    .unwrap_or_else(|| event.amount_v120(Axis::Horizontal).unwrap_or(0.0) * 15.0 / 120.);
                let vertical_amount = event
                    .amount(Axis::Vertical)
                    .unwrap_or_else(|| event.amount_v120(Axis::Vertical).unwrap_or(0.0) * 15.0 / 120.);
                let horizontal_amount_discrete = event.amount_v120(Axis::Horizontal);
                let vertical_amount_discrete = event.amount_v120(Axis::Vertical);

                let mut frame = AxisFrame::new(event.time()).source(source);
                if horizontal_amount != 0.0 {
                    frame = frame.value(Axis::Horizontal, horizontal_amount);
                    if let Some(discrete) = horizontal_amount_discrete {
                        frame = frame.v120(Axis::Horizontal, discrete as i32);
                    }
                }
                if vertical_amount != 0.0 {
                    frame = frame.value(Axis::Vertical, vertical_amount);
                    if let Some(discrete) = vertical_amount_discrete {
                        frame = frame.v120(Axis::Vertical, discrete as i32);
                    }
                }

                if source == AxisSource::Finger {
                    if event.amount(Axis::Horizontal) == Some(0.0) {
                        frame = frame.stop(Axis::Horizontal);
                    }
                    if event.amount(Axis::Vertical) == Some(0.0) {
                        frame = frame.stop(Axis::Vertical);
                    }
                }

                let pointer = self.seat.get_pointer().unwrap();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            _ => {}
        }
    }
}

impl Kaze {
    /// Si el puntero se ha quedado donde ya no hay pantalla, a la más cercana.
    pub fn llevar_puntero_dentro(&mut self) {
        let Some(puntero) = self.seat.get_pointer() else { return };
        let actual = puntero.current_location();
        let dentro = self.dentro_de_pantallas(actual);
        if dentro == actual {
            return;
        }
        let debajo = self.surface_under(dentro);
        puntero.motion(
            self,
            debajo,
            &smithay::input::pointer::MotionEvent {
                location: dentro,
                serial: SERIAL_COUNTER.next_serial(),
                time: smithay::backend::input::InputTime::now(),
            },
        );
        puntero.frame(self);
    }

    /// Lo que hay bajo el puntero puede cambiar sin que el ratón se mueva: sale
    /// un menú justo debajo, se cierra una ventana… Si ya no es lo mismo, se le
    /// dice a la app nueva que tiene el puntero encima (si no, el primer clic
    /// sin mover el ratón se perdía). Se mira en cada fotograma.
    pub fn refrescar_puntero(&mut self) {
        let Some(puntero) = self.seat.get_pointer() else { return };
        // Si un juego se ha quedado con el ratón, es suyo aunque salga algo encima
        if puntero.is_grabbed() || matches!(self.restriccion(), Restriccion::Fijo(_)) {
            return;
        }
        let donde = puntero.current_location();
        let debajo = self.surface_under(donde);
        if debajo.as_ref().map(|(superficie, _)| superficie) == puntero.current_focus().as_ref() {
            return;
        }
        puntero.motion(
            self,
            debajo,
            &smithay::input::pointer::MotionEvent {
                location: donde,
                serial: SERIAL_COUNTER.next_serial(),
                time: smithay::backend::input::InputTime::now(),
            },
        );
        puntero.frame(self);
        self.activar_restriccion();
    }

    /// Que el puntero no se salga de las pantallas: se queda en el último píxel de
    /// la más cercana (así, en un borde o en una esquina, su punta sigue dentro y
    /// lo que hay ahí se puede pulsar sin apuntar).
    fn dentro_de_pantallas(&self, pos: Point<f64, Logical>) -> Point<f64, Logical> {
        self.space
            .outputs()
            .filter_map(|s| self.space.output_geometry(s))
            .map(|z| {
                let z = z.to_f64();
                let x = pos.x.clamp(z.loc.x, z.loc.x + z.size.w - 1.0);
                let y = pos.y.clamp(z.loc.y, z.loc.y + z.size.h - 1.0);
                Point::from((x, y))
            })
            .min_by(|a: &Point<f64, Logical>, b| {
                let da = (a.x - pos.x).powi(2) + (a.y - pos.y).powi(2);
                let db = (b.x - pos.x).powi(2) + (b.y - pos.y).powi(2);
                da.total_cmp(&db)
            })
            .unwrap_or(pos)
    }
}

impl Kaze {
    /// Dónde está en el escritorio la esquina de la superficie de una ventana.
    fn origen_de(&self, superficie: &WlSurface) -> Option<Point<f64, Logical>> {
        let ventana = self.space.elements().find(|ventana| ventana.es(superficie))?;
        Some((self.space.element_location(ventana)? - ventana.geometry().loc).to_f64())
    }

    /// Lo que la app de debajo del puntero le tiene pedido al ratón ahora mismo.
    pub fn restriccion(&self) -> Restriccion {
        let Some(puntero) = self.seat.get_pointer() else { return Restriccion::Ninguna };
        let Some(superficie) = puntero.current_focus().filter(|s| s.is_alive()) else {
            return Restriccion::Ninguna;
        };
        let donde = puntero.current_location();
        let origen = self.origen_de(&superficie);
        with_pointer_constraint(&superficie, &puntero, |pedido| {
            let Some(pedido) = pedido.filter(|pedido| pedido.is_active()) else { return Restriccion::Ninguna };
            // Si solo vale en un trozo de la ventana, fuera de él no cuenta
            let fuera = match (pedido.region(), origen) {
                (Some(region), Some(origen)) => !region.contains((donde - origen).to_i32_round()),
                _ => false,
            };
            if fuera {
                return Restriccion::Ninguna;
            }
            match (&*pedido, origen) {
                (PointerConstraint::Locked(_), _) => Restriccion::Fijo((superficie.clone(), origen.unwrap_or(donde))),
                (PointerConstraint::Confined(dentro), Some(origen)) => Restriccion::Dentro(Zona {
                    superficie: superficie.clone(),
                    origen,
                    region: dentro.region().cloned(),
                }),
                (PointerConstraint::Confined(_), None) => Restriccion::Ninguna,
            }
        })
    }

    /// Mueve el puntero sin dejarlo salir de la zona pedida: si de frente no
    /// cabe, resbala por el borde.
    fn dentro_de_zona(&self, zona: &Zona, antes: Point<f64, Logical>, delta: Point<f64, Logical>) -> Point<f64, Logical> {
        let cabe = |punto: Point<f64, Logical>| {
            self.surface_under(punto).is_some_and(|(debajo, _)| debajo == zona.superficie)
                && zona.region.as_ref().is_none_or(|region| region.contains((punto - zona.origen).to_i32_round()))
        };
        let quiere = self.dentro_de_pantallas(antes + delta);
        [quiere, Point::from((quiere.x, antes.y)), Point::from((antes.x, quiere.y))]
            .into_iter()
            .find(|punto| cabe(*punto))
            .unwrap_or(antes)
    }

    /// ¿Es esta superficie de la app que tiene el teclado? Todas las ventanas X11
    /// llegan por el mismo sitio (XWayland), así que entre ellas se mira que sean
    /// la misma ventana o del mismo programa.
    pub fn es_de_quien_tiene_el_teclado(&self, foco: Option<&crate::foco::Foco>, superficie: &WlSurface) -> bool {
        match foco {
            Some(crate::foco::Foco::X11(con_teclado)) => {
                con_teclado.wl_surface().as_ref() == Some(superficie)
                    || self
                        .space
                        .elements()
                        .find(|ventana| ventana.es(superficie))
                        .and_then(|ventana| ventana.x11_surface())
                        .is_some_and(|otra| crate::xwayland::misma_app(con_teclado, otra))
            }
            Some(foco) => foco.same_client_as(&superficie.id()),
            None => false,
        }
    }

    /// Si la app de debajo del puntero tiene pedido quedarse con el ratón y es
    /// la que se está usando (tiene el teclado), se le concede.
    pub fn activar_restriccion(&mut self) {
        let foco = self.seat.get_keyboard().and_then(|teclado| teclado.current_focus());
        self.conceder_raton(foco.as_ref());
    }

    /// Lo mismo, diciendo quién tiene el teclado (mientras el teclado cambia
    /// de ventana no se le puede preguntar).
    pub fn conceder_raton(&mut self, foco: Option<&crate::foco::Foco>) {
        let Some(puntero) = self.seat.get_pointer() else { return };
        let Some(superficie) = puntero.current_focus().filter(|s| s.is_alive()) else { return };
        if self.bloqueo.activo || !self.es_de_quien_tiene_el_teclado(foco, &superficie) {
            return;
        }
        let donde = puntero.current_location();
        let origen = self.origen_de(&superficie);
        let concedido = with_pointer_constraint(&superficie, &puntero, |pedido| {
            let Some(pedido) = pedido.filter(|pedido| !pedido.is_active()) else { return false };
            let en_su_zona = match (pedido.region(), origen) {
                (Some(region), Some(origen)) => region.contains((donde - origen).to_i32_round()),
                _ => true,
            };
            if en_su_zona {
                pedido.activate();
            }
            en_su_zona
        });
        if concedido {
            println!("Kaze: una app se queda con el ratón");
            self.pedir_fotograma();
        }
    }

    /// El ratón vuelve a ser libre (la app que lo tenía ya no es la que se usa).
    pub fn soltar_raton(&mut self) {
        let Some(puntero) = self.seat.get_pointer() else { return };
        let Some(superficie) = puntero.current_focus().filter(|s| s.is_alive()) else { return };
        let soltado = with_pointer_constraint(&superficie, &puntero, |pedido| match pedido {
            Some(pedido) if pedido.is_active() => {
                pedido.deactivate();
                true
            }
            _ => false,
        });
        if soltado {
            println!("Kaze: el ratón vuelve a estar libre");
            self.pedir_fotograma();
        }
    }
}
