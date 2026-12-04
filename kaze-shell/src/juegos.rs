//! Juegos: el contador de FPS, el límite de fotogramas, el modo Rendimiento
//! mientras juegas y los iconos de los juegos en la barra de tareas.
//!
//! El contador y el límite los pone MangoHud, que se carga dentro de cada juego.
//! Los lanzadores de juegos (Steam, Heroic…) son apps de Flatpak, así que hay
//! tres cosas que dejarles preparadas: la pieza de MangoHud que corresponde a su
//! versión, el permiso para que se cargue en los juegos y un archivo con lo que
//! tiene que enseñar. De todo eso se encarga Kaze: en Configuración solo hay un
//! interruptor.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::{gio, glib, prelude::*};
use serde::{Deserialize, Serialize};

use crate::{
    centro::servicios,
    widgets::pagina::{izquierda, nota, titulo},
};

/// Los lanzadores de juegos que conocemos (apps de Flatpak).
const LANZADORES: [(&str, &str); 4] = [
    ("com.valvesoftware.Steam", "Steam"),
    ("com.heroicgameslauncher.hgl", "Heroic"),
    ("net.lutris.Lutris", "Lutris"),
    ("com.usebottles.bottles", "Bottles"),
];
const STEAM: &str = "com.valvesoftware.Steam";
/// La pieza de MangoHud para las apps de Flatpak (hay una por versión de la plataforma).
const CAPA: &str = "org.freedesktop.Platform.VulkanLayer.MangoHud";
const PLATAFORMA: &str = "org.freedesktop.Platform";
const LIMITES: [(u32, &str); 6] = [(0, "Sin límite"), (60, "60"), (90, "90"), (120, "120"), (144, "144"), (240, "240")];

/// Cuánto enseña el contador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Detalle {
    /// Solo el número
    Fps,
    /// FPS, la gráfica de fotogramas y cuánto trabajan procesador y gráfica
    #[default]
    Normal,
    /// Además, temperaturas y memoria
    Completo,
}

/// Lo que se guarda en `~/.config/kaze/juegos.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    pub contador: bool,
    pub detalle: Detalle,
    /// Fotogramas por segundo como mucho (0: sin límite)
    pub limite: u32,
    /// Poner el equipo en modo Rendimiento mientras hay un juego delante
    pub rendimiento: bool,
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes { contador: false, detalle: Detalle::default(), limite: 0, rendimiento: true }
    }
}

impl Ajustes {
    /// ¿Hay que cargar MangoHud en los juegos?
    fn hace_falta(&self) -> bool {
        self.contador || self.limite > 0
    }
}

fn archivo_ajustes() -> PathBuf {
    kaze_ui::sistema::carpeta_config().join("juegos.json")
}

pub fn leer_ajustes() -> Ajustes {
    std::fs::read_to_string(archivo_ajustes())
        .ok()
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default()
}

fn guardar_ajustes(ajustes: &Ajustes) {
    let archivo = archivo_ajustes();
    if let Some(carpeta) = archivo.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    if let Ok(texto) = serde_json::to_string_pretty(ajustes) {
        let _ = std::fs::write(archivo, texto);
    }
}

/// Lo que se le dice a MangoHud.
pub fn texto_config(ajustes: &Ajustes) -> String {
    let mut lineas = vec![
        "# Lo escribe Kaze (Configuración → Juegos): lo que cambies aquí se pierde".to_string(),
        "position=top-right".into(),
        "round_corners=8".into(),
        "background_alpha=0.4".into(),
        "font_size=20".into(),
        format!("fps_limit={}", ajustes.limite),
    ];
    if !ajustes.contador {
        lineas.push("no_display".into());
    }
    let datos: &[&str] = match ajustes.detalle {
        Detalle::Fps => &["fps_only"],
        Detalle::Normal => &["fps", "frame_timing", "cpu_stats", "gpu_stats"],
        Detalle::Completo => {
            &["fps", "frametime", "frame_timing", "cpu_stats", "cpu_temp", "gpu_stats", "gpu_temp", "ram", "vram"]
        }
    };
    lineas.extend(datos.iter().map(|dato| dato.to_string()));
    lineas.join("\n") + "\n"
}

/// Los permisos de una app de Flatpak (su archivo de `overrides`), con MangoHud
/// puesto o quitado. Lo demás que hubiera se queda como estaba.
pub fn permisos_con(texto: &str, activo: bool, config: &str) -> String {
    let permisos = glib::KeyFile::new();
    let _ = permisos.load_from_data(texto, glib::KeyFileFlags::KEEP_COMMENTS);
    if activo {
        permisos.set_string("Environment", "MANGOHUD", "1");
    } else {
        let _ = permisos.remove_key("Environment", "MANGOHUD");
    }
    // El archivo de Kaze manda siempre: con el contador apagado dice que no se
    // enseñe, también en los juegos que lo cargan por su cuenta
    permisos.set_string("Environment", "MANGOHUD_CONFIGFILE", config);
    permisos.to_data().to_string()
}

/// "runtime=org.freedesktop.Platform/x86_64/24.08" → ("org.freedesktop.Platform", "24.08")
pub fn plataforma_de(metadatos: &str) -> Option<(String, String)> {
    let linea = metadatos.lines().find_map(|linea| linea.trim().strip_prefix("runtime="))?;
    let mut partes = linea.split('/');
    let (nombre, _, rama) = (partes.next()?, partes.next()?, partes.next()?);
    Some((nombre.to_string(), rama.to_string()))
}

/// Las dos instalaciones de Flatpak: la del sistema y la del usuario.
fn instalaciones() -> [(PathBuf, bool); 2] {
    [(PathBuf::from("/var/lib/flatpak"), false), (glib::user_data_dir().join("flatpak"), true)]
}

#[derive(Debug, Clone, PartialEq)]
struct Lanzador {
    id: &'static str,
    nombre: &'static str,
    de_usuario: bool,
    /// La versión de su plataforma, si es la que tiene pieza de MangoHud
    rama: Option<String>,
}

fn lanzadores() -> Vec<Lanzador> {
    let mut lista = Vec::new();
    for (id, nombre) in LANZADORES {
        for (base, de_usuario) in instalaciones() {
            let Ok(metadatos) = std::fs::read_to_string(base.join("app").join(id).join("current/active/metadata")) else {
                continue;
            };
            let rama = plataforma_de(&metadatos).filter(|(plataforma, _)| plataforma == PLATAFORMA).map(|(_, rama)| rama);
            lista.push(Lanzador { id, nombre, de_usuario, rama });
            break;
        }
    }
    lista
}

fn capa_instalada(rama: &str) -> bool {
    instalaciones().iter().any(|(base, _)| base.join("runtime").join(CAPA).join("x86_64").join(rama).exists())
}

fn archivo_config(id: &str) -> PathBuf {
    glib::home_dir().join(".var/app").join(id).join("config/MangoHud/kaze.conf")
}

fn escribir_si_cambia(archivo: &Path, texto: &str) {
    if std::fs::read_to_string(archivo).is_ok_and(|actual| actual == texto) {
        return;
    }
    if let Some(carpeta) = archivo.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    if let Err(error) = std::fs::write(archivo, texto) {
        eprintln!("Kaze: no se pudo escribir {}: {error}", archivo.display());
    }
}

/// Deja a los lanzadores con lo elegido: el archivo de MangoHud y sus permisos.
fn preparar(ajustes: &Ajustes, lanzadores: &[Lanzador]) {
    let config = texto_config(ajustes);
    for lanzador in lanzadores {
        let archivo = archivo_config(lanzador.id);
        escribir_si_cambia(&archivo, &config);
        let permisos = glib::user_data_dir().join("flatpak/overrides").join(lanzador.id);
        let antes = std::fs::read_to_string(&permisos).unwrap_or_default();
        escribir_si_cambia(&permisos, &permisos_con(&antes, ajustes.hace_falta(), &archivo.to_string_lossy()));
    }
}

/// Instala la pieza de MangoHud de los lanzadores que no la tengan. Devuelve
/// el primer error, si lo hay.
async fn instalar_capas(lanzadores: &[Lanzador]) -> Result<(), String> {
    let mut hechas: Vec<String> = Vec::new();
    for lanzador in lanzadores {
        let Some(rama) = &lanzador.rama else { continue };
        if hechas.contains(rama) || capa_instalada(rama) {
            continue;
        }
        hechas.push(rama.clone());
        let donde = if lanzador.de_usuario { "--user" } else { "--system" };
        let pieza = format!("{CAPA}//{rama}");
        servicios::ejecutar_con_tiempo(&["flatpak", "install", donde, "--noninteractive", "-y", "flathub", &pieza], 300)
            .await
            .map_err(|error| format!("No se pudo instalar el contador para {}: {error}", lanzador.nombre))?;
    }
    Ok(())
}

async fn abiertos() -> Vec<String> {
    servicios::ejecutar_con_tiempo(&["flatpak", "ps", "--columns=application"], 4)
        .await
        .map(|texto| texto.lines().map(|linea| linea.trim().to_string()).collect())
        .unwrap_or_default()
}

/// Al arrancar: si ya se eligió algo en Configuración → Juegos, se deja todo
/// como toca (por si el lanzador se instaló o se actualizó después).
pub fn al_arrancar() {
    if !archivo_ajustes().exists() {
        return;
    }
    glib::timeout_add_seconds_local_once(20, || {
        let ajustes = leer_ajustes();
        let lanzadores = lanzadores();
        preparar(&ajustes, &lanzadores);
        if ajustes.hace_falta() {
            glib::spawn_future_local(async move {
                if let Err(error) = instalar_capas(&lanzadores).await {
                    eprintln!("Kaze: {error}");
                }
            });
        }
    });
}

// ───────────────────────────── Mientras juegas ─────────────────────────────

type Retenido = (gio::DBusConnection, &'static str, &'static str, &'static str, u32);

thread_local! {
    static JUGANDO: Cell<bool> = const { Cell::new(false) };
    /// El modo Rendimiento pedido mientras se juega, para devolverlo al salir
    static RETENIDO: RefCell<Option<Retenido>> = const { RefCell::new(None) };
}

/// ¿Hay un juego delante ahora mismo? Mientras tanto, lo que no se ve no gasta.
pub fn jugando() -> bool {
    JUGANDO.with(Cell::get)
}

/// El compositor avisa de que hay (o ya no hay) un juego delante.
pub fn modo(activo: bool) {
    if JUGANDO.with(|jugando| jugando.replace(activo)) == activo {
        return;
    }
    if activo && leer_ajustes().rendimiento {
        glib::spawn_future_local(retener_rendimiento());
    } else {
        soltar_rendimiento();
    }
}

/// Pide el modo Rendimiento "mientras dure": si la shell se cierra o el juego
/// se acaba, el sistema vuelve solo al modo que tenías.
async fn retener_rendimiento() {
    let Ok(bus) = gio::bus_get_future(gio::BusType::System).await else { return };
    for (servicio, ruta, interfaz) in servicios::PERFILES {
        let pedido = ("performance", "Hay un juego delante", "os.kaze.Shell").to_variant();
        let respuesta = bus
            .call_future(
                Some(servicio),
                ruta,
                interfaz,
                "HoldProfile",
                Some(&pedido),
                Some(glib::VariantTy::new("(u)").expect("tipo válido")),
                gio::DBusCallFlags::NONE,
                3000,
            )
            .await;
        let Some((vale,)) = respuesta.ok().and_then(|respuesta| respuesta.get::<(u32,)>()) else { continue };
        RETENIDO.with(|retenido| retenido.replace(Some((bus.clone(), servicio, ruta, interfaz, vale))));
        // Si mientras se pedía ya se ha dejado de jugar, se devuelve enseguida
        if !jugando() {
            soltar_rendimiento();
        }
        return;
    }
}

fn soltar_rendimiento() {
    let Some((bus, servicio, ruta, interfaz, vale)) = RETENIDO.with(|retenido| retenido.take()) else { return };
    bus.call(
        Some(servicio),
        ruta,
        interfaz,
        "ReleaseProfile",
        Some(&(vale,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        3000,
        gio::Cancellable::NONE,
        |_| {},
    );
}

// ───────────────────────────── Iconos ─────────────────────────────

/// Cada cuánto se vuelve a buscar el icono de un juego que no lo tenía.
const REBUSCAR: Duration = Duration::from_secs(30);

thread_local! {
    static ICONOS: RefCell<HashMap<u32, (Instant, Option<String>)>> = RefCell::new(HashMap::new());
}

/// Las carpetas de datos donde Steam puede estar: como app de Flatpak o suelto.
fn carpetas_steam() -> Vec<PathBuf> {
    let casa = glib::home_dir();
    vec![casa.join(".var/app").join(STEAM).join(".local/share"), casa.join(".local/share")]
}

/// El icono de un juego de Steam dentro de una de esas carpetas: el que Steam
/// deja al instalarlo o, si no, el pequeño de su biblioteca.
pub fn icono_en(carpeta: &Path, juego: u32) -> Option<PathBuf> {
    let instalado = ["256x256", "128x128", "96x96", "64x64", "48x48", "32x32", "24x24", "16x16"]
        .iter()
        .map(|tamano| carpeta.join("icons/hicolor").join(tamano).join(format!("apps/steam_icon_{juego}.png")))
        .find(|ruta| ruta.exists());
    if instalado.is_some() {
        return instalado;
    }
    let biblioteca = carpeta.join("Steam/appcache/librarycache");
    let antiguo = biblioteca.join(format!("{juego}_icon.jpg"));
    if antiguo.exists() {
        return Some(antiguo);
    }
    // El icono se llama con un código de 40 letras; lo demás son carteles
    std::fs::read_dir(biblioteca.join(juego.to_string())).ok()?.flatten().map(|entrada| entrada.path()).find(|ruta| {
        let nombre = ruta.file_stem().and_then(|n| n.to_str()).unwrap_or_default();
        ruta.extension().is_some_and(|ext| ext == "jpg") && nombre.len() == 40 && nombre.chars().all(|c| c.is_ascii_hexdigit())
    })
}

/// El icono de un juego de Steam (la ruta de la imagen), si se encuentra.
pub fn icono_steam(juego: u32) -> Option<String> {
    let guardado = ICONOS.with(|iconos| iconos.borrow().get(&juego).cloned());
    if let Some((cuando, icono)) = guardado
        && (icono.is_some() || cuando.elapsed() < REBUSCAR)
    {
        return icono;
    }
    let icono = carpetas_steam()
        .iter()
        .find_map(|carpeta| icono_en(carpeta, juego))
        .map(|ruta| ruta.to_string_lossy().to_string());
    ICONOS.with(|iconos| iconos.borrow_mut().insert(juego, (Instant::now(), icono.clone())));
    icono
}

// ───────────────────────────── Configuración → Juegos ─────────────────────────────

/// Una tarjeta con un nombre, una explicación y varias opciones para elegir una.
fn fila_opciones<T: Copy + PartialEq + 'static>(
    nombre: &str,
    detalle: &str,
    opciones: &[(T, &str)],
    elegida: T,
    al_elegir: impl Fn(T) + 'static,
) -> gtk::Box {
    let tarjeta = gtk::Box::new(gtk::Orientation::Vertical, 8);
    tarjeta.add_css_class("ajustes-tarjeta");
    tarjeta.append(&izquierda(gtk::Label::new(Some(nombre))));
    if !detalle.is_empty() {
        tarjeta.append(&nota(detalle));
    }
    let fila = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    fila.add_css_class("ajustes-opciones");
    let botones: Rc<Vec<(T, gtk::Button)>> = Rc::new(
        opciones
            .iter()
            .map(|(valor, texto)| {
                let boton = gtk::Button::with_label(texto);
                boton.add_css_class("ajustes-opcion");
                if *valor == elegida {
                    boton.add_css_class("elegida");
                }
                fila.append(&boton);
                (*valor, boton)
            })
            .collect(),
    );
    let al_elegir = Rc::new(al_elegir);
    for (valor, boton) in botones.iter() {
        let (valor, botones, al_elegir) = (*valor, Rc::downgrade(&botones), al_elegir.clone());
        boton.connect_clicked(move |_| {
            let Some(botones) = botones.upgrade() else { return };
            for (otro, boton) in botones.iter() {
                if *otro == valor {
                    boton.add_css_class("elegida");
                } else {
                    boton.remove_css_class("elegida");
                }
            }
            al_elegir(valor);
        });
    }
    // Los botones viven lo que la tarjeta
    tarjeta.connect_destroy(move |_| {
        let _ = &botones;
    });
    tarjeta.append(&fila);
    tarjeta
}

/// Lo que se cuenta de cada pantalla bajo el interruptor de la frecuencia variable.
pub fn texto_variable(monitores: &[kaze_ipc::InfoMonitor]) -> String {
    use kaze_ipc::Variable;
    let encendidas: Vec<(usize, &kaze_ipc::InfoMonitor)> = crate::monitores::numeros(monitores)
        .into_iter()
        .zip(monitores)
        .filter(|(_, monitor)| monitor.encendida)
        .collect();
    let una_sola = encendidas.len() == 1;
    encendidas
        .iter()
        .map(|(numero, monitor)| {
            let estado = match monitor.variable {
                Variable::Si => "preparada",
                Variable::No => "no la admite (o no por este cable)",
                Variable::Rechazada => "la admite, pero la tarjeta gráfica no ha dejado encenderla",
            };
            if una_sola {
                format!("Tu pantalla: {estado}.")
            } else {
                format!("Pantalla {numero} · {}: {estado}.", crate::monitores::nombre(monitor))
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Pone al día la página con lo que cuenta el compositor de las pantallas.
pub type AlDia = Rc<dyn Fn(&kaze_ipc::InfoPantalla)>;

/// La página "Juegos" de Configuración y cómo ponerla al día.
pub fn pagina(canal: crate::ipc::Canal) -> (gtk::Box, AlDia) {
    let pagina = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pagina.add_css_class("ajustes-pagina");
    pagina.append(&titulo("Juegos"));
    let explicacion = nota(
        "Mientras hay un juego delante, Kaze se aparta: los widgets y lo que no se ve dejan de \
         actualizarse, y vuelven en cuanto sales o cambias de ventana.",
    );
    explicacion.set_margin_bottom(12);
    pagina.append(&explicacion);

    let ajustes = Rc::new(Cell::new(leer_ajustes()));

    // Lo que hay que contar: instalando, sin lanzadores, reiniciar Steam…
    let aviso = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    aviso.add_css_class("ajustes-tarjeta");
    let texto_aviso = nota("");
    texto_aviso.set_hexpand(true);
    let reiniciar = gtk::Button::with_label("Reiniciar Steam");
    reiniciar.add_css_class("ajustes-opcion");
    reiniciar.set_valign(gtk::Align::Center);
    aviso.append(&texto_aviso);
    aviso.append(&reiniciar);
    aviso.set_visible(false);

    let turno = Rc::new(Cell::new(0u32));
    let aplicar: Rc<dyn Fn(bool)> = {
        let (ajustes, aviso, texto_aviso, reiniciar, turno) =
            (ajustes.clone(), aviso.clone(), texto_aviso.clone(), reiniciar.clone(), turno.clone());
        Rc::new(move |cambia_la_carga: bool| {
            let elegido = ajustes.get();
            guardar_ajustes(&elegido);
            let lanzadores = lanzadores();
            preparar(&elegido, &lanzadores);
            let (aviso, texto_aviso, reiniciar, turno) = (aviso.clone(), texto_aviso.clone(), reiniciar.clone(), turno.clone());
            let este = turno.get() + 1;
            turno.set(este);
            glib::spawn_future_local(async move {
                let decir = |texto: &str, con_boton: bool| {
                    texto_aviso.set_label(texto);
                    reiniciar.set_visible(con_boton);
                    aviso.set_visible(!texto.is_empty());
                };
                if !elegido.hace_falta() && !cambia_la_carga {
                    return decir("", false);
                }
                if lanzadores.is_empty() {
                    return decir(
                        "No hay ningún lanzador de juegos instalado (Steam, Heroic, Lutris o Bottles). \
                         Cuando instales uno, quedará preparado solo.",
                        false,
                    );
                }
                if elegido.hace_falta() {
                    decir("Preparando el contador…", false);
                    if let Err(error) = instalar_capas(&lanzadores).await {
                        if turno.get() == este {
                            decir(&error, false);
                        }
                        return;
                    }
                }
                let abiertos = abiertos().await;
                if turno.get() != este {
                    return;
                }
                // Encender o apagar del todo solo lo nota un lanzador al abrirse
                let abierto = lanzadores.iter().find(|lanzador| abiertos.iter().any(|id| id == lanzador.id));
                match abierto {
                    Some(lanzador) if cambia_la_carga => decir(
                        &format!("{} está abierto: ciérralo del todo y vuelve a abrirlo para que lo note.", lanzador.nombre),
                        lanzador.id == STEAM,
                    ),
                    _ => decir("", false),
                }
            });
        })
    };
    reiniciar.connect_clicked({
        let aviso = aviso.clone();
        move |_| {
            aviso.set_visible(false);
            glib::spawn_future_local(async {
                let _ = servicios::ejecutar(&["flatpak", "kill", STEAM]).await;
                glib::timeout_future(Duration::from_secs(2)).await;
                let mut orden = std::process::Command::new(if kaze_ui::sistema::en_caja() { "flatpak-spawn" } else { "flatpak" });
                if kaze_ui::sistema::en_caja() {
                    orden.args(["--host", "flatpak"]);
                }
                let _ = orden.args(["run", STEAM]).spawn();
            });
        }
    });

    let (fila_contador, contador) = crate::personalizar::fila_interruptor(
        "Contador de FPS",
        "Enseña en una esquina los fotogramas por segundo mientras juegas. Con Mayús derecha + F12 \
         se esconde y se vuelve a enseñar sin salir del juego.",
        ajustes.get().contador,
    );
    contador.connect_active_notify({
        let (ajustes, aplicar) = (ajustes.clone(), aplicar.clone());
        move |interruptor| {
            let mut nuevo = ajustes.get();
            let antes = nuevo.hace_falta();
            nuevo.contador = interruptor.is_active();
            ajustes.set(nuevo);
            aplicar(antes != nuevo.hace_falta());
        }
    });
    pagina.append(&fila_contador);

    pagina.append(&fila_opciones(
        "Qué enseña",
        "",
        &[(Detalle::Fps, "Solo los FPS"), (Detalle::Normal, "FPS y uso"), (Detalle::Completo, "Todo")],
        ajustes.get().detalle,
        {
            let (ajustes, aplicar) = (ajustes.clone(), aplicar.clone());
            move |detalle| {
                ajustes.set(Ajustes { detalle, ..ajustes.get() });
                aplicar(false);
            }
        },
    ));

    pagina.append(&fila_opciones(
        "Límite de FPS",
        "Con un límite, la gráfica trabaja menos: menos calor, menos ruido y más batería. Lo que mejor \
         se ve son los Hz de tu pantalla o la mitad (en una de 240 Hz, 120).",
        &LIMITES,
        ajustes.get().limite,
        {
            let (ajustes, aplicar) = (ajustes.clone(), aplicar.clone());
            move |limite| {
                let antes = ajustes.get();
                let nuevo = Ajustes { limite, ..antes };
                ajustes.set(nuevo);
                aplicar(antes.hace_falta() != nuevo.hace_falta());
            }
        },
    ));

    let (fila_rendimiento, rendimiento) = crate::personalizar::fila_interruptor(
        "Rendimiento al jugar",
        "Pone el equipo en modo Rendimiento mientras hay un juego delante y lo devuelve al modo \
         que tenías al salir.",
        ajustes.get().rendimiento,
    );
    rendimiento.connect_active_notify({
        let ajustes = ajustes.clone();
        move |interruptor| {
            let nuevo = Ajustes { rendimiento: interruptor.is_active(), ..ajustes.get() };
            ajustes.set(nuevo);
            guardar_ajustes(&nuevo);
            if !nuevo.rendimiento {
                soltar_rendimiento();
            }
        }
    });
    pagina.append(&fila_rendimiento);

    // Lo que hace Kaze con la imagen del juego (lo lleva el compositor)
    let pintando = Rc::new(Cell::new(false));
    let (fila_directo, directo) = crate::personalizar::fila_interruptor(
        "Pintado directo",
        "Un juego a pantalla completa va directo al monitor, sin que Kaze lo copie: menos retardo y \
         menos trabajo para la gráfica. Si al jugar ves parpadeos o la pantalla en negro, apágalo.",
        true,
    );
    directo.connect_active_notify({
        let (canal, pintando) = (canal.clone(), pintando.clone());
        move |interruptor| {
            if !pintando.get() {
                canal.enviar(&kaze_ipc::Orden::PintadoDirecto { activar: interruptor.is_active() });
            }
        }
    });
    pagina.append(&fila_directo);

    let (fila_variable, variable) = crate::personalizar::fila_interruptor(
        "Frecuencia variable (FreeSync, G-Sync)",
        "Mientras hay un juego a pantalla completa, el monitor sigue su ritmo en vez de ir a una \
         frecuencia fija: sin cortes en la imagen ni tirones cuando bajan los FPS. Si notas que la \
         pantalla parpadea al jugar, apágalo.",
        true,
    );
    variable.connect_active_notify({
        let (canal, pintando) = (canal.clone(), pintando.clone());
        move |interruptor| {
            if !pintando.get() {
                canal.enviar(&kaze_ipc::Orden::FrecuenciaVariable { activar: interruptor.is_active() });
            }
        }
    });
    pagina.append(&fila_variable);
    let pantallas = nota("");
    pantallas.set_margin_start(4);
    pantallas.set_margin_bottom(8);
    pantallas.set_visible(false);
    pagina.append(&pantallas);

    let al_dia: AlDia = Rc::new(move |info: &kaze_ipc::InfoPantalla| {
        pintando.set(true);
        directo.set_active(info.directo);
        variable.set_active(info.variable);
        pintando.set(false);
        // En la ventana de desarrollo no hay monitores de verdad que llevar
        fila_directo.set_sensitive(!info.en_ventana);
        fila_variable.set_sensitive(!info.en_ventana);
        let texto = texto_variable(&info.monitores);
        pantallas.set_label(&texto);
        pantallas.set_visible(!texto.is_empty());
    });

    pagina.append(&aviso);
    let pie = nota(
        "El contador y el límite funcionan en los juegos de Windows (los que Steam abre con Proton) y en \
         los que usan Vulkan. Cambiar el límite o lo que se enseña se nota al momento, también con el \
         juego abierto.",
    );
    pie.set_margin_top(8);
    pagina.append(&pie);
    (pagina, al_dia)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lo_que_se_cuenta_de_cada_pantalla() {
        use kaze_ipc::{InfoMonitor, Modo, Variable};
        let monitor = |nombre: &str, interna, encendida, variable| InfoMonitor {
            nombre: nombre.into(),
            interna,
            encendida,
            principal: !interna,
            x: 0,
            y: 0,
            ancho: 1920,
            alto: 1080,
            actual: Modo { ancho: 1920, alto: 1080 },
            modos: Vec::new(),
            frecuencia: 60,
            frecuencias: Vec::new(),
            variable,
        };
        assert_eq!(texto_variable(&[]), "");
        assert_eq!(texto_variable(&[monitor("eDP-1", true, true, Variable::Si)]), "Tu pantalla: preparada.");
        let dos = texto_variable(&[
            monitor("eDP-1", true, true, Variable::Si),
            monitor("HDMI-A-1", false, true, Variable::No),
            monitor("DP-1", false, false, Variable::Si),
        ]);
        assert_eq!(
            dos,
            "Pantalla 1 · Pantalla del portátil: preparada.\nPantalla 3 · Monitor (HDMI): no la admite (o no por este cable)."
        );
    }

    #[test]
    fn lo_que_se_le_dice_a_mangohud() {
        let apagado = texto_config(&Ajustes::default());
        assert!(apagado.contains("no_display\n"));
        assert!(apagado.contains("fps_limit=0\n"));

        let solo_limite = texto_config(&Ajustes { limite: 120, ..Ajustes::default() });
        assert!(solo_limite.contains("fps_limit=120\n"));
        assert!(solo_limite.contains("no_display\n"));

        let contador = texto_config(&Ajustes { contador: true, detalle: Detalle::Fps, ..Ajustes::default() });
        assert!(!contador.contains("no_display"));
        assert!(contador.contains("fps_only\n"));

        let todo = texto_config(&Ajustes { contador: true, detalle: Detalle::Completo, limite: 144, rendimiento: true });
        assert!(todo.contains("gpu_temp\n") && todo.contains("vram\n") && todo.contains("fps_limit=144\n"));
    }

    #[test]
    fn los_permisos_conservan_lo_que_habia() {
        let antes = "[Context]\nfilesystems=/mnt/juegos;\n\n[Environment]\nOTRA=1\nMANGOHUD=1\n";
        let encendido = permisos_con(antes, true, "/home/fer/.var/app/x/config/MangoHud/kaze.conf");
        assert!(encendido.contains("filesystems=/mnt/juegos;"));
        assert!(encendido.contains("OTRA=1"));
        assert!(encendido.contains("MANGOHUD=1"));
        assert!(encendido.contains("MANGOHUD_CONFIGFILE=/home/fer/.var/app/x/config/MangoHud/kaze.conf"));

        let apagado = permisos_con(&encendido, false, "/c");
        assert!(!apagado.contains("MANGOHUD=1"));
        assert!(apagado.contains("MANGOHUD_CONFIGFILE=/c"));
        assert!(apagado.contains("OTRA=1") && apagado.contains("filesystems=/mnt/juegos;"));

        // Sin archivo todavía
        let nuevo = permisos_con("", true, "/c");
        assert!(nuevo.contains("[Environment]") && nuevo.contains("MANGOHUD=1"));
    }

    #[test]
    fn la_plataforma_de_un_lanzador() {
        let metadatos = "[Application]\nname=com.valvesoftware.Steam\nruntime=org.freedesktop.Platform/x86_64/26.08\nsdk=org.freedesktop.Sdk/x86_64/26.08\n";
        assert_eq!(plataforma_de(metadatos), Some(("org.freedesktop.Platform".into(), "26.08".into())));
        assert_eq!(plataforma_de("[Application]\nname=x\n"), None);
    }

    #[test]
    fn el_icono_de_un_juego() {
        let carpeta = std::env::temp_dir().join(format!("kaze-juegos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&carpeta);
        assert_eq!(icono_en(&carpeta, 1030300), None);

        // Solo en la biblioteca: el de nombre con código, no los carteles
        let biblioteca = carpeta.join("Steam/appcache/librarycache/1030300");
        std::fs::create_dir_all(&biblioteca).unwrap();
        std::fs::write(biblioteca.join("header.jpg"), b"").unwrap();
        std::fs::write(biblioteca.join("library_600x900.jpg"), b"").unwrap();
        let codigo = biblioteca.join("0123456789abcdef0123456789abcdef01234567.jpg");
        std::fs::write(&codigo, b"").unwrap();
        assert_eq!(icono_en(&carpeta, 1030300), Some(codigo));

        // El que Steam deja al instalar el juego va antes, y el más grande
        for tamano in ["32x32", "256x256"] {
            let apps = carpeta.join("icons/hicolor").join(tamano).join("apps");
            std::fs::create_dir_all(&apps).unwrap();
            std::fs::write(apps.join("steam_icon_1030300.png"), b"").unwrap();
        }
        assert_eq!(icono_en(&carpeta, 1030300), Some(carpeta.join("icons/hicolor/256x256/apps/steam_icon_1030300.png")));
        assert_eq!(icono_en(&carpeta, 620), None);
        let _ = std::fs::remove_dir_all(&carpeta);
    }
}
