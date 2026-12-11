//! Con qué se pinta: con la gráfica o con el procesador.
//!
//! Kaze tiene que ir suelto en cualquier equipo. Si la gráfica va con un driver
//! con el que no rinde (una NVIDIA de antes de las GTX 16xx con el driver libre:
//! se queda a su velocidad mínima y las apps que la usan se atascan o salen en
//! blanco), las apps y la shell pintan con el procesador. Kaze sigue juntando
//! las ventanas con la tarjeta: hacerlo también con el procesador, a pantalla
//! completa y sin parar, deja el equipo sin fuerzas para nada más. Se decide al
//! arrancar y en Configuración → Gráfica se puede forzar una cosa u otra.

use std::path::Path;

use kaze_ipc::{InfoGrafica, MotivoProcesador, Pintado};

use crate::Kaze;

/// Lo que se sabe de la tarjeta que lleva la pantalla.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tarjeta {
    pub driver: String,
    pub fabricante: u32,
    pub modelo: u32,
}

const NVIDIA: u32 = 0x10de;
/// La primera tarjeta de la serie RTX 20: de ahí en adelante el driver libre
/// sabe subirlas de velocidad.
const PRIMERA_MODERNA: u32 = 0x1e00;

#[derive(Default)]
pub struct Grafica {
    pub elegido: Pintado,
    pub con_procesador: Option<MotivoProcesador>,
    pub driver: String,
}

/// Lee de qué fabricante y modelo es la tarjeta `card0`, `card1`…
pub fn tarjeta(sistema: &Path, nodo: &str, driver: &str) -> Tarjeta {
    let numero = |archivo: &str| {
        std::fs::read_to_string(sistema.join(nodo).join("device").join(archivo))
            .ok()
            .and_then(|texto| u32::from_str_radix(texto.trim().trim_start_matches("0x"), 16).ok())
            .unwrap_or(0)
    };
    Tarjeta { driver: driver.to_string(), fabricante: numero("vendor"), modelo: numero("device") }
}

/// Si con este driver la tarjeta no da para pintar el escritorio con soltura.
pub fn floja(tarjeta: &Tarjeta) -> bool {
    tarjeta.driver == "nouveau" && tarjeta.fabricante == NVIDIA && tarjeta.modelo < PRIMERA_MODERNA
}

/// Si toca pintar con el procesador, y por qué.
pub fn decidir(elegido: Pintado, tarjeta: &Tarjeta) -> Option<MotivoProcesador> {
    match elegido {
        Pintado::Procesador => Some(MotivoProcesador::Elegido),
        Pintado::Grafica => None,
        Pintado::Auto => floja(tarjeta).then_some(MotivoProcesador::DriverFlojo),
    }
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Guardado {
    #[serde(default)]
    pintado: Pintado,
}

fn guardado() -> Pintado {
    crate::fondo::carpeta_config()
        .and_then(|carpeta| std::fs::read_to_string(carpeta.join("grafica.json")).ok())
        .and_then(|texto| serde_json::from_str::<Guardado>(&texto).ok())
        .unwrap_or_default()
        .pintado
}

/// Las variables con las que las apps pintan con el procesador.
pub const VARIABLES: [(&str, &str); 2] = [("LIBGL_ALWAYS_SOFTWARE", "1"), ("GSK_RENDERER", "cairo")];

impl Kaze {
    /// Antes de preparar la gráfica: mira qué tarjeta es y decide con qué se pinta.
    pub fn preparar_pintado(&mut self, nodo: &Path, driver: &str) {
        let nombre = nodo.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let tarjeta = tarjeta(Path::new("/sys/class/drm"), &nombre, driver);
        let elegido = guardado();
        if elegido != Pintado::Auto {
            println!("Kaze: pintado de las apps elegido en Configuración: {elegido:?}");
        }
        let motivo = decidir(elegido, &tarjeta);
        match motivo {
            Some(MotivoProcesador::DriverFlojo) => println!(
                "Kaze: la gráfica ({:04x}:{:04x}) va con el driver libre y así no rinde: se pinta con el procesador",
                tarjeta.fabricante, tarjeta.modelo
            ),
            Some(_) => println!("Kaze: se pinta con el procesador (elegido en Configuración → Gráfica)"),
            None => {}
        }
        self.grafica = Grafica { elegido, con_procesador: motivo, driver: tarjeta.driver };
    }

    /// Con Kaze ya pintando: lo que arranque a partir de ahora (la shell, las
    /// apps) pinta con el procesador, si es lo que toca.
    pub fn aplicar_pintado(&mut self, sin_aceleracion: bool) {
        match self.grafica.con_procesador {
            Some(MotivoProcesador::Elegido | MotivoProcesador::DriverFlojo) => {
                for (variable, valor) in VARIABLES {
                    unsafe { std::env::set_var(variable, valor) };
                }
                self.efectos.justo = true;
            }
            _ if sin_aceleracion => {
                self.grafica.con_procesador = Some(MotivoProcesador::SinAceleracion);
                self.efectos.justo = true;
            }
            _ => {}
        }
    }

    pub fn info_grafica(&self) -> InfoGrafica {
        InfoGrafica {
            pintado: self.grafica.elegido,
            con_procesador: self.grafica.con_procesador,
            driver: self.grafica.driver.clone(),
        }
    }

    /// Lo elegido en Configuración → Gráfica. Vale desde el siguiente inicio de sesión.
    pub fn cambiar_pintado(&mut self, modo: Pintado) {
        self.grafica.elegido = modo;
        let Some(carpeta) = crate::fondo::carpeta_config() else { return };
        let _ = std::fs::create_dir_all(&carpeta);
        if let Ok(texto) = serde_json::to_string_pretty(&Guardado { pintado: modo }) {
            let _ = std::fs::write(carpeta.join("grafica.json"), texto);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn de(driver: &str, fabricante: u32, modelo: u32) -> Tarjeta {
        Tarjeta { driver: driver.to_string(), fabricante, modelo }
    }

    #[test]
    fn solo_las_nvidia_antiguas_con_el_driver_libre() {
        // GT 1030 y GTX 970 con el driver libre
        assert!(floja(&de("nouveau", 0x10de, 0x1d01)));
        assert!(floja(&de("nouveau", 0x10de, 0x13c2)));
        // Una RTX con el driver libre (mientras llega el suyo) se defiende
        assert!(!floja(&de("nouveau", 0x10de, 0x2882)));
        // Con su driver, o de otro fabricante, van con la gráfica
        assert!(!floja(&de("nvidia-drm", 0x10de, 0x1d01)));
        assert!(!floja(&de("amdgpu", 0x1002, 0x15d8)));
        assert!(!floja(&de("i915", 0x8086, 0x0412)));
        assert!(!floja(&Tarjeta::default()));
    }

    #[test]
    fn lo_elegido_manda() {
        let antigua = de("nouveau", 0x10de, 0x1d01);
        let buena = de("amdgpu", 0x1002, 0x15d8);
        assert_eq!(decidir(Pintado::Auto, &antigua), Some(MotivoProcesador::DriverFlojo));
        assert_eq!(decidir(Pintado::Auto, &buena), None);
        assert_eq!(decidir(Pintado::Grafica, &antigua), None);
        assert_eq!(decidir(Pintado::Procesador, &buena), Some(MotivoProcesador::Elegido));
    }

    #[test]
    fn la_tarjeta_se_lee_del_sistema() {
        let carpeta = std::env::temp_dir().join(format!("kaze-tarjeta-{}", std::process::id()));
        let aparato = carpeta.join("card1/device");
        std::fs::create_dir_all(&aparato).unwrap();
        std::fs::write(aparato.join("vendor"), "0x10de\n").unwrap();
        std::fs::write(aparato.join("device"), "0x1d01\n").unwrap();
        assert_eq!(tarjeta(&carpeta, "card1", "nouveau"), de("nouveau", 0x10de, 0x1d01));
        assert_eq!(tarjeta(&carpeta, "card7", "i915"), de("i915", 0, 0));
        let _ = std::fs::remove_dir_all(&carpeta);
    }
}
