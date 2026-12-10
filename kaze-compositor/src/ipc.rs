//! Canal de comunicación con Kaze Shell (barra de tareas, menú inicio…).
//!
//! El compositor abre un socket de Unix y la shell se conecta. Por él le contamos
//! qué ventanas hay abiertas y ella nos pide cosas (activar, minimizar, cerrar).
//! El "idioma" está definido en el crate `kaze-ipc`.

use std::{
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use kaze_ipc::{Evento, InfoVentana, Orden};
use smithay::{
    desktop::Window,
    reexports::calloop::{EventLoop, Interest, Mode, PostAction, generic::Generic},
    utils::{Logical, Point},
};

use crate::{Kaze, ventana::Ventana};

/// Número único de cada ventana (se guarda dentro de la propia ventana).
struct IdVentana(u64);
static SIGUIENTE_ID: AtomicU64 = AtomicU64::new(1);

/// Estado del canal: las shells conectadas y lo último que les contamos.
#[derive(Default)]
pub struct Ipc {
    pub clientes: Vec<UnixStream>,
    ultimo_enviado: String,
    ultima_pantalla: String,
    /// Ventanas minimizadas y dónde estaban
    pub minimizadas: Vec<(Window, Point<i32, Logical>)>,
}

/// El número de una ventana (se le asigna la primera vez que se pregunta).
pub fn id_de(ventana: &Window) -> u64 {
    ventana
        .user_data()
        .get_or_insert(|| IdVentana(SIGUIENTE_ID.fetch_add(1, Ordering::Relaxed)))
        .0
}

/// Abre el socket y lo conecta al bucle principal de Kaze. Devuelve su ruta.
pub fn iniciar(event_loop: &mut EventLoop<Kaze>, nombre_wayland: &str) -> Option<PathBuf> {
    let carpeta = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let ruta = carpeta.join(format!("kaze-{nombre_wayland}.sock"));
    let _ = std::fs::remove_file(&ruta);
    let escucha = UnixListener::bind(&ruta)
        .map_err(|error| eprintln!("Kaze: no se pudo abrir el canal con la shell: {error}"))
        .ok()?;
    escucha.set_nonblocking(true).ok()?;

    let manejador = event_loop.handle();
    event_loop
        .handle()
        .insert_source(Generic::new(escucha, Interest::READ, Mode::Level), move |_, escucha, _| {
            // Nueva shell conectada
            while let Ok((conexion, _)) = escucha.accept() {
                let _ = conexion.set_nonblocking(true);
                let Ok(para_escribir) = conexion.try_clone() else { continue };
                let mut pendiente = Vec::new();
                let _ = manejador.insert_source(
                    Generic::new(conexion, Interest::READ, Mode::Level),
                    move |_, conexion, kaze: &mut Kaze| {
                        // Safety: no cerramos el socket mientras calloop lo vigila
                        let conexion = unsafe { conexion.get_mut() };
                        let mut trozo = [0u8; 4096];
                        loop {
                            match conexion.read(&mut trozo) {
                                Ok(0) => return Ok(PostAction::Remove),
                                Ok(n) => pendiente.extend_from_slice(&trozo[..n]),
                                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                                Err(_) => return Ok(PostAction::Remove),
                            }
                        }
                        // Una orden por línea
                        while let Some(fin) = pendiente.iter().position(|&b| b == b'\n') {
                            let linea: Vec<u8> = pendiente.drain(..=fin).collect();
                            if let Some(orden) = kaze_ipc::de_linea::<Orden>(&String::from_utf8_lossy(&linea)) {
                                kaze.obedecer(orden);
                            }
                        }
                        Ok(PostAction::Continue)
                    },
                );
                // Se la guarda el estado para poder escribirle; forzamos un envío nuevo
                manejador.insert_idle(move |kaze: &mut Kaze| {
                    kaze.ipc.clientes.push(para_escribir);
                    kaze.ipc.ultimo_enviado.clear();
                    kaze.ipc.ultima_pantalla.clear();
                    kaze.juegos.contado = None;
                    // Si la pantalla sigue bloqueada (la shell se había caído), que la enseñe
                    if kaze.bloqueo.activo {
                        kaze.enviar_evento(&Evento::Bloquear);
                    }
                });
            }
            Ok(PostAction::Continue)
        })
        .ok()?;
    Some(ruta)
}

impl Kaze {
    /// Lo que la barra ve de las ventanas ahora mismo.
    fn lista_ventanas(&mut self) -> Vec<InfoVentana> {
        let foco = self.seat.get_keyboard().and_then(|teclado| teclado.current_focus());
        let visibles = self.space.elements().map(|v| (v.clone(), false));
        let minimizadas = self.ipc.minimizadas.iter().map(|(v, _)| (v.clone(), true));
        // Ni los menús sueltos de X11 ni las ventanas auxiliares (invisibles) cuentan
        let ventanas: Vec<(Window, bool)> = visibles.chain(minimizadas).filter(|(ventana, _)| ventana.en_barra()).collect();
        let mut lista: Vec<InfoVentana> = ventanas
            .into_iter()
            .map(|(ventana, minimizada)| {
                let (titulo, app_id) = ventana.titulo_y_app();
                InfoVentana {
                    id: id_de(&ventana),
                    titulo,
                    app_id,
                    activa: !minimizada && foco.is_some() && foco == ventana.foco(),
                    minimizada,
                    steam: self.steam_de(&ventana),
                }
            })
            .collect();
        // Orden estable en la barra: por orden de apertura
        lista.sort_by_key(|info| info.id);
        lista
    }

    /// Si algo ha cambiado, se lo contamos a las shells conectadas. Se llama en cada fotograma.
    pub fn publicar_ipc(&mut self) {
        if self.ipc.clientes.is_empty() {
            return;
        }
        let linea = kaze_ipc::a_linea(&Evento::Ventanas { lista: self.lista_ventanas() });
        if linea != self.ipc.ultimo_enviado {
            self.ipc
                .clientes
                .retain_mut(|cliente| cliente.write_all(linea.as_bytes()).is_ok());
            self.ipc.ultimo_enviado = linea;
        }
        let jugando = self.juego_delante();
        if self.juegos.contado != Some(jugando) {
            self.juegos.contado = Some(jugando);
            self.enviar_evento(&Evento::Juego { activo: jugando });
        }
        let linea = kaze_ipc::a_linea(&Evento::Pantalla { info: self.info_pantalla() });
        if linea != self.ipc.ultima_pantalla {
            self.ipc
                .clientes
                .retain_mut(|cliente| cliente.write_all(linea.as_bytes()).is_ok());
            self.ipc.ultima_pantalla = linea;
        }
        self.olvidar_juegos();
    }

    /// Manda un aviso a todas las shells conectadas (por ejemplo, "abre el menú").
    pub fn enviar_evento(&mut self, evento: &Evento) {
        let linea = kaze_ipc::a_linea(evento);
        self.ipc
            .clientes
            .retain_mut(|cliente| cliente.write_all(linea.as_bytes()).is_ok());
    }

    /// Hace lo que pide la shell.
    fn obedecer(&mut self, orden: Orden) {
        self.pedir_fotograma();
        match orden {
            Orden::PulsarVentana { id } => self.pulsar_ventana(id),
            Orden::CerrarSesion => self.loop_signal.stop(),
            Orden::CambiarFondo { fondo } => self.poner_fondo(fondo, true),
            Orden::CambiarResolucion { modo, pantalla } => self.cambiar_resolucion(modo, pantalla),
            Orden::PantallaCompleta { activar } => self.poner_pantalla_completa(activar),
            Orden::CambiarEscala { escala } => self.cambiar_escala(escala),
            Orden::CambiarFrecuencia { hz, pantalla } => self.cambiar_frecuencia(hz, pantalla),
            Orden::PintadoDirecto { activar } => self.cambiar_directo(activar),
            Orden::Estilo { estilo } => self.cambiar_estilo(estilo),
            Orden::Efecto { efecto, activar } => self.cambiar_efecto(efecto, activar),
            Orden::Ligero { modo } => self.cambiar_ligero(modo),
            Orden::MedirRitmo { activar } => self.medir_ritmo(activar),
            Orden::Pintado { modo } => self.cambiar_pintado(modo),
            Orden::FrecuenciaVariable { activar } => self.cambiar_variable(activar),
            Orden::ModoPantallas { modo } => crate::sesion::cambiar_modo_pantallas(self, modo),
            Orden::ColocarPantallas { posiciones, principal } => {
                crate::sesion::colocar_pantallas(self, posiciones, principal)
            }
            Orden::CambiarEntrada { entrada } => self.cambiar_entrada(entrada),
            Orden::CambiarTema { tema } => self.cambiar_tema(tema),
            Orden::CambiarApariencia { apariencia } => {
                // Barras de título y sombras (y el tema, por si ha cambiado también)
                if self.decoraciones.cambiar(&apariencia) {
                    self.pedir_fotograma();
                }
                self.cambiar_tema(apariencia.tema);
            }
            Orden::ActivarVentana { id } => {
                if let Some(ventana) = self.buscar_ventana(id) {
                    self.activar(&ventana);
                }
            }
            Orden::IconoVentana { id, ruta } => self.poner_icono(id, &ruta),
            Orden::CerrarVentana { id } => {
                if let Some(ventana) = self.buscar_ventana(id) {
                    ventana.cerrar();
                }
            }
            Orden::VerEscritorio { ver } => self.ver_escritorio(ver),
            Orden::AlternarEscritorio => self.mostrar_escritorio(),
            Orden::Grabar => self.grabar(),
            Orden::Bloquear => self.bloquear(),
            Orden::Desbloquear => self.desbloquear(),
            Orden::AjustesBloqueo { minutos } => self.bloqueo.minutos = minutos.filter(|m| *m > 0),
            Orden::CopiarImagen { ruta } => self.copiar_imagen(&ruta),
            Orden::Capturar { modo } => self.capturar(modo),
            Orden::AjustesEnergia { pantalla, suspender } => {
                self.energia.pantalla = pantalla.filter(|m| *m > 0);
                self.energia.suspender = suspender.filter(|m| *m > 0);
            }
            Orden::InhibirInactividad { activo } => self.energia.inhibida = activo,
            Orden::Despertar => self.hay_actividad(),
            Orden::CambiarTeclado { distribucion, variante } => self.cambiar_teclado(&distribucion, &variante),
        }
    }

    pub fn buscar_ventana(&self, id: u64) -> Option<Window> {
        self.space
            .elements()
            .chain(self.ipc.minimizadas.iter().map(|(v, _)| v))
            .find(|v| id_de(v) == id)
            .cloned()
    }

    /// Clic en una app de la barra, como en Windows:
    /// minimizada → vuelve; activa → se minimiza; otra → pasa al frente.
    fn pulsar_ventana(&mut self, id: u64) {
        let Some(ventana) = self.buscar_ventana(id) else { return };
        if self.ipc.minimizadas.iter().any(|(v, _)| v == &ventana) {
            self.activar(&ventana);
            return;
        }
        let foco = self.seat.get_keyboard().and_then(|teclado| teclado.current_focus());
        let es_la_activa = foco.is_some() && foco == ventana.foco();
        if es_la_activa {
            self.minimizar(&ventana);
        } else {
            self.enfocar(&ventana);
        }
    }

    /// Esconde una ventana (sigue abierta y en la barra).
    pub fn minimizar(&mut self, ventana: &Window) {
        let Some(posicion) = self.space.element_location(ventana) else { return };
        self.recordar_ventana(ventana);
        self.space.unmap_elem(ventana);
        self.ipc.minimizadas.push((ventana.clone(), posicion));
        // El teclado pasa a la ventana que queda arriba (o a ninguna)
        let siguiente = self.space.elements().rev().find(|v| !v.es_suelta()).cloned();
        match siguiente {
            Some(siguiente) => self.enfocar(&siguiente),
            None => {
                if let Some(teclado) = self.seat.get_keyboard() {
                    teclado.set_focus(self, None, smithay::utils::SERIAL_COUNTER.next_serial());
                }
            }
        }
    }

    /// La ventana (en pantalla o minimizada) de una superficie.
    pub fn ventana_de_superficie(
        &self,
        superficie: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) -> Option<Window> {
        self.space
            .elements()
            .chain(self.ipc.minimizadas.iter().map(|(v, _)| v))
            .find(|v| v.es(superficie))
            .cloned()
    }

    /// Una ventana minimizada que se cierra deja de estar en la lista.
    pub fn olvidar_minimizada(&mut self, superficie: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface) {
        self.ipc
            .minimizadas
            .retain(|(v, _)| !v.es(superficie));
    }
}
