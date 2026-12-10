//! Cuánto se mueve Kaze.
//!
//! Aquí se decide, en un solo sitio, qué animaciones tocan ahora: según el
//! estilo que se ha elegido en Configuración → Kaze, lo que está encendido, si
//! el equipo va justo de gráfica o con batería y si hay un juego delante. Todo
//! lo que se anima pregunta aquí antes de moverse.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use kaze_ipc::{Efecto, Estilo, Evento, InfoEfectos, Ligero, Pausa};
use serde::{Deserialize, Serialize};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};

use crate::Kaze;

/// Lo que se ha elegido (se guarda entre sesiones).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Elegido {
    #[serde(default)]
    pub estilo: Estilo,
    #[serde(default = "encendido")]
    pub ventanas: bool,
    #[serde(default = "encendido")]
    pub arrastre: bool,
    #[serde(default)]
    pub con_bateria: bool,
    #[serde(default)]
    pub ligero: Ligero,
}

fn encendido() -> bool {
    true
}

impl Default for Elegido {
    fn default() -> Self {
        Elegido { estilo: Estilo::Tinta, ventanas: true, arrastre: true, con_bateria: false, ligero: Ligero::Auto }
    }
}

/// Cómo se anima algo ahora mismo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Animacion {
    /// Con todo: inercia y rebote
    Completa,
    /// Un fundido corto y poco más
    Corta,
    /// Al instante
    Ninguna,
}

/// De dónde le llega la corriente al equipo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Corriente {
    /// Tiene batería (es un portátil)
    pub hay_bateria: bool,
    /// Está enchufado (un sobremesa siempre lo está)
    pub enchufado: bool,
}

pub struct Efectos {
    pub elegido: Elegido,
    pub corriente: Corriente,
    /// La gráfica del equipo no da para mucho (se pinta por software o es una
    /// máquina virtual)
    pub justo: bool,
    /// Imágenes pintadas desde la última vez que se contó, si alguien lo ha pedido
    ritmo: Option<u32>,
    /// Imágenes seguidas que han costado demasiado
    lentas: u32,
    /// Ya se ha mirado (y dicho) que a la gráfica le cuesta
    avisada: bool,
}

impl Efectos {
    pub fn nuevos() -> Self {
        Efectos {
            elegido: guardado(),
            corriente: corriente(Path::new(FUENTES)),
            justo: false,
            ritmo: None,
            lentas: 0,
            avisada: false,
        }
    }

    /// Si alguien está contando las imágenes que se pintan.
    pub fn midiendo(&self) -> bool {
        self.ritmo.is_some()
    }

    /// Se ha pintado una imagen en una pantalla.
    pub fn imagen_pintada(&mut self) {
        if let Some(cuenta) = self.ritmo.as_mut() {
            *cuenta += 1;
        }
    }
}

/// Juntar las ventanas en una imagen no debería llevar más que esto ni en el
/// equipo más modesto (son 40 imágenes por segundo).
const LENTA: Duration = Duration::from_millis(25);
/// Cuántas imágenes lentas (descontando las que van bien) hacen falta para
/// decir que a la gráfica le cuesta.
const AGUANTE: u32 = 150;

/// La cuenta de imágenes lentas después de una que ha costado `coste`.
pub fn contar_lentas(lentas: u32, coste: Duration) -> u32 {
    if coste > LENTA { lentas + 1 } else { lentas.saturating_sub(1) }
}

/// Dónde cuenta el sistema de dónde saca la corriente.
const FUENTES: &str = "/sys/class/power_supply";

/// Lee si el equipo tiene batería y si está enchufado.
pub fn corriente(fuentes: &Path) -> Corriente {
    let (mut hay_bateria, mut cargador, mut enchufado) = (false, false, false);
    for fuente in std::fs::read_dir(fuentes).into_iter().flatten().flatten() {
        let leer = |nombre: &str| std::fs::read_to_string(fuente.path().join(nombre)).unwrap_or_default();
        match leer("type").trim() {
            // Las pilas del ratón o del mando no cuentan: solo la del equipo
            "Battery" if leer("scope").trim() != "Device" => hay_bateria = true,
            "Mains" | "USB" => {
                cargador = true;
                enchufado |= leer("online").trim() == "1";
            }
            _ => {}
        }
    }
    Corriente { hay_bateria, enchufado: !hay_bateria || !cargador || enchufado }
}

/// Lo que toca con lo elegido y cómo está el equipo: (animación de las ventanas,
/// si se levantan al arrastrarlas, por qué va a medio gas).
pub fn decidir(elegido: &Elegido, corriente: Corriente, justo: bool, juego: bool) -> (Animacion, bool, Option<Pausa>) {
    if elegido.estilo == Estilo::SinEfectos {
        return (Animacion::Ninguna, false, None);
    }
    let pausa = if juego {
        Some(Pausa::Juego)
    } else if corriente.hay_bateria && !corriente.enchufado && !elegido.con_bateria {
        Some(Pausa::Bateria)
    } else {
        None
    };
    let corta = elegido.estilo == Estilo::Sencillo || ligero(elegido, justo) || pausa.is_some();
    let ventanas = match (elegido.ventanas, corta) {
        (false, _) => Animacion::Ninguna,
        (true, true) => Animacion::Corta,
        (true, false) => Animacion::Completa,
    };
    (ventanas, elegido.arrastre && !corta, pausa)
}

/// Si toca el modo ligero.
pub fn ligero(elegido: &Elegido, justo: bool) -> bool {
    match elegido.ligero {
        Ligero::Siempre => true,
        Ligero::Nunca => false,
        Ligero::Auto => justo,
    }
}

fn ruta() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|casa| PathBuf::from(casa).join(".config")))?;
    Some(base.join("kaze/efectos.json"))
}

fn guardado() -> Elegido {
    ruta()
        .and_then(|ruta| std::fs::read_to_string(ruta).ok())
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default()
}

fn guardar(elegido: &Elegido) {
    let Some(ruta) = ruta() else { return };
    if let Some(carpeta) = ruta.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    if let Ok(texto) = serde_json::to_string_pretty(elegido) {
        let _ = std::fs::write(ruta, texto);
    }
}

impl Kaze {
    fn decidido(&self) -> (Animacion, bool, Option<Pausa>) {
        let juego = self.juegos.contado == Some(true);
        decidir(&self.efectos.elegido, self.efectos.corriente, self.efectos.justo, juego)
    }

    /// Cómo se animan ahora las ventanas al abrirse y cerrarse.
    pub fn animacion_ventanas(&self) -> Animacion {
        self.decidido().0
    }

    /// Si la ventana se levanta mientras se arrastra.
    pub fn se_levanta_al_arrastrar(&self) -> bool {
        self.decidido().1
    }

    pub fn info_efectos(&self) -> InfoEfectos {
        let elegido = &self.efectos.elegido;
        InfoEfectos {
            estilo: elegido.estilo,
            ventanas: elegido.ventanas,
            arrastre: elegido.arrastre,
            con_bateria: elegido.con_bateria,
            ligero: elegido.ligero,
            ligero_ahora: ligero(elegido, self.efectos.justo),
            hay_bateria: self.efectos.corriente.hay_bateria,
            pausa: self.decidido().2,
        }
    }

    pub fn cambiar_estilo(&mut self, estilo: Estilo) {
        self.efectos.elegido.estilo = estilo;
        guardar(&self.efectos.elegido);
    }

    pub fn cambiar_efecto(&mut self, efecto: Efecto, activar: bool) {
        let elegido = &mut self.efectos.elegido;
        match efecto {
            Efecto::Ventanas => elegido.ventanas = activar,
            Efecto::Arrastre => elegido.arrastre = activar,
            Efecto::ConBateria => elegido.con_bateria = activar,
        }
        guardar(&self.efectos.elegido);
    }

    pub fn cambiar_ligero(&mut self, modo: Ligero) {
        self.efectos.elegido.ligero = modo;
        guardar(&self.efectos.elegido);
    }

    /// Lo que ha costado pintar una imagen del escritorio. Si cuesta demasiado
    /// una y otra vez, se pasa al modo ligero y se le dice a quien lo usa.
    pub fn vigilar_coste(&mut self, coste: Duration, jugando: bool) {
        if self.efectos.avisada || jugando {
            return;
        }
        self.efectos.lentas = contar_lentas(self.efectos.lentas, coste);
        if self.efectos.lentas < AGUANTE {
            return;
        }
        self.efectos.avisada = true;
        if self.efectos.justo || self.efectos.elegido.ligero != Ligero::Auto {
            return;
        }
        self.efectos.justo = true;
        println!("Kaze: pintar el escritorio cuesta más de {} ms: modo ligero", LENTA.as_millis());
        self.enviar_evento(&Evento::GraficaJusta);
    }

    /// Mira otra vez si el equipo está enchufado (se llama cada poco).
    pub fn revisar_corriente(&mut self) {
        let ahora = corriente(Path::new(FUENTES));
        if ahora != self.efectos.corriente {
            self.efectos.corriente = ahora;
            self.pedir_fotograma();
        }
    }

    /// Empieza a contar las imágenes que se pintan y se lo va diciendo a la shell
    /// cada segundo, o deja de hacerlo.
    pub fn medir_ritmo(&mut self, activar: bool) {
        if !activar {
            self.efectos.ritmo = None;
            return;
        }
        if self.efectos.ritmo.replace(0).is_some() {
            return;
        }
        let desde = Instant::now();
        let _ = self.handle.insert_source(Timer::from_duration(Duration::from_secs(1)), move |_, _, kaze| {
            // Nadie escuchando, o mucho rato contando: se deja (quien lo quiera, lo vuelve a pedir)
            if kaze.ipc.clientes.is_empty() || desde.elapsed() > MEDIR_COMO_MUCHO {
                kaze.efectos.ritmo = None;
            }
            let Some(imagenes) = kaze.efectos.ritmo.replace(0) else {
                return TimeoutAction::Drop;
            };
            kaze.enviar_evento(&Evento::Ritmo { imagenes });
            TimeoutAction::ToDuration(Duration::from_secs(1))
        });
    }
}

/// Cuánto se cuenta seguido como mucho.
const MEDIR_COMO_MUCHO: Duration = Duration::from_secs(600);

#[cfg(test)]
mod pruebas {
    use super::*;

    const ENCHUFADO: Corriente = Corriente { hay_bateria: true, enchufado: true };
    const CON_BATERIA: Corriente = Corriente { hay_bateria: true, enchufado: false };

    #[test]
    fn lo_que_toca_segun_lo_elegido() {
        let tinta = Elegido::default();
        assert_eq!(decidir(&tinta, ENCHUFADO, false, false), (Animacion::Completa, true, None));
        let sencillo = Elegido { estilo: Estilo::Sencillo, ..Elegido::default() };
        assert_eq!(decidir(&sencillo, ENCHUFADO, false, false), (Animacion::Corta, false, None));
        let nada = Elegido { estilo: Estilo::SinEfectos, ..Elegido::default() };
        assert_eq!(decidir(&nada, CON_BATERIA, true, true), (Animacion::Ninguna, false, None));
        let sin_ventanas = Elegido { ventanas: false, ..Elegido::default() };
        assert_eq!(decidir(&sin_ventanas, ENCHUFADO, false, false), (Animacion::Ninguna, true, None));
    }

    #[test]
    fn a_medio_gas_jugando_con_bateria_o_con_poca_grafica() {
        let tinta = Elegido::default();
        assert_eq!(decidir(&tinta, ENCHUFADO, false, true), (Animacion::Corta, false, Some(Pausa::Juego)));
        assert_eq!(decidir(&tinta, CON_BATERIA, false, false), (Animacion::Corta, false, Some(Pausa::Bateria)));
        let siempre = Elegido { con_bateria: true, ..Elegido::default() };
        assert_eq!(decidir(&siempre, CON_BATERIA, false, false), (Animacion::Completa, true, None));
        // Con poca gráfica, ligero; salvo que se diga que nunca
        assert_eq!(decidir(&tinta, ENCHUFADO, true, false).0, Animacion::Corta);
        let nunca = Elegido { ligero: Ligero::Nunca, ..Elegido::default() };
        assert_eq!(decidir(&nunca, ENCHUFADO, true, false).0, Animacion::Completa);
        let ligero = Elegido { ligero: Ligero::Siempre, ..Elegido::default() };
        assert_eq!(decidir(&ligero, ENCHUFADO, false, false).0, Animacion::Corta);
    }

    #[test]
    fn un_tiron_suelto_no_cuenta() {
        let mut lentas = 0;
        for _ in 0..40 {
            lentas = contar_lentas(lentas, Duration::from_millis(300));
        }
        for _ in 0..200 {
            lentas = contar_lentas(lentas, Duration::from_millis(3));
        }
        assert_eq!(lentas, 0);
        for _ in 0..AGUANTE {
            lentas = contar_lentas(lentas, Duration::from_millis(40));
        }
        assert!(lentas >= AGUANTE);
    }

    #[test]
    fn de_donde_viene_la_corriente() {
        let carpeta = std::env::temp_dir().join(format!("kaze-corriente-{}", std::process::id()));
        let poner = |nombre: &str, archivos: &[(&str, &str)]| {
            let fuente = carpeta.join(nombre);
            std::fs::create_dir_all(&fuente).unwrap();
            for (archivo, texto) in archivos {
                std::fs::write(fuente.join(archivo), texto).unwrap();
            }
        };
        // Un sobremesa: sin nada, o solo con la pila del ratón
        assert_eq!(corriente(&carpeta), Corriente { hay_bateria: false, enchufado: true });
        poner("hidpp_battery_0", &[("type", "Battery\n"), ("scope", "Device\n")]);
        assert_eq!(corriente(&carpeta), Corriente { hay_bateria: false, enchufado: true });
        // Un portátil desenchufado y luego enchufado
        poner("BAT0", &[("type", "Battery\n")]);
        poner("ADP0", &[("type", "Mains\n"), ("online", "0\n")]);
        assert_eq!(corriente(&carpeta), Corriente { hay_bateria: true, enchufado: false });
        poner("ADP0", &[("online", "1\n")]);
        assert_eq!(corriente(&carpeta), Corriente { hay_bateria: true, enchufado: true });
        let _ = std::fs::remove_dir_all(&carpeta);
    }
}
