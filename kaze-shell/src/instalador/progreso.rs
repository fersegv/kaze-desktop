//! Entender lo que va escribiendo `kaze-instalar` (y `bootc` por debajo) para
//! saber por dónde va la instalación.

/// Las partes de la instalación, en orden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fase {
    Preparar,
    Descargar,
    Instalar,
    Arranque,
    Compactar,
    Rematar,
}

pub const FASES: [Fase; 6] =
    [Fase::Preparar, Fase::Descargar, Fase::Instalar, Fase::Arranque, Fase::Compactar, Fase::Rematar];

impl Fase {
    /// `usb`: Kaze OS se copia del propio USB (no se descarga).
    pub fn nombre(self, usb: bool) -> &'static str {
        match self {
            Fase::Preparar => "Preparar el disco",
            Fase::Descargar if usb => "Copiar Kaze OS desde el USB",
            Fase::Descargar => "Descargar Kaze OS",
            Fase::Instalar => "Instalar el sistema",
            Fase::Arranque => "Preparar el arranque",
            Fase::Compactar => "Ahorrar espacio en el disco",
            Fase::Rematar => "Últimos detalles",
        }
    }

    /// En qué tramo de la barra cae cada fase (de 0 a 1).
    pub fn tramo(self) -> (f64, f64) {
        match self {
            Fase::Preparar => (0.0, 0.03),
            Fase::Descargar => (0.03, 0.86),
            Fase::Instalar => (0.86, 0.92),
            Fase::Arranque => (0.92, 0.96),
            Fase::Compactar => (0.96, 0.985),
            Fase::Rematar => (0.985, 1.0),
        }
    }
}

/// Lo que dice una línea de la salida.
#[derive(Debug, PartialEq)]
pub enum Linea {
    Fase(Fase),
    /// Avance exacto (0–100): solo lo da la simulación
    Avance(u8),
    /// Cuánto hay que descargar (o copiar del USB), en bytes
    Descarga(u64),
    /// Kaze OS sale del propio USB (`true`) o se descarga de Internet
    Origen(bool),
    Error(String),
    Fin,
    /// Una línea más del registro
    Texto,
}

pub fn leer(linea: &str) -> Linea {
    let linea = linea.trim();
    if let Some(orden) = linea.strip_prefix("@kaze ") {
        let (que, resto) = orden.split_once(' ').unwrap_or((orden, ""));
        return match que {
            "fase" => match resto {
                "preparar" => Linea::Fase(Fase::Preparar),
                "descargar" => Linea::Fase(Fase::Descargar),
                "instalar" => Linea::Fase(Fase::Instalar),
                "arranque" => Linea::Fase(Fase::Arranque),
                "compactar" => Linea::Fase(Fase::Compactar),
                "rematar" => Linea::Fase(Fase::Rematar),
                _ => Linea::Texto,
            },
            "avance" => resto.parse::<u8>().map(|n| Linea::Avance(n.min(100))).unwrap_or(Linea::Texto),
            "origen" => Linea::Origen(resto == "usb"),
            "descarga" => resto.parse::<u64>().map(Linea::Descarga).unwrap_or(Linea::Texto),
            "error" => Linea::Error(resto.to_string()),
            "fin" => Linea::Fin,
            _ => Linea::Texto,
        };
    }
    // Lo que escribe bootc
    if let Some(resto) = linea.split("layers needed:").nth(1) {
        if let Some(bytes) = resto.split_once('(').and_then(|(_, t)| t.split_once(')')).and_then(|(t, _)| tamano(t)) {
            return Linea::Descarga(bytes);
        }
        return Linea::Fase(Fase::Descargar);
    }
    if linea.starts_with("Deploying container image") || linea.starts_with("Fetching") {
        return Linea::Fase(Fase::Descargar);
    }
    if linea.starts_with("Deployment complete") {
        return Linea::Fase(Fase::Arranque);
    }
    if linea.contains("bootupctl") || linea.starts_with("Installing bootloader") {
        return Linea::Fase(Fase::Arranque);
    }
    if linea.starts_with("Trimming") || linea.starts_with("Finalizing filesystem") {
        return Linea::Fase(Fase::Arranque);
    }
    Linea::Texto
}

/// "4.1 GB" → bytes
pub fn tamano(texto: &str) -> Option<u64> {
    let mut partes = texto.split_whitespace();
    let numero: f64 = partes.next()?.replace(',', ".").parse().ok()?;
    let unidad = match partes.next()?.trim_end_matches('.') {
        "B" | "bytes" => 1.0,
        "kB" | "KB" | "KiB" => 1e3,
        "MB" | "MiB" => 1e6,
        "GB" | "GiB" => 1e9,
        "TB" | "TiB" => 1e12,
        _ => return None,
    };
    Some((numero * unidad).round() as u64)
}

/// Por dónde va la barra (0–1): dentro de la descarga avanza con lo descargado; en
/// el resto de fases, con el tiempo que llevan (se acerca al final sin llegar).
pub fn avance(fase: Fase, descargado: u64, total: u64, segundos_en_fase: f64) -> f64 {
    let (desde, hasta) = fase.tramo();
    let dentro = match fase {
        Fase::Descargar if total > 0 => (descargado as f64 / total as f64).min(1.0),
        Fase::Instalar | Fase::Compactar => 1.0 - (-segundos_en_fase / 90.0).exp(),
        _ => 1.0 - (-segundos_en_fase / 20.0).exp(),
    };
    desde + (hasta - desde) * dentro.clamp(0.0, 1.0)
}

/// Qué decirle a la persona cuando falla, según lo que hay en el registro.
pub fn pista(registro: &str) -> &'static str {
    let texto = registro.to_lowercase();
    let hay = |trozos: &[&str]| trozos.iter().any(|t| texto.contains(t));
    if hay(&["origen: oci:"]) && hay(&["input/output error", "i/o error", "unexpected eof", "corrupt", "checksum", "digest"]) {
        "No se ha podido leer bien el USB de Kaze OS: puede que se grabara mal o que el pendrive esté fallando. Vuelve a grabar la ISO (mejor en otro pendrive) e inténtalo otra vez."
    } else if hay(&["no space left"]) {
        "El disco se ha quedado sin sitio. Elige un disco más grande."
    } else if hay(&["error sending request", "connection reset", "timed out", "dns error", "network is unreachable", "failed to lookup", "tls", "pulling"]) {
        "Se ha cortado la conexión a Internet mientras se descargaba Kaze OS. Comprueba la red y vuelve a intentarlo: no se ha perdido nada más que lo que ya se había borrado del disco."
    } else if hay(&["device or resource busy", "is mounted", "in use"]) {
        "El disco está ocupado: algo lo está usando. Cierra las ventanas del explorador de archivos que lo tengan abierto, o reinicia el USB, y vuelve a intentarlo."
    } else if hay(&["input/output error", "i/o error", "medium error"]) {
        "El disco ha dado errores al escribir. Puede que esté dañado: prueba con otro disco."
    } else if hay(&["a password is required", "sudo:"]) {
        "El instalador no tiene permiso de administrador. Solo funciona desde Kaze OS en vivo (arrancado desde el USB)."
    } else {
        "Algo ha fallado durante la instalación. Abajo tienes el registro completo; puedes volver a intentarlo."
    }
}

/// 125 → "2 min", 40 → "menos de 1 min"
pub fn duracion(segundos: u64) -> String {
    if segundos < 60 {
        "menos de 1 min".into()
    } else if segundos < 3600 {
        format!("{} min", (segundos + 30) / 60)
    } else {
        format!("{} h {} min", segundos / 3600, (segundos % 3600) / 60)
    }
}

/// 3 400 000 000 → "3,4 GB"
pub fn cuanto(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9).replace('.', ",")
    } else {
        format!("{:.0} MB", b / 1e6)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn ordenes_del_ayudante() {
        assert_eq!(leer("@kaze fase descargar"), Linea::Fase(Fase::Descargar));
        assert_eq!(leer("@kaze avance 42"), Linea::Avance(42));
        assert_eq!(leer("@kaze avance 250"), Linea::Avance(100));
        assert_eq!(leer("@kaze error bootc ha terminado con un error (código 1)"), Linea::Error("bootc ha terminado con un error (código 1)".into()));
        assert_eq!(leer("@kaze fin"), Linea::Fin);
        assert_eq!(leer("@kaze fase inventada"), Linea::Texto);
        assert_eq!(leer("@kaze origen usb"), Linea::Origen(true));
        assert_eq!(leer("@kaze origen red"), Linea::Origen(false));
        assert_eq!(leer("@kaze descarga 4900000000"), Linea::Descarga(4_900_000_000));
    }

    #[test]
    fn lo_que_escribe_bootc() {
        assert_eq!(leer("layers already present: 0; layers needed: 68 (4.1 GB)"), Linea::Descarga(4_100_000_000));
        assert_eq!(leer("layers already present: 3; layers needed: 2 (812.5 MB)"), Linea::Descarga(812_500_000));
        assert_eq!(leer("Deploying container image"), Linea::Fase(Fase::Descargar));
        assert_eq!(leer("Running bootupctl to install bootloader"), Linea::Fase(Fase::Arranque));
        assert_eq!(leer("Trimming root"), Linea::Fase(Fase::Arranque));
        assert_eq!(leer("@kaze fase compactar"), Linea::Fase(Fase::Compactar));
        assert_eq!(leer("Installing image: docker://ghcr.io/x/y"), Linea::Texto);
    }

    #[test]
    fn la_barra_no_retrocede_ni_se_pasa() {
        assert_eq!(avance(Fase::Preparar, 0, 0, 0.0), 0.0);
        let mitad = avance(Fase::Descargar, 2_000, 4_000, 0.0);
        assert!((mitad - 0.445).abs() < 0.001);
        assert!((avance(Fase::Descargar, 9_000, 4_000, 0.0) - 0.86).abs() < 0.001);
        let mut antes = 0.0;
        for fase in FASES {
            for segundos in [0.0, 5.0, 60.0, 600.0] {
                let ahora = avance(fase, 4_000, 4_000, segundos);
                assert!(ahora >= antes && ahora <= 1.0);
                antes = ahora;
            }
        }
    }

    #[test]
    fn pistas_y_textos() {
        assert!(pista("error: Pulling: error sending request").contains("Internet"));
        assert!(pista("Origen: oci:/usr/share/kaze/imagen\nerror: Pulling: unexpected EOF").contains("USB"));
        assert!(pista("mkfs: /dev/sda1: Device or resource busy").contains("ocupado"));
        assert!(pista("otra cosa").contains("registro"));
        assert_eq!(duracion(40), "menos de 1 min");
        assert_eq!(duracion(125), "2 min");
        assert_eq!(duracion(3700), "1 h 1 min");
        assert_eq!(cuanto(3_400_000_000), "3,4 GB");
        assert_eq!(cuanto(52_000_000), "52 MB");
    }
}
