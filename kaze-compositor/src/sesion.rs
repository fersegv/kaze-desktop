//! La sesión real: Kaze directamente sobre la tarjeta gráfica, sin otro escritorio debajo.
//!
//! - **Pantallas** (DRM/KMS): cada monitor conectado es una "salida". Se colocan una al
//!   lado de otra, de izquierda a derecha, y se pueden enchufar y desenchufar en caliente.
//! - **Ritmo**: se pinta al compás del monitor (vblank), y solo si algo ha cambiado.
//! - **Teclado, ratón y touchpad** (libinput), con los ajustes de `entrada.json`.
//! - **Permisos** (libseat/logind): Kaze no necesita ser administrador. Al cambiar de
//!   terminal (Ctrl+Alt+F1…F12) suelta la pantalla y la recupera al volver.
//! - Si la tarjeta gráfica no tiene aceleración (por ejemplo, en una máquina virtual),
//!   se pinta por software.
//!
//! De momento se usa solo la tarjeta gráfica principal (la de los monitores).

use std::time::{Duration, Instant};

/// Si un monitor tarda más que esto en avisar de un fotograma, ya no va a avisar.
const FOTOGRAMA_PERDIDO: Duration = Duration::from_millis(1500);

use kaze_ipc::{Entrada, InfoMonitor, Modo, ModoPantallas, Variable};
use smithay::{
    backend::{
        allocator::{
            Fourcc,
            format::FormatSet,
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
        },
        drm::{
            DrmDevice, DrmDeviceFd, DrmEvent, DrmNode, NodeType, VrrSupport,
            compositor::{FrameFlags, PrimaryPlaneElement},
            exporter::gbm::GbmFramebufferExporter,
            output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements},
        },
        egl::{EGLContext, EGLDevice, EGLDisplay},

        input::{InputEvent, Switch, SwitchState, SwitchToggleEvent},
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            ImportDma, ImportMemWl,
            element::{
                Element, Id, Kind, RenderElementPresentationState, RenderElementStates, RenderingReason,
                solid::SolidColorRenderElement,
            },
            gles::GlesRenderer,
            utils::CommitCounter,
        },
        session::{Event as EventoSesion, Session, libseat::LibSeatSession},
        udev::{UdevBackend, UdevEvent, all_gpus, primary_gpu},
    },
    input::keyboard::LedState,
    output::{Mode as ModoSalida, Output, PhysicalProperties, Scale, Subpixel},
    reexports::{
        calloop::{
            EventLoop, RegistrationToken,
            timer::{TimeoutAction, Timer},
        },
        drm::control::{Mode as ModoDrm, ModeFlags, ModeTypeFlags, connector, crtc},
        input::{AccelProfile, DeviceCapability, Libinput},
        rustix::fs::OFlags,
        wayland_protocols::wp::linux_dmabuf::zv1::server::zwp_linux_dmabuf_feedback_v1::TrancheFlags,
        wayland_server::{backend::GlobalId, protocol::wl_surface::WlSurface},
    },
    utils::{DeviceFd, Logical, Point, Rectangle, Size},
    wayland::dmabuf::{DmabufFeedback, DmabufFeedbackBuilder},
};
use smithay_drm_extras::drm_scanner::{DrmScanEvent, DrmScanner};

use crate::{
    Kaze,
    disposicion::{self, Conectada, Disposicion},
    render::{KAZE_FONDO, KazeElemento},
    ventana::Ventana,
};

type Gestor = DrmOutputManager<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>;
type SalidaDrm = DrmOutput<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>;

/// Formatos de color que probamos, por orden (10 bits si se puede; si no, 8).
const FORMATOS: &[Fourcc] = &[Fourcc::Abgr2101010, Fourcc::Argb2101010, Fourcc::Abgr8888, Fourcc::Argb8888];
/// En modo seguro, solo los de 8 bits (los que mejor van en todas partes).
const FORMATOS_SEGUROS: &[Fourcc] = &[Fourcc::Argb8888, Fourcc::Xrgb8888, Fourcc::Abgr8888];

/// Tarjetas gráficas virtuales (máquinas virtuales): ahí se pinta en modo seguro.
const TARJETAS_VIRTUALES: &[&str] = &["vmwgfx", "virtio_gpu", "qxl", "bochs-drm", "bochs", "cirrus", "vboxvideo"];

/// Un monitor encendido.
struct Pantalla {
    crtc: crtc::Handle,
    conector: connector::Info,
    salida: Output,
    global: Option<GlobalId>,
    drm: SalidaDrm,
    /// Hay un fotograma camino del monitor (esperamos a su vblank)
    en_vuelo: bool,
    /// Cuándo se mandó el último fotograma (si el aviso del monitor no llega, se da por perdido)
    enviado: Instant,
    /// Hay un pintado programado
    programado: Option<RegistrationToken>,
    /// Lo que viene costando pintar un fotograma aquí (para pintar lo más tarde
    /// posible sin llegar tarde al monitor)
    coste: Duration,
    /// Modo seguro: una capa invisible que "cambia" en cada fotograma, para que
    /// se vuelva a pintar la pantalla entera (sin restos de fotogramas viejos)
    repintar: (Id, CommitCounter),
    /// Si este monitor puede ir al ritmo del juego (frecuencia variable)
    variable: Variable,
    /// El juego a pantalla completa al que sigue ahora mismo el monitor
    a_su_ritmo: Option<WlSurface>,
    /// Lo programado es solo volver a mirar dentro de un fotograma (no había nada nuevo)
    de_guardia: bool,
    /// Cuándo se avisó por última vez a las apps de que ya pueden pintar
    avisado: Instant,
    /// Lo último que se contó de si la imagen va directa al monitor, y cuándo
    directo: (bool, Instant),
    /// Desde cuándo hay un juego a pantalla completa que no consigue ir directo
    /// (y si ya se ha contado por qué)
    sin_directo: Option<(Instant, bool)>,
    /// Los formatos de imagen que se piden a las apps: los de siempre y los que
    /// además pueden ir directos al monitor
    formatos: Option<(DmabufFeedback, DmabufFeedback)>,
}

pub struct Sesion {
    sesion: LibSeatSession,
    renderer: GlesRenderer,
    gestor: Gestor,
    escaner: DrmScanner,
    pantallas: Vec<Pantalla>,
    libinput: Libinput,
    /// Teclados, ratones y touchpads conectados
    dispositivos: Vec<smithay::reexports::input::Device>,
    /// Estamos en nuestra terminal (si has cambiado a otra con Ctrl+Alt+F…, no)
    activa: bool,
    /// Modo seguro (máquina virtual o pintando por software): cada fotograma se
    /// pinta entero y todo pasa por un solo plano. Gasta algo más, pero no deja
    /// restos de imágenes viejas.
    seguro: bool,
    /// Pantallas apagadas por no usar el equipo (no se pinta nada hasta que vuelvas)
    apagadas: bool,
    /// La tapa del portátil está cerrada
    tapa_cerrada: bool,
    /// Todas las pantallas enchufadas, se estén usando o no
    conectadas: Vec<(connector::Info, crtc::Handle)>,
    /// La combinación de pantallas de ahora y lo elegido para ella
    clave: String,
    disposicion: Disposicion,
}

impl Sesion {
    pub fn renderer(&mut self) -> &mut GlesRenderer {
        &mut self.renderer
    }
}

/// ¿Hay que arrancar en modo sesión real? Sí con `--sesion`, o si no hay ningún
/// escritorio debajo (se ha arrancado desde una terminal de texto o desde el login).
pub fn pedida() -> bool {
    std::env::args().any(|a| a == "--sesion")
        || (std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none())
}

/// Arranca la sesión real: permisos, tarjeta gráfica, pantallas, teclado y ratón.
pub fn iniciar(event_loop: &mut EventLoop<'static, Kaze>, kaze: &mut Kaze) -> Result<(), Box<dyn std::error::Error>> {
    kaze.modo_ventana = false;

    // Permiso para usar la pantalla, el teclado y el ratón (lo da logind, sin ser administrador)
    let (mut sesion, avisos) = LibSeatSession::new().map_err(|e| format!("no se pudo abrir la sesión: {e}"))?;
    let asiento = sesion.seat();

    // La tarjeta gráfica principal (la que tiene los monitores)
    let ruta = primary_gpu(&asiento)
        .ok()
        .flatten()
        .or_else(|| all_gpus(&asiento).ok()?.into_iter().next())
        .ok_or("no se encuentra ninguna tarjeta gráfica")?;
    let nodo = DrmNode::from_path(&ruta)?;
    let primario = nodo.node_with_type(NodeType::Primary).and_then(|n| n.ok()).unwrap_or(nodo);
    println!("🖥  Tarjeta gráfica: {}", ruta.display());

    let fd = sesion.open(
        &primario.dev_path().unwrap_or(ruta.clone()),
        OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
    )?;
    let fd = DrmDeviceFd::new(DeviceFd::from(fd));
    let (drm, avisos_drm) = DrmDevice::new(fd.clone(), true)?;

    let tarjeta = nombre_tarjeta(&drm);
    kaze.preparar_pintado(&primario.dev_path().unwrap_or(ruta.clone()), &tarjeta);
    let (gbm, renderer) = crear_pintor(&fd, kaze.grafica.con_procesador.is_some())?;
    let por_software = smithay::backend::egl::EGLDevice::device_for_display(renderer.egl_context().display())
        .map(|d| d.is_software())
        .unwrap_or(true)
        || std::env::var_os("LIBGL_ALWAYS_SOFTWARE").is_some();
    let seguro = por_software
        || TARJETAS_VIRTUALES.contains(&tarjeta.as_str())
        || std::env::var_os("KAZE_PINTAR_TODO").is_some();
    println!(
        "🖥  Controlador: {tarjeta}{}{}",
        if por_software { " · pintando por software" } else { "" },
        if seguro { " · modo seguro (fotogramas enteros)" } else { "" }
    );
    let render_node = smithay::backend::egl::EGLDevice::device_for_display(renderer.egl_context().display())
        .ok()
        .and_then(|d| d.try_get_render_node().ok().flatten());

    let formatos_render = renderer.egl_context().dmabuf_render_formats().clone();
    let gestor = DrmOutputManager::new(
        drm,
        GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT),
        GbmFramebufferExporter::new(gbm.clone(), render_node.or(Some(nodo)).into()),
        Some(gbm),
        if seguro { FORMATOS_SEGUROS } else { FORMATOS }.iter().copied(),
        formatos_render,
    );

    // Teclado, ratón y touchpad
    let mut libinput = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(sesion.clone().into());
    libinput
        .udev_assign_seat(&asiento)
        .map_err(|_| "no se pudo leer el teclado y el ratón")?;
    let entradas = LibinputInputBackend::new(libinput.clone());

    kaze.sesion = Some(Sesion {
        sesion,
        renderer,
        gestor,
        escaner: DrmScanner::new(),
        pantallas: Vec::new(),
        libinput,
        dispositivos: Vec::new(),
        activa: true,
        seguro,
        apagadas: false,
        tapa_cerrada: tapa_cerrada_ahora(),
        conectadas: Vec::new(),
        clave: String::new(),
        disposicion: Disposicion::default(),
    });
    kaze.aplicar_pintado(por_software || TARJETAS_VIRTUALES.contains(&tarjeta.as_str()));

    // Las apps pueden pintar en la GPU y Kaze sabe leer sus imágenes
    if let Some(s) = kaze.sesion.as_mut() {
        let formatos_shm = s.renderer.shm_formats();
        kaze.shm_state.update_formats(formatos_shm);
    }
    // (pintando por software no aporta nada y en algunas máquinas virtuales da problemas)
    if !seguro {
        kaze.iniciar_dmabuf();
        // Sincronización explícita, si la tarjeta sabe (con NVIDIA es imprescindible)
        let tarjeta = kaze.sesion.as_ref().map(|s| s.gestor.device().device_fd().clone());
        if let Some(tarjeta) = tarjeta
            && smithay::wayland::drm_syncobj::supports_syncobj_eventfd(&tarjeta)
        {
            let dh = kaze.display_handle.clone();
            kaze.sincronia = Some(smithay::wayland::drm_syncobj::DrmSyncobjState::new::<Kaze>(&dh, tarjeta));
            println!("Kaze: sincronización explícita con las apps activada");
        }
    }

    let manejador = event_loop.handle();

    // Los monitores avisan cada vez que muestran un fotograma (vblank)
    manejador.insert_source(avisos_drm, |evento, _, kaze: &mut Kaze| match evento {
        DrmEvent::VBlank(crtc) => vblank(kaze, crtc),
        DrmEvent::Error(error) => eprintln!("Kaze: error de la tarjeta gráfica: {error:?}"),
    })?;

    // Teclado, ratón y touchpad
    manejador.insert_source(entradas, |mut evento, _, kaze: &mut Kaze| {
        match &mut evento {
            InputEvent::DeviceAdded { device } => {
                aplicar_ajustes(device, &kaze.entrada);
                if device.has_capability(DeviceCapability::Keyboard)
                    && let Some(teclado) = kaze.seat.get_keyboard()
                {
                    device.led_update(teclado.led_state().into());
                }
                if let Some(s) = kaze.sesion.as_mut() {
                    s.dispositivos.push(device.clone());
                }
            }
            InputEvent::DeviceRemoved { device } => {
                if let Some(s) = kaze.sesion.as_mut() {
                    s.dispositivos.retain(|d| d != device);
                }
            }
            InputEvent::SwitchToggle { event } if SwitchToggleEvent::switch(event) == Some(Switch::Lid) => {
                tapa(kaze, SwitchToggleEvent::state(event) == SwitchState::On);
            }
            _ => {}
        }
        kaze.process_input_event(evento);
    })?;

    // Cambio de terminal (Ctrl+Alt+F…): soltamos o recuperamos la pantalla
    manejador.insert_source(avisos, |evento, _, kaze: &mut Kaze| {
        let Some(s) = kaze.sesion.as_mut() else { return };
        match evento {
            EventoSesion::PauseSession => {
                println!("Kaze: la sesión se queda en segundo plano");
                s.activa = false;
                s.libinput.suspend();
                s.gestor.pause();
                for pantalla in &mut s.pantallas {
                    pantalla.en_vuelo = false;
                }
            }
            EventoSesion::ActivateSession => {
                println!("Kaze: la sesión vuelve a primer plano");
                s.activa = true;
                // Al volver a nuestra terminal se enciende todo (y cuenta como actividad)
                s.apagadas = false;
                kaze.energia.apagada = false;
                kaze.bloqueo.ultima_actividad = Instant::now();
                let Some(s) = kaze.sesion.as_mut() else { return };
                for pantalla in &mut s.pantallas {
                    pantalla.drm.reset_buffers();
                }
                if s.libinput.resume().is_err() {
                    eprintln!("Kaze: no se pudo recuperar el teclado y el ratón");
                }
                if let Err(error) = s.gestor.lock().activate(false) {
                    eprintln!("Kaze: no se pudo recuperar la pantalla: {error:?}");
                }
                kaze.pedir_fotograma();
            }
        }
    })?;

    // Monitores que se enchufan y desenchufan
    let udev = UdevBackend::new(&asiento)?;
    manejador.insert_source(udev, move |evento, _, kaze: &mut Kaze| match evento {
        UdevEvent::Changed { .. } => escanear(kaze),
        UdevEvent::Added { path, .. } => println!("Kaze: otra tarjeta gráfica ({}), de momento sin usar", path.display()),
        UdevEvent::Removed { .. } => {}
    })?;

    escanear(kaze);
    let Some(zona) = kaze.principal().and_then(|s| kaze.space.output_geometry(&s)) else {
        return Err("no hay ningún monitor conectado".into());
    };
    // El puntero empieza en el centro de la pantalla principal
    if let Some(puntero) = kaze.seat.get_pointer() {
        let centro = zona.loc.to_f64() + zona.size.to_f64().downscale(2.0).to_point();
        puntero.motion(
            kaze,
            None,
            &smithay::input::pointer::MotionEvent {
                location: centro,
                serial: smithay::utils::SERIAL_COUNTER.next_serial(),
                time: smithay::backend::input::InputTime::now(),
            },
        );
        puntero.frame(kaze);
    }
    Ok(())
}

/// El nombre del controlador de la tarjeta gráfica (por ejemplo "amdgpu" o "vmwgfx").
fn nombre_tarjeta(drm: &DrmDevice) -> String {
    use smithay::reexports::drm::Device as _;
    drm.get_driver()
        .map(|d| d.name().to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Con esto Mesa prepara la pantalla para pintarla con el procesador, aunque la
/// tarjeta tenga aceleración.
const SIN_GRAFICA: [&str; 2] = ["GBM_ALWAYS_SOFTWARE", "LIBGL_ALWAYS_SOFTWARE"];

/// Prepara la tarjeta y su "pintor". `con_procesador`: la gráfica no rinde con
/// el driver que tiene (o se ha elegido así) y Kaze junta las ventanas con el
/// procesador, como en una máquina virtual. Si eso no arranca, se usa la gráfica
/// como siempre: mejor lento que sin pantalla.
fn crear_pintor(
    fd: &DrmDeviceFd,
    con_procesador: bool,
) -> Result<(GbmDevice<DrmDeviceFd>, GlesRenderer), Box<dyn std::error::Error>> {
    if con_procesador {
        let puestas: Vec<&str> = SIN_GRAFICA.into_iter().filter(|v| std::env::var_os(v).is_none()).collect();
        for variable in &puestas {
            unsafe { std::env::set_var(variable, "1") };
        }
        let intento = GbmDevice::new(fd.clone())
            .map_err(Box::<dyn std::error::Error>::from)
            .and_then(|gbm| crear_renderer(&gbm).map(|renderer| (gbm, renderer)));
        // Lo de preparar la pantalla es solo para Kaze: que no lo hereden las apps
        if puestas.contains(&SIN_GRAFICA[0]) {
            unsafe { std::env::remove_var(SIN_GRAFICA[0]) };
        }
        match intento {
            Ok(pintor) => return Ok(pintor),
            Err(error) => {
                eprintln!("Kaze: no se puede pintar la pantalla con el procesador ({error}): se usa la gráfica");
                for variable in &puestas {
                    unsafe { std::env::remove_var(variable) };
                }
            }
        }
    }
    let gbm = GbmDevice::new(fd.clone())?;
    let renderer = crear_renderer(&gbm)?;
    Ok((gbm, renderer))
}

/// Crea el "pintor" de la GPU. Si la tarjeta no tiene aceleración, lo intenta por software.
fn crear_renderer(gbm: &GbmDevice<DrmDeviceFd>) -> Result<GlesRenderer, Box<dyn std::error::Error>> {
    let intentar = || -> Result<GlesRenderer, Box<dyn std::error::Error>> {
        let pantalla = unsafe { EGLDisplay::new(gbm.clone())? };
        let contexto = EGLContext::new(&pantalla)?;
        Ok(unsafe { GlesRenderer::new(contexto)? })
    };
    match intentar() {
        Ok(renderer) => Ok(renderer),
        Err(error) if std::env::var_os("LIBGL_ALWAYS_SOFTWARE").is_none() => {
            eprintln!("Kaze: la GPU no acelera ({error}); pintamos por software");
            unsafe { std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1") };
            intentar()
        }
        Err(error) => Err(error),
    }
}

/// Mira qué monitores hay enchufados y, si algo ha cambiado, lo reorganiza todo.
fn escanear(kaze: &mut Kaze) {
    let Some(s) = kaze.sesion.as_mut() else { return };
    let eventos = match s.escaner.scan_connectors(s.gestor.device()) {
        Ok(eventos) => eventos,
        Err(error) => {
            eprintln!("Kaze: no se pudieron leer los monitores: {error}");
            return;
        }
    };
    let mut cambios = false;
    for evento in eventos {
        match evento {
            DrmScanEvent::Connected { connector, crtc: Some(crtc) } => {
                if let Some(s) = kaze.sesion.as_mut() {
                    s.conectadas.retain(|(_, c)| *c != crtc);
                    s.conectadas.push((connector, crtc));
                }
                cambios = true;
            }
            DrmScanEvent::Disconnected { crtc: Some(crtc), .. } => {
                if let Some(s) = kaze.sesion.as_mut() {
                    s.conectadas.retain(|(_, c)| *c != crtc);
                }
                desconectar(kaze, crtc);
                cambios = true;
            }
            _ => {}
        }
    }
    if cambios {
        ajustar_pantallas(kaze);
    }
}

/// ¿Es la pantalla del propio portátil?
fn es_interna(conector: &connector::Info) -> bool {
    matches!(conector.interface(), connector::Interface::EmbeddedDisplayPort | connector::Interface::LVDS | connector::Interface::DSI)
}

/// El nombre de una conexión: "eDP-1", "HDMI-A-1"…
fn nombre_de(conector: &connector::Info) -> String {
    format!("{}-{}", conector.interface().as_str(), conector.interface_id())
}

/// Lo que dice el sistema de la tapa del portátil (al arrancar, antes de que avise el teclado).
fn tapa_cerrada_ahora() -> bool {
    let Ok(tapas) = std::fs::read_dir("/proc/acpi/button/lid") else { return false };
    tapas
        .flatten()
        .filter_map(|t| std::fs::read_to_string(t.path().join("state")).ok())
        .any(|estado| estado.contains("closed"))
}

/// El modo con el que un monitor se enciende si no se ha elegido otro: su
/// resolución preferida, a la frecuencia más alta que admita con ella (muchos
/// monitores de 144/240 Hz dicen que su modo "preferido" es el de 60 Hz).
fn modo_preferido(conector: &connector::Info) -> Option<ModoDrm> {
    let preferido = conector
        .modes()
        .iter()
        .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
        .or_else(|| conector.modes().first())
        .copied()?;
    mejor_modo(conector, preferido.size(), crate::pantalla::frecuencia_guardada()).or(Some(preferido))
}

/// El modo que le toca a un monitor: el elegido para él, si lo sigue admitiendo.
fn modo_elegido(conector: &connector::Info, disposicion: &Disposicion) -> Option<ModoDrm> {
    disposicion
        .modos
        .get(&nombre_de(conector))
        .and_then(|&(ancho, alto, hz)| mejor_modo(conector, (ancho as u16, alto as u16), hz))
        .or_else(|| modo_preferido(conector))
}

/// Para duplicar: la resolución más grande que admiten todas las pantallas.
fn resolucion_comun(conectores: &[&connector::Info]) -> Option<(u16, u16)> {
    let (primero, resto) = conectores.split_first()?;
    primero
        .modes()
        .iter()
        .map(|m| m.size())
        .filter(|tamano| resto.iter().all(|c| c.modes().iter().any(|m| m.size() == *tamano)))
        .max_by_key(|(ancho, alto)| *ancho as u32 * *alto as u32)
}

/// Deja las pantallas como toca: enciende y apaga las que diga el modo elegido
/// (ampliar, duplicar, solo una) y la tapa del portátil, pone a cada una su
/// resolución, las coloca en el escritorio y decide cuál es la principal. Se
/// llama cada vez que cambia algo: un monitor que se enchufa, la tapa, un ajuste.
pub fn ajustar_pantallas(kaze: &mut Kaze) {
    let antes = zonas_de_salidas(kaze);
    let Some(s) = kaze.sesion.as_mut() else { return };
    let conectadas: Vec<Conectada> = s
        .conectadas
        .iter()
        .map(|(c, _)| Conectada { nombre: nombre_de(c), interna: es_interna(c) })
        .collect();
    let clave = disposicion::clave(&conectadas);
    if clave != s.clave {
        s.disposicion = disposicion::cargar(&clave);
        s.clave = clave;
    }
    let deseadas = disposicion::encendidas(&conectadas, &s.disposicion.modo, s.tapa_cerrada);
    let duplicar = s.disposicion.modo == ModoPantallas::Duplicar && deseadas.len() > 1;

    // Primero se encienden las que faltan…
    let faltan: Vec<(connector::Info, crtc::Handle)> = s
        .conectadas
        .iter()
        .filter(|(c, crtc)| deseadas.contains(&nombre_de(c)) && !s.pantallas.iter().any(|p| p.crtc == *crtc))
        .cloned()
        .collect();
    for (conector, crtc) in faltan {
        conectar(kaze, conector, crtc);
    }

    // …se decide la principal y se lleva a ella la barra de tareas y compañía…
    let Some(s) = kaze.sesion.as_mut() else { return };
    let encendidas: Vec<Conectada> = s
        .pantallas
        .iter()
        .map(|p| Conectada { nombre: nombre_de(&p.conector), interna: es_interna(&p.conector) })
        .filter(|c| deseadas.contains(&c.nombre))
        .collect();
    kaze.pantalla.principal = disposicion::principal(&encendidas, s.disposicion.principal.as_deref());
    kaze.recolocar_capas();

    // …y después se apagan las que sobran
    let Some(s) = kaze.sesion.as_mut() else { return };
    let sobran: Vec<crtc::Handle> =
        s.pantallas.iter().filter(|p| !deseadas.contains(&nombre_de(&p.conector))).map(|p| p.crtc).collect();
    for crtc in sobran {
        if let Some(pantalla) = kaze.sesion.as_ref().and_then(|s| s.pantallas.iter().find(|p| p.crtc == crtc))
            && let Err(error) = pantalla.drm.with_compositor(|c| c.clear())
        {
            eprintln!("Kaze: no se pudo apagar {}: {error:?}", pantalla.salida.name());
        }
        desconectar(kaze, crtc);
    }

    // A cada una, su resolución
    let Some(s) = kaze.sesion.as_mut() else { return };
    let comun = duplicar
        .then(|| resolucion_comun(&s.pantallas.iter().map(|p| &p.conector).collect::<Vec<_>>()))
        .flatten();
    for i in 0..s.pantallas.len() {
        let conector = s.pantallas[i].conector.clone();
        let nuevo = match comun {
            Some(tamano) => mejor_modo(&conector, tamano, 0),
            None => modo_elegido(&conector, &s.disposicion),
        };
        let Some(nuevo) = nuevo else { continue };
        if s.pantallas[i].salida.current_mode() == Some(ModoSalida::from(nuevo)) {
            continue;
        }
        let pantalla = &mut s.pantallas[i];
        match pantalla.drm.use_mode::<_, KazeElemento>(nuevo, &mut s.renderer, &DrmOutputRenderElements::default()) {
            Ok(()) => pantalla.salida.change_current_state(Some(ModoSalida::from(nuevo)), None, None, None),
            Err(error) => eprintln!("Kaze: no se pudo cambiar la resolución de {}: {error:?}", pantalla.salida.name()),
        }
    }

    colocar_salidas(kaze);
    mudar_ventanas(kaze, &antes);
    kaze.meter_ventanas_en_pantalla();
    kaze.actualizar_modos();
    kaze.llevar_puntero_dentro();
    kaze.pedir_fotograma();
}

/// Dónde está cada pantalla encendida en el escritorio.
fn zonas_de_salidas(kaze: &Kaze) -> Vec<(String, Rectangle<i32, Logical>)> {
    kaze.space.outputs().filter_map(|s| Some((s.name(), kaze.space.output_geometry(s)?))).collect()
}

/// Tras mover, encender o apagar pantallas: cada ventana sigue en la suya, en el
/// mismo sitio; las de una pantalla que ya no está pasan a la principal. También
/// el sitio al que vuelven las maximizadas cuando se restauren.
fn mudar_ventanas(kaze: &mut Kaze, antes: &[(String, Rectangle<i32, Logical>)]) {
    let despues = zonas_de_salidas(kaze);
    if antes == despues.as_slice() || antes.is_empty() {
        return;
    }
    let principal = kaze.pantalla.principal.clone();
    let mudar = |zona: Rectangle<i32, Logical>| {
        let centro = zona.loc + Point::from((zona.size.w / 2, zona.size.h / 2));
        zona.loc + (disposicion::trasladar(centro, antes, &despues, principal.as_deref()) - centro)
    };
    let ventanas: Vec<_> = kaze.space.elements().cloned().collect();
    for ventana in ventanas {
        let Some(donde) = kaze.space.element_location(&ventana) else { continue };
        let nueva = mudar(Rectangle::new(donde, ventana.geometry().size));
        if nueva != donde {
            // Cada una en su orden: la que se estaba usando sigue encima
            kaze.space.relocate_element(&ventana, nueva);
        }
    }
    for (_, zona) in kaze.atajos.antes.iter_mut().chain(kaze.antes_completa.iter_mut()) {
        zona.loc = mudar(*zona);
    }
}

/// Enciende un monitor, con la resolución elegida para él (o la suya preferida).
fn conectar(kaze: &mut Kaze, conector: connector::Info, crtc: crtc::Handle) {
    let Some(s) = kaze.sesion.as_mut() else { return };
    let Some(modo) = modo_elegido(&conector, &s.disposicion) else { return };
    let nombre = nombre_de(&conector);
    let (ancho_mm, alto_mm) = conector.size().unwrap_or((0, 0));
    let salida = Output::new(
        nombre.clone(),
        PhysicalProperties {
            size: (ancho_mm as i32, alto_mm as i32).into(),
            subpixel: Subpixel::Unknown,
            make: "Kaze".into(),
            model: nombre.clone(),
            serial_number: "Unknown".into(),
        },
    );
    let modo_salida = ModoSalida::from(modo);
    salida.set_preferred(modo_salida);
    salida.change_current_state(
        Some(modo_salida),
        None,
        Some(Scale::Fractional(crate::pantalla::escala_guardada())),
        Some((0, 0).into()),
    );

    let planos = s.gestor.device().planes(&crtc).ok();
    let resultado = s.gestor.lock().initialize_output::<_, KazeElemento>(
        crtc,
        modo,
        &[conector.handle()],
        &salida,
        planos,
        &mut s.renderer,
        &DrmOutputRenderElements::default(),
    );
    let drm = match resultado {
        Ok(drm) => drm,
        Err(error) => {
            eprintln!("Kaze: no se pudo encender {nombre}: {error:?}");
            return;
        }
    };
    let global = salida.create_global::<Kaze>(&kaze.display_handle);
    let variable = variable_de(&drm, &conector);
    println!(
        "🖥  Monitor {nombre}: {}×{} a {} Hz{}",
        modo.size().0,
        modo.size().1,
        modo.vrefresh(),
        if variable == Variable::Si { " · admite frecuencia variable" } else { "" }
    );
    let formatos = if s.seguro { None } else { formatos_de(&drm, &s.renderer) };
    s.pantallas.push(Pantalla {
        crtc,
        conector,
        salida: salida.clone(),
        global: Some(global),
        drm,
        en_vuelo: false,
        enviado: Instant::now(),
        programado: None,
        coste: COSTE_INICIAL,
        repintar: (Id::new(), CommitCounter::default()),
        variable,
        a_su_ritmo: None,
        de_guardia: false,
        avisado: Instant::now(),
        directo: (false, Instant::now()),
        sin_directo: None,
        formatos,
    });
    kaze.space.map_output(&salida, (0, 0));
}

/// ¿Puede este monitor ir al ritmo del juego? Lo dice la tarjeta gráfica (depende
/// del monitor y también del cable).
fn variable_de(drm: &SalidaDrm, conector: &connector::Info) -> Variable {
    match drm.with_compositor(|c| c.vrr_supported(conector.handle())) {
        Ok(VrrSupport::Supported | VrrSupport::RequiresModeset) => Variable::Si,
        _ => Variable::No,
    }
}

/// Los formatos de imagen que se piden a las apps en este monitor: los que Kaze
/// sabe pintar y, por delante, los que además el monitor puede enseñar tal cual
/// (así un juego a pantalla completa va directo, sin que Kaze lo copie).
fn formatos_de(drm: &SalidaDrm, renderer: &GlesRenderer) -> Option<(DmabufFeedback, DmabufFeedback)> {
    let nodo = EGLDevice::device_for_display(renderer.egl_context().display()).ok()?.try_get_render_node().ok()??;
    let de_pintar = renderer.dmabuf_formats();
    let (del_monitor, tarjeta) = drm.with_compositor(|c| {
        let superficie = c.surface();
        let todos: FormatSet = superficie
            .plane_info()
            .formats
            .iter()
            .copied()
            .chain(superficie.planes().overlay.iter().flat_map(|plano| plano.formats.iter().copied()))
            .collect();
        // Solo los que Kaze también sabe pintar: si no puede ir directo, se pinta como siempre
        let comunes: FormatSet = todos.intersection(&de_pintar).copied().collect();
        (comunes, superficie.device_fd().dev_id())
    });
    let base = DmabufFeedbackBuilder::new(nodo.dev_id(), de_pintar);
    let normales = base.clone().build().ok()?;
    let directos = base.add_preference_tranche(tarjeta.ok()?, TrancheFlags::Scanout, del_monitor, 4u32..=6).build().ok()?;
    Some((normales, directos))
}

/// Hace que un monitor siga el ritmo de un juego (frecuencia variable) o, sin
/// juego, que vuelva a su frecuencia fija.
fn cambiar_ritmo(pantalla: &mut Pantalla, juego: Option<WlSurface>) {
    let nombre = pantalla.salida.name();
    let activar = juego.is_some();
    let resultado = pantalla.drm.with_compositor(|c| {
        // Con otro cambio a medias (de resolución, por ejemplo) se deja para el siguiente fotograma
        if c.surface().commit_pending() {
            return Ok(None);
        }
        c.use_vrr(activar).map_err(|error| format!("{error:?}"))?;
        // Si para cambiar hay que apagar la imagen un momento, mejor no: la
        // pantalla se quedaría en negro cada vez que se entra y se sale del juego
        if activar && c.surface().commit_pending() {
            let _ = c.use_vrr(false);
            return Ok(Some(false));
        }
        Ok::<_, String>(Some(true))
    });
    match resultado {
        Ok(None) => {}
        Ok(Some(true)) => {
            pantalla.a_su_ritmo = juego;
            if activar {
                println!("Kaze: {nombre}: el monitor va al ritmo del juego (frecuencia variable)");
            } else {
                println!("Kaze: {nombre}: el monitor vuelve a su frecuencia fija");
            }
        }
        Ok(Some(false)) => {
            pantalla.variable = Variable::Rechazada;
            println!("Kaze: {nombre}: la frecuencia variable solo se enciende apagando la imagen un momento; no se usa");
        }
        Err(error) => {
            pantalla.a_su_ritmo = None;
            if activar {
                pantalla.variable = Variable::Rechazada;
            }
            eprintln!("Kaze: {nombre}: la tarjeta gráfica no deja cambiar la frecuencia variable: {error}");
        }
    }
}

/// Se ha vuelto a encender la frecuencia variable en Configuración: los monitores
/// que la rechazaron tienen otra oportunidad.
pub fn reintentar_variable(kaze: &mut Kaze) {
    let Some(s) = kaze.sesion.as_mut() else { return };
    for pantalla in &mut s.pantallas {
        pantalla.variable = variable_de(&pantalla.drm, &pantalla.conector);
    }
}

/// El juego al que sigue un monitor ha mandado una imagen nueva: no se espera al
/// siguiente fotograma, el monitor la enseña en cuanto llega.
pub fn imagen_nueva(kaze: &mut Kaze, superficie: &WlSurface) {
    let manejador = kaze.handle.clone();
    let Some(s) = kaze.sesion.as_mut() else { return };
    for pantalla in &mut s.pantallas {
        if pantalla.en_vuelo || !pantalla.de_guardia || pantalla.a_su_ritmo.as_ref() != Some(superficie) {
            continue;
        }
        if let Some(token) = pantalla.programado.take() {
            manejador.remove(token);
        }
        pantalla.de_guardia = false;
        let crtc = pantalla.crtc;
        pantalla.programado = manejador
            .insert_source(Timer::immediate(), move |_, _, kaze| {
                pintar(kaze, crtc);
                TimeoutAction::Drop
            })
            .ok();
    }
}

/// Por qué el juego a pantalla completa no está yendo directo al monitor.
fn motivo_sin_directo(
    elementos: &[KazeElemento],
    estados: &RenderElementStates,
    juego: &WlSurface,
    salida: &Output,
) -> String {
    let estado = |elemento: &KazeElemento| {
        estados.element_render_state(elemento.id().clone()).map(|estado| estado.presentation_state)
    };
    let se_pinta =
        |elemento: &KazeElemento| matches!(estado(elemento), Some(RenderElementPresentationState::Rendering { .. }));
    let suyo = Id::from_wayland_resource(juego);
    let Some(posicion) = elementos.iter().position(|elemento| elemento.id() == &suyo) else {
        return "no se está viendo".into();
    };
    // Lo que Kaze tiene que pintar por encima obliga a juntarlo todo en una imagen
    let mut encima: Vec<String> =
        elementos[..posicion].iter().filter(|elemento| se_pinta(elemento)).map(|e| nombre_de_elemento(e, salida)).collect();
    encima.dedup();
    if !encima.is_empty() {
        return format!("tiene encima {}", encima.join(", "));
    }
    if elementos[posicion + 1..].iter().any(se_pinta) {
        return "no tapa la pantalla entera (se ve lo que hay detrás)".into();
    }
    match estado(&elementos[posicion]) {
        Some(RenderElementPresentationState::Rendering { reason: Some(RenderingReason::FormatUnsupported) }) => {
            "su imagen tiene un formato que el monitor no admite".into()
        }
        Some(RenderElementPresentationState::Rendering { reason: Some(RenderingReason::ScanoutFailed) }) => {
            "la tarjeta gráfica no ha aceptado su imagen tal cual".into()
        }
        Some(RenderElementPresentationState::Skipped) | None => "no se está viendo".into(),
        _ => "su imagen no es del tamaño o la forma de la pantalla".into(),
    }
}

/// Cómo se llama, para contarlo, algo que Kaze pinta encima de un juego.
fn nombre_de_elemento(elemento: &KazeElemento, salida: &Output) -> String {
    match elemento {
        KazeElemento::Cursor(_) => "el puntero".into(),
        KazeElemento::Ventana(_) => "otra ventana".into(),
        KazeElemento::Capa(_) => smithay::desktop::layer_map_for_output(salida)
            .layers()
            .find(|capa| &Id::from_wayland_resource(capa.wl_surface()) == elemento.id())
            .map(|capa| format!("«{}»", capa.namespace()))
            .unwrap_or_else(|| "un menú".into()),
        _ => "un efecto de Kaze".into(),
    }
}

/// Lo que se espera entre avisar de que una pantalla ya no está y quitarla del todo.
const DESPEDIDA: Duration = Duration::from_secs(10);

/// Un monitor desenchufado.
fn desconectar(kaze: &mut Kaze, crtc: crtc::Handle) {
    let Some(s) = kaze.sesion.as_mut() else { return };
    let Some(posicion) = s.pantallas.iter().position(|p| p.crtc == crtc) else { return };
    let mut pantalla = s.pantallas.remove(posicion);
    if let Some(token) = pantalla.programado.take() {
        kaze.handle.remove(token);
    }
    if let Some(global) = pantalla.global.take() {
        // Primero se avisa de que ya no está y solo al rato se quita del todo: una app
        // que estuviera enganchándose justo ahora se cerraría de golpe
        kaze.display_handle.disable_global::<Kaze>(global.clone());
        let _ = kaze.handle.insert_source(Timer::from_duration(DESPEDIDA), move |_, _, kaze| {
            kaze.display_handle.remove_global::<Kaze>(global.clone());
            TimeoutAction::Drop
        });
    }
    kaze.space.unmap_output(&pantalla.salida);
    println!("🖥  Monitor desconectado: {}", pantalla.salida.name());
}

/// Pone cada monitor en su sitio del escritorio: donde se haya elegido o, si no,
/// uno al lado de otro con el del portátil a la izquierda. Duplicando, todos
/// enseñan lo mismo.
pub fn colocar_salidas(kaze: &mut Kaze) {
    let Some(s) = kaze.sesion.as_ref() else { return };
    let duplicar = s.disposicion.modo == ModoPantallas::Duplicar;
    let pantallas: Vec<(Conectada, Size<i32, Logical>, Output)> = s
        .pantallas
        .iter()
        .filter_map(|p| {
            let modo = p.salida.current_mode()?;
            let escala = p.salida.current_scale().fractional_scale();
            let tamano = modo.size.to_f64().to_logical(escala).to_i32_round();
            Some((Conectada { nombre: nombre_de(&p.conector), interna: es_interna(&p.conector) }, tamano, p.salida.clone()))
        })
        .collect();
    let tamanos: Vec<(Conectada, Size<i32, Logical>)> = pantallas.iter().map(|(c, t, _)| (c.clone(), *t)).collect();
    let sitios = disposicion::colocar(&tamanos, &s.disposicion.posiciones);
    for (conectada, _, salida) in &pantallas {
        let donde = if duplicar {
            Point::from((0, 0))
        } else {
            sitios.iter().find(|(nombre, _)| nombre == &conectada.nombre).map(|(_, p)| *p).unwrap_or_default()
        };
        salida.change_current_state(None, None, None, Some(donde));
        kaze.space.map_output(salida, donde);
        smithay::desktop::layer_map_for_output(salida).arrange();
    }
}

/// La pantalla (encendida) con ese nombre; sin nombre, la principal.
fn indice_de(kaze: &Kaze, nombre: Option<&str>) -> Option<usize> {
    let s = kaze.sesion.as_ref()?;
    let buscada = nombre.map(str::to_string).or_else(|| kaze.pantalla.principal.clone());
    match buscada {
        Some(buscada) => s.pantallas.iter().position(|p| nombre_de(&p.conector) == buscada),
        None => (!s.pantallas.is_empty()).then_some(0),
    }
}

fn modos_de(conector: &connector::Info) -> Vec<Modo> {
    let mut modos: Vec<Modo> = conector
        .modes()
        .iter()
        .filter(|m| !m.flags().contains(ModeFlags::INTERLACE))
        .map(|m| Modo { ancho: m.size().0 as i32, alto: m.size().1 as i32 })
        .collect();
    modos.sort_by_key(|m| std::cmp::Reverse((m.ancho, m.alto)));
    modos.dedup();
    modos
}

fn frecuencias_de(conector: &connector::Info, tamano: (u16, u16)) -> Vec<i32> {
    let mut todas: Vec<i32> = conector
        .modes()
        .iter()
        .filter(|m| m.size() == tamano && !m.flags().contains(ModeFlags::INTERLACE))
        .map(|m| m.vrefresh() as i32)
        .collect();
    todas.sort_by_key(|hz| std::cmp::Reverse(*hz));
    todas.dedup();
    todas
}

/// Las resoluciones que admite el monitor principal.
pub fn modos(kaze: &Kaze) -> Option<Vec<Modo>> {
    let s = kaze.sesion.as_ref()?;
    Some(modos_de(&s.pantallas.get(indice_de(kaze, None)?)?.conector))
}

/// El modo de un monitor con ese tamaño: a la frecuencia pedida si la tiene (o la
/// más cercana) y, si no se pide ninguna (0), a la más alta.
fn mejor_modo(conector: &connector::Info, tamano: (u16, u16), hz: i32) -> Option<ModoDrm> {
    let validos = conector
        .modes()
        .iter()
        .filter(|m| m.size() == tamano && !m.flags().contains(ModeFlags::INTERLACE));
    if hz > 0 {
        validos.min_by_key(|m| ((m.vrefresh() as i32 - hz).abs(), std::cmp::Reverse(m.vrefresh()))).copied()
    } else {
        validos.max_by_key(|m| m.vrefresh()).copied()
    }
}

/// La frecuencia del monitor principal y las que admite con su resolución actual.
pub fn frecuencias(kaze: &Kaze) -> (i32, Vec<i32>) {
    let pantalla = kaze.sesion.as_ref().zip(indice_de(kaze, None)).and_then(|(s, i)| s.pantallas.get(i));
    let Some(pantalla) = pantalla else { return (0, Vec::new()) };
    let Some(actual) = pantalla.salida.current_mode() else { return (0, Vec::new()) };
    let tamano = (actual.size.w as u16, actual.size.h as u16);
    ((actual.refresh as f64 / 1000.0).round() as i32, frecuencias_de(&pantalla.conector, tamano))
}

/// Todas las pantallas enchufadas, para Configuración → Pantalla.
pub fn monitores(kaze: &Kaze) -> (Vec<InfoMonitor>, ModoPantallas) {
    let Some(s) = kaze.sesion.as_ref() else { return (Vec::new(), ModoPantallas::default()) };
    let lista = s
        .conectadas
        .iter()
        .map(|(conector, crtc)| {
            let nombre = nombre_de(conector);
            let encendida = s.pantallas.iter().find(|p| p.crtc == *crtc);
            let modo = encendida
                .and_then(|p| p.salida.current_mode())
                .map(|m| (m.size.w as u16, m.size.h as u16, (m.refresh as f64 / 1000.0).round() as i32))
                .or_else(|| modo_elegido(conector, &s.disposicion).map(|m| (m.size().0, m.size().1, m.vrefresh() as i32)))
                .unwrap_or((0, 0, 0));
            let zona = encendida.and_then(|p| kaze.space.output_geometry(&p.salida)).unwrap_or_default();
            InfoMonitor {
                interna: es_interna(conector),
                encendida: encendida.is_some(),
                principal: kaze.pantalla.principal.as_deref() == Some(nombre.as_str()),
                x: zona.loc.x,
                y: zona.loc.y,
                ancho: zona.size.w,
                alto: zona.size.h,
                actual: Modo { ancho: modo.0 as i32, alto: modo.1 as i32 },
                modos: modos_de(conector),
                frecuencia: modo.2,
                frecuencias: frecuencias_de(conector, (modo.0, modo.1)),
                variable: encendida.map(|p| p.variable).unwrap_or_default(),
                nombre,
            }
        })
        .collect();
    (lista, s.disposicion.modo.clone())
}

/// Cambia la resolución de un monitor (sin nombre, el principal) y la recuerda.
/// Con `hz`, también su frecuencia; sin ella se queda la que tuviera elegida.
pub fn cambiar_modo(kaze: &mut Kaze, pantalla: Option<&str>, modo: Modo, hz: Option<i32>) {
    let Some(indice) = indice_de(kaze, pantalla) else { return };
    let Some(s) = kaze.sesion.as_mut() else { return };
    let conector = &s.pantallas[indice].conector;
    if mejor_modo(conector, (modo.ancho as u16, modo.alto as u16), 0).is_none() {
        return;
    }
    let nombre = nombre_de(conector);
    let anterior = s.disposicion.modos.get(&nombre).map(|m| m.2).unwrap_or_else(crate::pantalla::frecuencia_guardada);
    s.disposicion.modos.insert(nombre, (modo.ancho, modo.alto, hz.unwrap_or(anterior)));
    disposicion::guardar(&s.clave, &s.disposicion);
    ajustar_pantallas(kaze);
}

/// Qué hacer con varias pantallas: ampliar, duplicar o usar solo una.
pub fn cambiar_modo_pantallas(kaze: &mut Kaze, modo: ModoPantallas) {
    let Some(s) = kaze.sesion.as_mut() else { return };
    if let ModoPantallas::Solo { pantalla } = &modo
        && !s.conectadas.iter().any(|(c, _)| &nombre_de(c) == pantalla)
    {
        return;
    }
    s.disposicion.modo = modo;
    disposicion::guardar(&s.clave, &s.disposicion);
    ajustar_pantallas(kaze);
}

/// Coloca las pantallas donde se ha pedido (si la colocación vale) y elige la principal.
pub fn colocar_pantallas(kaze: &mut Kaze, posiciones: Vec<(String, i32, i32)>, principal: Option<String>) {
    let Some(s) = kaze.sesion.as_mut() else { return };
    let zonas: Option<Vec<Rectangle<i32, Logical>>> = s
        .pantallas
        .iter()
        .map(|p| {
            let (_, x, y) = posiciones.iter().find(|(nombre, _, _)| nombre == &nombre_de(&p.conector))?;
            let modo = p.salida.current_mode()?;
            let tamano = modo.size.to_f64().to_logical(p.salida.current_scale().fractional_scale()).to_i32_round();
            Some(Rectangle::new(Point::from((*x, *y)), tamano))
        })
        .collect();
    if let Some(zonas) = zonas
        && disposicion::colocacion_valida(&zonas)
    {
        for (nombre, x, y) in posiciones {
            s.disposicion.posiciones.insert(nombre, (x, y));
        }
    }
    if let Some(principal) = principal
        && s.conectadas.iter().any(|(c, _)| nombre_de(c) == principal)
    {
        s.disposicion.principal = Some(principal);
    }
    disposicion::guardar(&s.clave, &s.disposicion);
    ajustar_pantallas(kaze);
}

/// La tapa del portátil se ha abierto o cerrado.
fn tapa(kaze: &mut Kaze, cerrada: bool) {
    if let Some(s) = kaze.sesion.as_mut() {
        s.tapa_cerrada = cerrada;
    }
    ajustar_pantallas(kaze);
}

/// Hay algo que pintar: programamos un fotograma en cada monitor que esté libre.
pub fn despertar(kaze: &mut Kaze) {
    let manejador = kaze.handle.clone();
    let Some(s) = kaze.sesion.as_mut() else { return };
    if !s.activa || s.apagadas {
        return;
    }
    // Un monitor que no ha avisado de su último fotograma en mucho rato ya no va a
    // avisar (pasa al suspender el equipo justo entonces): sin esto, la pantalla
    // se quedaría congelada o en negro para siempre
    if s.pantallas.iter().any(|p| p.en_vuelo && p.enviado.elapsed() > FOTOGRAMA_PERDIDO) {
        recuperar(kaze, "un fotograma no llegó al monitor");
        return;
    }
    for pantalla in &mut s.pantallas {
        if pantalla.en_vuelo || pantalla.programado.is_some() {
            continue;
        }
        let crtc = pantalla.crtc;
        pantalla.programado = manejador
            .insert_source(Timer::immediate(), move |_, _, kaze| {
                pintar(kaze, crtc);
                TimeoutAction::Drop
            })
            .ok();
    }
}

/// Deja las pantallas listas para volver a pintar desde cero: al despertar el
/// equipo de la suspensión, o si un monitor se ha quedado sin contestar. La
/// tarjeta puede haber perdido lo que tenía puesto, así que se le vuelve a dar
/// todo y el siguiente fotograma se pinta entero.
pub fn recuperar(kaze: &mut Kaze, motivo: &str) {
    let manejador = kaze.handle.clone();
    let Some(s) = kaze.sesion.as_mut() else { return };
    if !s.activa {
        return;
    }
    println!("Kaze: recuperando la pantalla ({motivo})");
    for pantalla in &mut s.pantallas {
        if let Some(token) = pantalla.programado.take() {
            manejador.remove(token);
        }
        if pantalla.en_vuelo {
            let _ = pantalla.drm.frame_submitted();
            pantalla.en_vuelo = false;
        }
    }
    let reactivada = s.gestor.lock().activate(false);
    if let Err(error) = reactivada {
        eprintln!("Kaze: no se pudo reactivar la pantalla: {error:?}");
        if let Err(error) = s.gestor.device_mut().reset_state() {
            eprintln!("Kaze: no se pudo reiniciar la tarjeta gráfica: {error:?}");
        }
    }
    for pantalla in &mut s.pantallas {
        pantalla.drm.reset_buffers();
    }
    s.apagadas = false;
    kaze.energia.apagada = false;
    kaze.bloqueo.ultima_actividad = Instant::now();
    kaze.pedir_fotograma();
}

/// Apaga los monitores (sin señal, como al suspender la pantalla en Windows).
pub fn apagar_pantallas(kaze: &mut Kaze) {
    let manejador = kaze.handle.clone();
    let Some(s) = kaze.sesion.as_mut() else { return };
    s.apagadas = true;
    if !s.activa {
        return;
    }
    for pantalla in &mut s.pantallas {
        if let Some(token) = pantalla.programado.take() {
            manejador.remove(token);
        }
        if let Err(error) = pantalla.drm.with_compositor(|c| c.clear()) {
            eprintln!("Kaze: no se pudo apagar {}: {error:?}", pantalla.salida.name());
        }
        pantalla.en_vuelo = false;
    }
    println!("Kaze: pantalla apagada (sin usar el equipo)");
}

/// Vuelve a encender los monitores: el siguiente fotograma se pinta entero.
pub fn encender_pantallas(kaze: &mut Kaze) {
    let Some(s) = kaze.sesion.as_mut() else { return };
    s.apagadas = false;
    for pantalla in &mut s.pantallas {
        pantalla.drm.reset_buffers();
    }
    println!("Kaze: pantalla encendida");
}

/// Lo que se supone que cuesta pintar un fotograma hasta que se ha medido.
const COSTE_INICIAL: Duration = Duration::from_millis(3);
/// Colchón entre acabar de pintar y el momento en que el monitor coge la imagen.
const MARGEN: Duration = Duration::from_millis(1);

/// Lo que dura un fotograma en un monitor (16,7 ms a 60 Hz).
fn duracion_fotograma(salida: &Output) -> Duration {
    let refresco = salida.current_mode().map(|m| m.refresh).unwrap_or(60_000).max(1);
    Duration::from_micros(1_000_000_000 / refresco as u64)
}

/// Pinta un fotograma en un monitor.
fn pintar(kaze: &mut Kaze, crtc: crtc::Handle) {
    // Sacamos la sesión mientras pintamos (y la devolvemos al final)
    let Some(mut s) = kaze.sesion.take() else { return };
    let Some(indice) = s.pantallas.iter().position(|p| p.crtc == crtc) else {
        kaze.sesion = Some(s);
        return;
    };
    s.pantallas[indice].programado = None;
    s.pantallas[indice].de_guardia = false;
    if !s.activa || s.apagadas || s.pantallas[indice].en_vuelo || !kaze.hay_que_dibujar() {
        kaze.sesion = Some(s);
        return;
    }

    let empieza = Instant::now();
    kaze.preparar_fotograma();
    let salida = s.pantallas[indice].salida.clone();
    let mut elementos = kaze.elementos_salida(&mut s.renderer, &salida);
    let juego = if s.seguro { None } else { kaze.juego_completo_en(&salida).and_then(|juego| juego.superficie()) };
    // Un juego que tapa la pantalla entera: lo de debajo no se ve y sobra (con el
    // fondo o las ventanas de detrás en la lista, nunca iría directo al monitor)
    let mut fondo = KAZE_FONDO;
    if kaze.pantalla.directo
        && let Some(juego) = &juego
        && let Some(modo) = salida.current_mode()
    {
        let suyo = Id::from_wayland_resource(juego);
        let escala = smithay::utils::Scale::from(salida.current_scale().fractional_scale());
        let entera = smithay::utils::Rectangle::from_size(modo.size);
        let tapa = elementos.iter().position(|elemento| {
            elemento.id() == &suyo && elemento.alpha() >= 1.0 && elemento.geometry(escala).contains_rect(entera)
        });
        if let Some(posicion) = tapa {
            elementos.truncate(posicion + 1);
            fondo = [0.0, 0.0, 0.0, 1.0];
        }
    }
    let pantalla = &mut s.pantallas[indice];
    // Con un juego a pantalla completa, el monitor va a su ritmo (si sabe y se quiere)
    let a_su_ritmo = juego.clone().filter(|_| kaze.pantalla.variable && pantalla.variable == Variable::Si);
    if a_su_ritmo != pantalla.a_su_ritmo {
        cambiar_ritmo(pantalla, a_su_ritmo);
    }
    if s.seguro && let Some(modo) = salida.current_mode() {
        // Justo debajo del puntero: una capa transparente del tamaño de la pantalla
        // que cuenta como "cambiada" en cada fotograma, así se repinta todo entero
        pantalla.repintar.1.increment();
        let capa = SolidColorRenderElement::new(
            pantalla.repintar.0.clone(),
            smithay::utils::Rectangle::from_size(modo.size),
            pantalla.repintar.1,
            [0.0, 0.0, 0.0, 0.0],
            Kind::Unspecified,
        );
        let tras_puntero = elementos
            .iter()
            .position(|e| !matches!(e, KazeElemento::Cursor(_)))
            .unwrap_or(elementos.len());
        elementos.insert(tras_puntero, KazeElemento::Repintar(capa));
    }
    let mut reiniciar = false;
    let mut pintada = false;
    let opciones = if s.seguro {
        // Todo en una sola imagen, menos el puntero: va en su propia capa del monitor,
        // así en una máquina virtual lo pinta tu ordenador (uno solo y sin retraso)
        FrameFlags::ALLOW_CURSOR_PLANE_SCANOUT
    } else if kaze.pantalla.directo && juego.is_some() {
        // La imagen del juego puede ir directa aunque no tenga el mismo formato que
        // la que pinta Kaze (casi nunca lo tiene)
        FrameFlags::DEFAULT | FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY
    } else if kaze.pantalla.directo {
        FrameFlags::DEFAULT
    } else {
        // Apagado en Configuración → Juegos: todo pasa por Kaze, menos el puntero
        FrameFlags::ALLOW_CURSOR_PLANE_SCANOUT
    };
    let mut esperar_gpu = false;
    let mut estados = None;
    let hay_cambios = match pantalla
        .drm
        .render_frame(&mut s.renderer, &elementos, fondo, opciones)
    {
        Ok(resultado) => {
            // Antes de mandar la imagen al monitor, hay que esperar a que la GPU (o el
            // procesador, si se pinta por software) haya terminado de dibujarla. Si no,
            // el monitor enseña una imagen a medias: trozos negros o de fotogramas viejos.
            if resultado.needs_sync() {
                if let PrimaryPlaneElement::Swapchain(principal) = &resultado.primary_element
                    && let Err(error) = principal.sync.wait()
                {
                    eprintln!("Kaze: no se pudo esperar a la GPU: {error:?}");
                }
                esperar_gpu = true;
            }
            // ¿Va lo de pantalla completa directo al monitor? Se cuenta cuando cambia
            let directo = matches!(resultado.primary_element, PrimaryPlaneElement::Element(_));
            if directo != pantalla.directo.0 && pantalla.directo.1.elapsed() > Duration::from_secs(1) {
                pantalla.directo = (directo, Instant::now());
                if directo {
                    println!("Kaze: {}: lo que está a pantalla completa va directo al monitor", salida.name());
                } else {
                    println!("Kaze: {}: la imagen vuelve a pasar por Kaze", salida.name());
                }
            }
            // Un juego que lleva un rato sin poder ir directo: se cuenta por qué (una vez)
            match &juego {
                Some(juego) if !directo && kaze.pantalla.directo => {
                    let (desde, contado) = pantalla.sin_directo.get_or_insert((Instant::now(), false));
                    if !*contado && desde.elapsed() > Duration::from_secs(5) {
                        *contado = true;
                        println!(
                            "Kaze: {}: el juego no va directo al monitor: {}",
                            salida.name(),
                            motivo_sin_directo(&elementos, &resultado.states, juego, &salida)
                        );
                    }
                }
                _ => pantalla.sin_directo = None,
            }
            let hay_cambios = !resultado.is_empty;
            estados = Some(resultado.states);
            hay_cambios
        }
        Err(error) => {
            // Suele pasar al volver de otra terminal: la tarjeta quedó como la dejó otro programa
            eprintln!("Kaze: no se pudo pintar {}: {error:?}", salida.name());
            reiniciar = true;
            false
        }
    };
    if esperar_gpu {
        // Por si la GPU no sabe avisar de cuándo acaba: esperamos a que termine del todo
        let _ = s.renderer.with_context(|gl| unsafe { gl.Finish() });
    }
    if hay_cambios {
        match pantalla.drm.queue_frame(()) {
            Ok(()) => {
                pintada = true;
                pantalla.en_vuelo = true;
                pantalla.enviado = Instant::now();
            }
            Err(error) => eprintln!("Kaze: no se pudo mandar el fotograma a {}: {error:?}", salida.name()),
        }
    }
    // Sube enseguida si un fotograma cuesta más y baja poco a poco
    pantalla.coste = empieza.elapsed().max(pantalla.coste.mul_f64(0.9));
    let enviado = pantalla.en_vuelo;
    let coste = pantalla.coste;
    if pintada {
        kaze.efectos.imagen_pintada();
    }
    let al_ritmo = pantalla.a_su_ritmo.is_some();
    let avisado = pantalla.avisado;
    let formatos = pantalla.formatos.clone().filter(|_| kaze.pantalla.directo);
    if reiniciar && let Err(error) = s.gestor.device_mut().reset_state() {
        eprintln!("Kaze: no se pudo reiniciar la tarjeta gráfica: {error:?}");
    }
    kaze.sesion = Some(s);
    if pintada {
        kaze.vigilar_coste(coste, juego.is_some());
    }

    if enviado {
        // Las apps ya pueden preparar su siguiente fotograma mientras el monitor muestra este
        kaze.enviar_fotogramas(&salida);
        if let (Some(estados), Some((normales, directos))) = (&estados, &formatos) {
            kaze.pedir_formatos(&salida, estados, normales, directos);
        }
        if let Some(p) = kaze.sesion.as_mut().and_then(|s| s.pantallas.iter_mut().find(|p| p.crtc == crtc)) {
            p.avisado = Instant::now();
        }
    } else {
        // Nada nuevo: dentro de un fotograma avisamos a las apps y volvemos a mirar.
        // Al ritmo de un juego se puede haber pintado antes de tiempo (al llegar su
        // imagen): el aviso sigue tocando un fotograma después del anterior
        let mut duracion = duracion_fotograma(&salida);
        if al_ritmo {
            duracion = duracion.saturating_sub(avisado.elapsed());
        }
        let token = kaze
            .handle
            .insert_source(Timer::from_duration(duracion), move |_, _, kaze| {
                if let Some(p) = kaze.sesion.as_mut().and_then(|s| s.pantallas.iter_mut().find(|p| p.crtc == crtc)) {
                    p.programado = None;
                    p.de_guardia = false;
                    p.avisado = Instant::now();
                }
                kaze.enviar_fotogramas(&salida);
                if kaze.hay_que_dibujar() {
                    pintar(kaze, crtc);
                }
                let _ = kaze.display_handle.flush_clients();
                TimeoutAction::Drop
            })
            .ok();
        if let Some(p) = kaze.sesion.as_mut().and_then(|s| s.pantallas.iter_mut().find(|p| p.crtc == crtc)) {
            p.programado = token;
            p.de_guardia = true;
        }
    }
    kaze.despues_de_pintar();
}

/// El monitor ha mostrado nuestro fotograma: si sigue habiendo cambios, preparamos el siguiente.
fn vblank(kaze: &mut Kaze, crtc: crtc::Handle) {
    let manejador = kaze.handle.clone();
    let seguir = kaze.hay_que_dibujar();
    let Some(s) = kaze.sesion.as_mut() else { return };
    let Some(pantalla) = s.pantallas.iter_mut().find(|p| p.crtc == crtc) else { return };
    if let Err(error) = pantalla.drm.frame_submitted() {
        eprintln!("Kaze: aviso del monitor: {error:?}");
    }
    pantalla.en_vuelo = false;
    if seguir && pantalla.programado.is_none() {
        // Esperamos un poco antes de pintar: así las apps tienen tiempo de mandarnos
        // su imagen nueva y sale en este mismo fotograma (menos retardo). Pero
        // dejando sitio a lo que cuesta pintar: en un monitor de 240 Hz un
        // fotograma dura 4 ms, y llegar tarde es enseñarlo un fotograma después.
        let fotograma = duracion_fotograma(&pantalla.salida);
        let mut espera = fotograma.saturating_sub(pantalla.coste.mul_f64(1.5) + MARGEN).min(fotograma.mul_f64(0.6));
        if pantalla.a_su_ritmo.is_some() {
            // Al ritmo del juego no hay compás que esperar: lo que haya, sale ya
            espera = Duration::ZERO;
        }
        pantalla.programado = manejador
            .insert_source(Timer::from_duration(espera), move |_, _, kaze| {
                pintar(kaze, crtc);
                TimeoutAction::Drop
            })
            .ok();
    }
}

/// Cambiar de terminal (Ctrl+Alt+F1…F12).
pub fn cambiar_terminal(kaze: &mut Kaze, numero: i32) {
    if let Some(s) = kaze.sesion.as_mut()
        && let Err(error) = s.sesion.change_vt(numero)
    {
        eprintln!("Kaze: no se pudo cambiar a la terminal {numero}: {error}");
    }
}

/// Las luces del teclado (Bloq Mayús, Bloq Num) siguen lo que pasa.
pub fn luces_teclado(kaze: &mut Kaze, luces: LedState) {
    let Some(s) = kaze.sesion.as_mut() else { return };
    for dispositivo in &mut s.dispositivos {
        if dispositivo.has_capability(DeviceCapability::Keyboard) {
            dispositivo.led_update(luces.into());
        }
    }
}

// ───────────────────────── Ratón y touchpad ─────────────────────────

fn archivo_entrada() -> Option<std::path::PathBuf> {
    Some(crate::fondo::carpeta_config()?.join("entrada.json"))
}

/// Los ajustes de ratón y touchpad guardados (o los de serie).
pub fn entrada_guardada() -> Entrada {
    archivo_entrada()
        .and_then(|ruta| std::fs::read_to_string(ruta).ok())
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default()
}

fn guardar_entrada(entrada: &Entrada) {
    let Some(ruta) = archivo_entrada() else { return };
    if let Some(carpeta) = ruta.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    if let Ok(texto) = serde_json::to_string_pretty(entrada) {
        let _ = std::fs::write(ruta, texto);
    }
}

/// ¿Es un touchpad? (los touchpads se pueden "tocar para hacer clic")
fn es_touchpad(dispositivo: &smithay::reexports::input::Device) -> bool {
    dispositivo.config_tap_finger_count() > 0
}

/// Aplica los ajustes a un ratón o touchpad.
fn aplicar_ajustes(dispositivo: &mut smithay::reexports::input::Device, entrada: &Entrada) {
    if !dispositivo.has_capability(DeviceCapability::Pointer) {
        return;
    }
    let _ = dispositivo.config_left_handed_set(entrada.zurdo);
    if es_touchpad(dispositivo) {
        let _ = dispositivo.config_tap_set_enabled(entrada.toque_para_clic);
        let _ = dispositivo.config_scroll_set_natural_scroll_enabled(entrada.natural_touchpad);
        let _ = dispositivo.config_dwt_set_enabled(entrada.ignorar_al_escribir);
        let _ = dispositivo.config_accel_set_speed(entrada.velocidad_touchpad.clamp(-1.0, 1.0));
    } else {
        let _ = dispositivo.config_scroll_set_natural_scroll_enabled(entrada.natural_raton);
        let _ = dispositivo.config_accel_set_speed(entrada.velocidad_raton.clamp(-1.0, 1.0));
        let perfil = if entrada.aceleracion_raton { AccelProfile::Adaptive } else { AccelProfile::Flat };
        let _ = dispositivo.config_accel_set_profile(perfil);
    }
}

impl Kaze {
    /// Nuevos ajustes de ratón y touchpad: se guardan y se aplican al momento.
    pub fn cambiar_entrada(&mut self, entrada: Entrada) {
        guardar_entrada(&entrada);
        if let Some(s) = self.sesion.as_mut() {
            for dispositivo in &mut s.dispositivos {
                aplicar_ajustes(dispositivo, &entrada);
            }
        }
        self.entrada = entrada;
    }
}
