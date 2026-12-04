//! XWayland: las apps antiguas de X11 dentro de Kaze.
//!
//! Wayland es lo nuevo, pero muchas cosas siguen hablando X11: Steam, casi todos los
//! juegos (Proton y Wine), apps de Java, programas viejos… XWayland es un servidor X
//! que corre como una app más de Kaze: cada ventana X11 se convierte en una superficie
//! Wayland, y aquí la tratamos como cualquier otra ventana (barra de tareas, Alt+Tab,
//! encajar, animaciones…).
//!
//! Kaze hace también de "gestor de ventanas" de X11 (el X11Wm de Smithay): decide dónde
//! va cada ventana, cuál está activa, y pasa el portapapeles entre X11 y Wayland.

use std::{
    os::fd::OwnedFd,
    time::{Duration, Instant},
};

use smithay::{
    desktop::Window,
    input::pointer::Focus,
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::{Logical, Point, Rectangle, SERIAL_COUNTER, Size},
    wayland::{
        selection::{
            SelectionTarget,
            data_device::{
                clear_data_device_selection, current_data_device_selection_userdata,
                request_data_device_client_selection, set_data_device_selection,
            },
        },
        xwayland_shell::{XWaylandShellHandler, XWaylandShellState},
    },
    xwayland::{
        X11Surface, X11Wm, XWayland, XWaylandEvent, XwmHandler,
        xwm::{Reorder, ResizeEdge as BordeX11, XwmId},
    },
};

use crate::{
    Kaze,
    foco::Foco,
    grabs::{MoveSurfaceGrab, ResizeSurfaceGrab, resize_grab::ResizeEdge},
    ventana::Ventana,
};

/// Cuántas veces se vuelve a arrancar XWayland si se cae, y en cuánto tiempo.
const CAIDAS: usize = 3;
const CAIDAS_EN: Duration = Duration::from_secs(120);

impl Kaze {
    /// Arranca XWayland. Si no está instalado, Kaze sigue funcionando sin él
    /// (solo con apps Wayland). Se puede desactivar con KAZE_SIN_X11=1.
    pub fn iniciar_xwayland(&mut self) {
        if std::env::var_os("KAZE_SIN_X11").is_some() {
            return;
        }
        // Si es una vuelta a arrancar, el anterior suelta primero su sitio (:0)
        if let Some(anterior) = self.xwayland_fuente.take() {
            self.handle.remove(anterior);
        }
        let (xwayland, cliente) = match XWayland::spawn(
            &self.display_handle,
            None,
            std::iter::empty::<(String, String)>(),
            std::iter::empty::<String>(),
            true,
            std::process::Stdio::null(),
            std::process::Stdio::null(),
            |_| (),
        ) {
            Ok(arrancado) => arrancado,
            Err(error) => {
                eprintln!("Kaze: no se pudo arrancar XWayland ({error}); las apps X11 no funcionarán");
                return;
            }
        };
        // Las apps que lancemos a partir de ahora encontrarán este servidor X
        let pantalla_x = format!(":{}", xwayland.display_number());
        let cambia = std::env::var("DISPLAY").is_ok_and(|antes| antes != pantalla_x);
        unsafe { std::env::set_var("DISPLAY", &pantalla_x) };
        println!("🪟  XWayland en {pantalla_x}");
        if cambia && self.sesion.is_some() {
            // Los servicios y las apps que arranquen a partir de ahora, al sitio nuevo
            let _ = std::process::Command::new("dbus-update-activation-environment").args(["--systemd", "DISPLAY"]).spawn();
        }

        let dh = self.display_handle.clone();
        let resultado = self.handle.insert_source(xwayland, move |evento, _, kaze| match evento {
            XWaylandEvent::Ready { x11_socket, .. } => {
                match X11Wm::start_wm(kaze.handle.clone(), &dh, x11_socket, cliente.clone()) {
                    Ok(mut wm) => {
                        // El puntero por defecto de las ventanas X11 (el mismo que el de Kaze)
                        let (pixeles, tamano, punta) = kaze.cursores.flecha_x11();
                        if let Err(error) = wm.set_cursor(&pixeles, tamano, punta) {
                            eprintln!("Kaze: XWayland no aceptó el puntero: {error}");
                        }
                        kaze.xwm = Some(wm);
                        crate::espia::vigilar(pantalla_x.clone());
                        crate::juegos::vigilar(kaze, pantalla_x.clone());
                    }
                    Err(error) => eprintln!("Kaze: no se pudo gestionar las ventanas X11: {error}"),
                }
            }
            XWaylandEvent::Error => eprintln!("Kaze: XWayland se ha cerrado al arrancar"),
        });
        match resultado {
            Ok(fuente) => self.xwayland_fuente = Some(fuente),
            Err(error) => eprintln!("Kaze: no se pudo vigilar XWayland: {error}"),
        }
    }

    /// XWayland se ha caído (y con él, las apps de X11 que hubiera): se vuelve a
    /// arrancar para que las siguientes funcionen sin tener que cerrar sesión.
    fn reponer_xwayland(&mut self) {
        self.xwayland_caidas.retain(|cuando| cuando.elapsed() < CAIDAS_EN);
        if self.xwayland_caidas.len() >= CAIDAS {
            eprintln!("Kaze: XWayland se cae una y otra vez; no se vuelve a arrancar hasta la próxima sesión");
            return;
        }
        self.xwayland_caidas.push(Instant::now());
        let _ = self.handle.insert_source(Timer::from_duration(Duration::from_secs(1)), |_, _, kaze| {
            if kaze.xwm.is_none() {
                println!("Kaze: se vuelve a arrancar XWayland");
                kaze.iniciar_xwayland();
            }
            TimeoutAction::Drop
        });
    }

    /// La ventana X11 que está en pantalla (no minimizada).
    fn en_pantalla(&self, x11: &X11Surface) -> Option<Window> {
        self.space.elements().find(|v| v.x11_surface() == Some(x11)).cloned()
    }

    /// La ventana de Kaze que corresponde a una ventana X11.
    fn ventana_x11(&self, x11: &X11Surface) -> Option<Window> {
        self.space
            .elements()
            .find(|v| v.x11_surface() == Some(x11))
            .cloned()
            .or_else(|| self.ipc.minimizadas.iter().map(|(v, _)| v).find(|v| v.x11_surface() == Some(x11)).cloned())
    }

    /// Le cuenta al servidor X dónde está cada ventana (cuando la movemos nosotros:
    /// arrastrar, encajar, centrar…). Si no, sus menús saldrían en el sitio equivocado.
    pub fn ajustar_x11(&mut self) {
        for ventana in self.space.elements() {
            let Some(x11) = ventana.x11_surface() else { continue };
            if x11.is_override_redirect() {
                continue;
            }
            let Some(donde) = self.space.element_location(ventana) else { continue };
            let ultima = x11.pending_configure().unwrap_or_else(|| x11.last_configure());
            if ultima.loc != donde {
                crate::espia::nota(format_args!(
                    "Kaze mueve «{}» de {},{} a {},{}",
                    x11.class(),
                    ultima.loc.x,
                    ultima.loc.y,
                    donde.x,
                    donde.y
                ));
                let _ = x11.configure(Rectangle::new(donde, ultima.size));
            }
        }
    }

    /// Las ventanas sueltas de X11 (menús, desplegables) siempre por encima del
    /// resto. `en_x11`: también para el servidor X, que decide con su propio
    /// orden a qué ventana va cada clic (después de subir nosotros una ventana).
    pub fn subir_sueltas(&mut self, en_x11: bool) {
        let sueltas: Vec<Window> = self.space.elements().filter(|v| v.es_suelta()).cloned().collect();
        for suelta in sueltas {
            self.space.raise_element(&suelta, false);
            if en_x11
                && let (Some(xwm), Some(x11)) = (self.xwm.as_mut(), suelta.x11_surface())
            {
                let _ = xwm.raise_window(x11);
            }
        }
    }

    /// Si alguna ventana ha quedado por encima de un menú suelto (al recolocarla),
    /// los menús vuelven arriba. Se mira en cada fotograma.
    pub fn sueltas_arriba(&mut self) {
        let mut hay_ventana_encima = false;
        let mut desordenadas = false;
        for ventana in self.space.elements().rev() {
            if ventana.es_suelta() {
                desordenadas |= hay_ventana_encima;
            } else {
                hay_ventana_encima = true;
            }
        }
        if desordenadas {
            self.subir_sueltas(false);
        }
    }

    /// La ventana X11 que tiene el teclado, si lo tiene una.
    fn x11_con_teclado(&self) -> Option<X11Surface> {
        match self.seat.get_keyboard().and_then(|teclado| teclado.current_focus()) {
            Some(Foco::X11(x11)) => Some(x11),
            _ => None,
        }
    }

    /// Clic en una ventana suelta. Los menús de una app que ya tiene el teclado
    /// se lo reparten entre ellos (la app lo pide al servidor X y cierra el menú
    /// si se lo quitan): ahí no se toca nada. Una suelta de otra app (un juego
    /// antiguo a pantalla completa, por ejemplo) sí lo recibe al pulsarla.
    pub fn pulsar_suelta(&mut self, ventana: &Window) {
        let Some(x11) = ventana.x11_surface() else { return };
        if self.bloqueo.activo || !suelta_con_teclado(x11) {
            return;
        }
        if self.x11_con_teclado().is_some_and(|actual| misma_app(&actual, x11)) {
            return;
        }
        crate::espia::nota(format_args!("Kaze da el teclado a la suelta «{}»", x11.class()));
        if let Some(teclado) = self.seat.get_keyboard() {
            teclado.set_focus(self, Some(Foco::X11(x11.clone())), SERIAL_COUNTER.next_serial());
        }
    }

    /// Clic fuera de los menús de una app X11. La app le da el teclado a su menú
    /// por su cuenta y lo cierra cuando lo pierde; para Kaze el teclado no se ha
    /// movido de la ventana, así que pulsarla no cambiaba nada y el menú seguía
    /// abierto. Se le vuelve a dar a la ventana: el menú lo pierde y se cierra.
    pub fn cerrar_menus_x11(&mut self) {
        if !crate::espia::menu_con_teclado() || self.bloqueo.activo {
            return;
        }
        let Some(actual) = self.x11_con_teclado().filter(|actual| !actual.is_override_redirect()) else { return };
        let Some(teclado) = self.seat.get_keyboard() else { return };
        crate::espia::nota(format_args!("clic fuera del menú: el teclado vuelve a «{}»", actual.class()));
        teclado.set_focus(self, None, SERIAL_COUNTER.next_serial());
        teclado.set_focus(self, Some(Foco::X11(actual)), SERIAL_COUNTER.next_serial());
    }

    /// Pone o quita una ventana a pantalla completa (Wayland o X11).
    pub fn pantalla_completa(&mut self, ventana: &Window, activar: bool) {
        if activar {
            let salida = self
                .space
                .outputs_for_element(ventana)
                .into_iter()
                .next()
                .or_else(|| self.principal());
            let Some(zona) = salida.and_then(|s| self.space.output_geometry(&s)) else { return };
            // Recordamos dónde estaba para volver luego
            if !self.antes_completa.iter().any(|(v, _)| v == ventana)
                && let Some(donde) = self.space.element_location(ventana)
            {
                self.antes_completa.push((ventana.clone(), Rectangle::new(donde, ventana.geometry().size)));
            }
            if let Some(toplevel) = ventana.toplevel() {
                toplevel.with_pending_state(|estado| {
                    estado.size = Some(zona.size);
                    estado.states.set(smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State::Fullscreen);
                });
                toplevel.send_configure();
            } else if let Some(x11) = ventana.x11_surface() {
                let _ = x11.set_fullscreen(true);
                let _ = x11.configure(zona);
            }
            self.space.map_element(ventana.clone(), zona.loc, true);
            self.enfocar(ventana);
        } else {
            let antes = self
                .antes_completa
                .iter()
                .position(|(v, _)| v == ventana)
                .map(|i| self.antes_completa.remove(i).1);
            if let Some(toplevel) = ventana.toplevel() {
                toplevel.with_pending_state(|estado| {
                    estado.size = antes.map(|a| a.size);
                    estado.states.unset(smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State::Fullscreen);
                });
                toplevel.send_configure();
            } else if let Some(x11) = ventana.x11_surface() {
                let _ = x11.set_fullscreen(false);
                if let Some(antes) = antes {
                    let _ = x11.configure(antes);
                }
            }
            if let Some(antes) = antes {
                self.space.map_element(ventana.clone(), antes.loc, true);
            }
        }
        self.pedir_fotograma();
    }
}

/// ¿Son de la misma app? El mismo proceso o la misma clase (hay apps que
/// reparten sus ventanas entre varios procesos).
pub(crate) fn misma_app(a: &X11Surface, b: &X11Surface) -> bool {
    let mismo_proceso = matches!((a.pid(), b.pid()), (Some(uno), Some(otro)) if uno == otro);
    mismo_proceso || (!a.class().is_empty() && a.class() == b.class())
}

/// ¿Es una suelta de las que usan el teclado? (no: avisos, globos de ayuda,
/// menús desplegables… ni las que dicen que no lo quieren)
fn suelta_con_teclado(x11: &X11Surface) -> bool {
    use smithay::xwayland::xwm::{WmInputModel, WmWindowType as Tipo};
    let sin_teclado = matches!(
        x11.window_type(),
        Some(
            Tipo::Combo
                | Tipo::Dnd
                | Tipo::DropdownMenu
                | Tipo::Menu
                | Tipo::Notification
                | Tipo::PopupMenu
                | Tipo::Splash
                | Tipo::Desktop
                | Tipo::Tooltip
                | Tipo::Utility
        )
    );
    !sin_teclado && x11.input_model() != WmInputModel::None
}

/// Deja en el registro de la sesión cómo se presenta cada ventana X11: cuando una
/// sale rara (sin barra, con barra de más, mal colocada), aquí está el porqué.
fn apuntar_ventana(x11: &X11Surface) {
    let decoracion = x11.motif_hints().decorations;
    println!(
        "Kaze: ventana X11 «{}» de «{}»: tipo {:?}, {}x{}, mínimo {:?}, máximo {:?}, decoración {:?}, de otra ventana: {}",
        x11.title(),
        x11.class(),
        x11.window_type(),
        x11.last_configure().size.w,
        x11.last_configure().size.h,
        x11.min_size().map(|t| (t.w, t.h)),
        x11.max_size().map(|t| (t.w, t.h)),
        decoracion,
        x11.is_transient_for().is_some(),
    );
}

impl XWaylandShellHandler for Kaze {
    fn xwayland_shell_state(&mut self) -> &mut XWaylandShellState {
        &mut self.xwayland_shell_state
    }
}

impl XwmHandler for Kaze {
    fn xwm_state(&mut self, _xwm: XwmId) -> &mut X11Wm {
        self.xwm.as_mut().expect("XWayland en marcha")
    }

    fn new_window(&mut self, _xwm: XwmId, _ventana: X11Surface) {}
    fn new_override_redirect_window(&mut self, _xwm: XwmId, _ventana: X11Surface) {}

    /// Una app X11 quiere enseñar una ventana: la ponemos donde está el ratón
    /// (luego se centra y se anima como las demás, en render.rs).
    fn map_window_request(&mut self, _xwm: XwmId, x11: X11Surface) {
        if x11.set_mapped(true).is_err() {
            return;
        }
        apuntar_ventana(&x11);
        let ventana = Window::new_x11_window(x11.clone());
        let raton = self.seat.get_pointer().map(|p| p.current_location()).unwrap_or_default();
        let zona = self.salida_en(raton).and_then(|s| self.space.output_geometry(&s)).unwrap_or_default();
        let tamano = x11.geometry().size;
        let donde = zona.loc + Point::from(((zona.size.w - tamano.w).max(0) / 2, (zona.size.h - tamano.h).max(0) / 2));
        let _ = x11.configure(Rectangle::new(donde, tamano));
        self.space.map_element(ventana, donde, false);
        self.pedir_fotograma();
    }

    /// Menús y avisos de X11: van exactamente donde diga la app, por encima de todo.
    fn mapped_override_redirect_window(&mut self, _xwm: XwmId, x11: X11Surface) {
        let donde = x11.last_configure().loc;
        crate::espia::interesa();
        crate::espia::nota(format_args!(
            "Kaze pone la suelta «{}» ({:?}) en {},{}; el teclado lo tiene {}",
            x11.class(),
            x11.window_type(),
            donde.x,
            donde.y,
            self.x11_con_teclado().map(|actual| format!("«{}»", actual.class())).unwrap_or_else(|| "otra cosa".into()),
        ));
        self.space.map_element(Window::new_x11_window(x11), donde, false);
        self.pedir_fotograma();
    }

    fn unmapped_window(&mut self, _xwm: XwmId, x11: X11Surface) {
        if x11.is_override_redirect() {
            crate::espia::nota(format_args!("Kaze quita la suelta «{}»", x11.class()));
        }
        self.pedir_fotograma();
        if !x11.is_override_redirect() {
            // La "foto" para la animación de cierre, mientras todavía tiene imagen
            if let Some(superficie) = x11.wl_surface() {
                self.fotografiar_cierre(&superficie);
            }
        }
        let tenia_teclado = self
            .seat
            .get_keyboard()
            .and_then(|t| t.current_focus())
            .is_some_and(|f| f == Foco::X11(x11.clone()));
        let ventana = self.en_pantalla(&x11);
        if let Some(ventana) = ventana {
            self.recordar_ventana(&ventana);
            self.space.unmap_elem(&ventana);
            self.olvidar_barra(&ventana);
        }
        self.ipc.minimizadas.retain(|(v, _)| v.x11_surface() != Some(&x11));
        self.antes_completa.retain(|(v, _)| v.x11_surface() != Some(&x11));
        self.atajos.antes.retain(|(v, _)| v.x11_surface() != Some(&x11));
        if !x11.is_override_redirect() {
            let _ = x11.set_mapped(false);
        }
        // El teclado pasa a la ventana que queda arriba
        let siguiente = self.space.elements().rev().find(|v| !v.es_suelta()).cloned();
        if tenia_teclado && let Some(siguiente) = siguiente {
            self.enfocar(&siguiente);
        }
    }

    fn destroyed_window(&mut self, _xwm: XwmId, _x11: X11Surface) {}

    /// La app quiere otro tamaño (o, antes de enseñarse, otra posición).
    fn configure_request(
        &mut self,
        _xwm: XwmId,
        x11: X11Surface,
        x: Option<i32>,
        y: Option<i32>,
        w: Option<u32>,
        h: Option<u32>,
        reorden: Option<Reorder>,
    ) {
        crate::espia::nota(format_args!(
            "«{}» pide colocarse: {x:?} {y:?} {w:?} {h:?}{}",
            x11.class(),
            if reorden.is_some() { " y cambiar de altura" } else { "" }
        ));
        let mut zona = x11.last_configure();
        if let Some(w) = w {
            zona.size.w = w as i32;
        }
        if let Some(h) = h {
            zona.size.h = h as i32;
        }
        // Moverse sola solo puede antes de estar en pantalla (luego la movemos nosotros)
        let en_pantalla = self.space.elements().any(|v| v.x11_surface() == Some(&x11));
        if !en_pantalla {
            if let Some(x) = x {
                zona.loc.x = x;
            }
            if let Some(y) = y {
                zona.loc.y = y;
            }
        }
        let _ = x11.configure(zona);
    }

    fn configure_notify(
        &mut self,
        _xwm: XwmId,
        x11: X11Surface,
        zona: Rectangle<i32, Logical>,
        _encima_de: Option<u32>,
    ) {
        // Las sueltas (menús) se colocan solas; las normales las colocamos nosotros
        if !x11.is_override_redirect() {
            return;
        }
        if let Some(ventana) = self.en_pantalla(&x11) {
            self.space.map_element(ventana, zona.loc, false);
            self.pedir_fotograma();
        }
    }

    fn maximize_request(&mut self, _xwm: XwmId, x11: X11Surface) {
        if let Some(ventana) = self.ventana_x11(&x11)
            && !ventana.de_tamano_fijo()
        {
            self.colocar_ventana(&ventana, crate::atajos::Colocacion::Maximizada);
        }
    }

    fn unmaximize_request(&mut self, _xwm: XwmId, x11: X11Surface) {
        if let Some(ventana) = self.ventana_x11(&x11)
            && !self.restaurar_ventana(&ventana)
        {
            let _ = x11.set_maximized(false);
        }
    }

    fn fullscreen_request(&mut self, _xwm: XwmId, x11: X11Surface) {
        if let Some(ventana) = self.ventana_x11(&x11) {
            self.pantalla_completa(&ventana, true);
        } else {
            // Aún no está en pantalla: que ya salga a pantalla completa
            let _ = x11.set_fullscreen(true);
            if let Some(zona) = self.principal().and_then(|s| self.space.output_geometry(&s)) {
                let _ = x11.configure(zona);
            }
        }
    }

    fn unfullscreen_request(&mut self, _xwm: XwmId, x11: X11Surface) {
        if let Some(ventana) = self.ventana_x11(&x11) {
            self.pantalla_completa(&ventana, false);
        } else {
            let _ = x11.set_fullscreen(false);
        }
    }

    fn minimize_request(&mut self, _xwm: XwmId, x11: X11Surface) {
        if let Some(ventana) = self.en_pantalla(&x11) {
            self.minimizar(&ventana);
        }
    }

    /// Una app X11 pide pasar al frente (por ejemplo, Steam al abrir un juego).
    fn active_window_request(
        &mut self,
        _xwm: XwmId,
        x11: X11Surface,
        _momento: u32,
        _activa_ahora: Option<X11Surface>,
    ) {
        crate::espia::nota(format_args!("«{}» pide pasar al frente", x11.class()));
        // Un menú suelto no es una ventana que activar: la app se apaña con él
        if x11.is_override_redirect() {
            return;
        }
        // Ya es la activa, o el teclado lo tiene uno de sus propios menús:
        // quitárselo cerraría el menú
        let suya = self.x11_con_teclado().is_some_and(|actual| {
            actual == x11 || (actual.is_override_redirect() && misma_app(&actual, &x11))
        });
        if suya && self.en_pantalla(&x11).is_some() {
            return;
        }
        if let Some(ventana) = self.ventana_x11(&x11) {
            self.activar(&ventana);
        }
    }

    /// Su barra de título propia (como la de Steam): mover la ventana.
    fn move_request(&mut self, _xwm: XwmId, x11: X11Surface, _boton: u32) {
        let Some(puntero) = self.seat.get_pointer() else { return };
        let Some(start_data) = puntero.grab_start_data() else { return };
        let Some(ventana) = self.en_pantalla(&x11) else {
            return;
        };
        let Some(initial_window_location) = self.space.element_location(&ventana) else { return };
        self.empezar_arrastre(&ventana);
        let grab = MoveSurfaceGrab {
            start_data,
            window: ventana,
            initial_window_location,
            desencajada: false,
        };
        puntero.set_grab(self, grab, SERIAL_COUNTER.next_serial(), Focus::Clear);
    }

    /// Sus bordes propios: cambiar el tamaño.
    fn resize_request(&mut self, _xwm: XwmId, x11: X11Surface, _boton: u32, borde: BordeX11) {
        let Some(puntero) = self.seat.get_pointer() else { return };
        let Some(start_data) = puntero.grab_start_data() else { return };
        let Some(ventana) = self.en_pantalla(&x11) else {
            return;
        };
        let Some(donde) = self.space.element_location(&ventana) else { return };
        let bordes = match borde {
            BordeX11::Top => ResizeEdge::TOP,
            BordeX11::Bottom => ResizeEdge::BOTTOM,
            BordeX11::Left => ResizeEdge::LEFT,
            BordeX11::Right => ResizeEdge::RIGHT,
            BordeX11::TopLeft => ResizeEdge::TOP_LEFT,
            BordeX11::TopRight => ResizeEdge::TOP_RIGHT,
            BordeX11::BottomLeft => ResizeEdge::BOTTOM_LEFT,
            BordeX11::BottomRight => ResizeEdge::BOTTOM_RIGHT,
        };
        let tamano: Size<i32, Logical> = ventana.geometry().size;
        let grab = ResizeSurfaceGrab::start(start_data, ventana, bordes, Rectangle::new(donde, tamano));
        puntero.set_grab(self, grab, SERIAL_COUNTER.next_serial(), Focus::Clear);
    }

    // Portapapeles: X11 → Wayland y Wayland → X11

    /// Solo la ventana X11 activa puede leer el portapapeles (como en Wayland).
    fn allow_selection_access(&mut self, xwm: XwmId, _seleccion: SelectionTarget) -> bool {
        matches!(
            self.seat.get_keyboard().and_then(|t| t.current_focus()),
            Some(Foco::X11(x11)) if x11.xwm_id() == Some(xwm)
        )
    }

    fn send_selection(&mut self, _xwm: XwmId, seleccion: SelectionTarget, tipo: String, fd: OwnedFd) {
        // Una captura copiada por Kaze: los bytes los tenemos aquí
        if seleccion == SelectionTarget::Clipboard
            && let Some(crate::captura::Seleccion::Imagen(bytes)) =
                current_data_device_selection_userdata::<Kaze>(&self.seat).map(|d| d.clone())
        {
            crate::captura::enviar_bytes(bytes, fd);
            return;
        }
        if seleccion == SelectionTarget::Clipboard
            && let Err(error) = request_data_device_client_selection(&self.seat, tipo, fd)
        {
            eprintln!("Kaze: no se pudo pasar el portapapeles a X11: {error:?}");
        }
    }

    fn new_selection(&mut self, _xwm: XwmId, seleccion: SelectionTarget, tipos: Vec<String>) {
        if seleccion == SelectionTarget::Clipboard {
            set_data_device_selection(&self.display_handle, &self.seat, tipos, crate::captura::Seleccion::X11);
        }
    }

    fn cleared_selection(&mut self, _xwm: XwmId, seleccion: SelectionTarget) {
        if seleccion == SelectionTarget::Clipboard
            && matches!(
                current_data_device_selection_userdata::<Kaze>(&self.seat).map(|d| d.clone()),
                Some(crate::captura::Seleccion::X11)
            )
        {
            clear_data_device_selection(&self.display_handle, &self.seat);
        }
    }

    fn disconnected(&mut self, _xwm: XwmId) {
        eprintln!("Kaze: XWayland se ha desconectado");
        self.xwm = None;
        self.reponer_xwayland();
    }
}
