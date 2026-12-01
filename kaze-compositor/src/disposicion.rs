//! Varias pantallas: cuáles se usan, dónde va cada una en el escritorio y cuál es
//! la principal.
//!
//! Se recuerda por cada combinación de pantallas conectadas (el portátil solo, el
//! portátil con el monitor de casa, con el del trabajo…), en
//! `~/.config/kaze/pantallas.json`. Aquí solo se decide; encender, apagar y mover
//! las pantallas de verdad lo hace `sesion.rs`.

use std::collections::BTreeMap;

use kaze_ipc::ModoPantallas;
use serde::{Deserialize, Serialize};
use smithay::utils::{Logical, Point, Rectangle, Size};

/// Lo elegido para una combinación de pantallas.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Disposicion {
    #[serde(default)]
    pub modo: ModoPantallas,
    /// La pantalla principal (si no se ha elegido: el monitor, antes que el portátil)
    #[serde(default)]
    pub principal: Option<String>,
    /// Dónde va cada pantalla (x, y)
    #[serde(default)]
    pub posiciones: BTreeMap<String, (i32, i32)>,
    /// La resolución y la frecuencia elegidas para cada una (ancho, alto, Hz; 0 Hz: la más alta)
    #[serde(default)]
    pub modos: BTreeMap<String, (i32, i32, i32)>,
}

/// Una pantalla conectada.
#[derive(Debug, Clone, PartialEq)]
pub struct Conectada {
    pub nombre: String,
    /// La del propio portátil
    pub interna: bool,
}

/// El nombre con el que se guarda una combinación de pantallas.
pub fn clave(conectadas: &[Conectada]) -> String {
    let mut nombres: Vec<&str> = conectadas.iter().map(|c| c.nombre.as_str()).collect();
    nombres.sort_unstable();
    nombres.join("+")
}

/// Las pantallas que tienen que estar encendidas. Con la tapa cerrada y un monitor
/// enchufado, la del portátil no cuenta; "solo una" apaga las demás (si esa ya no
/// está, se usan todas). Nunca se queda todo apagado.
pub fn encendidas(conectadas: &[Conectada], modo: &ModoPantallas, tapa_cerrada: bool) -> Vec<String> {
    let hay_externa = conectadas.iter().any(|c| !c.interna);
    let candidatas: Vec<&Conectada> =
        conectadas.iter().filter(|c| !(tapa_cerrada && hay_externa && c.interna)).collect();
    if let ModoPantallas::Solo { pantalla } = modo
        && candidatas.iter().any(|c| &c.nombre == pantalla)
    {
        return vec![pantalla.clone()];
    }
    candidatas.into_iter().map(|c| c.nombre.clone()).collect()
}

/// La pantalla principal entre las encendidas: la elegida, si está; si no, el
/// primer monitor; si no hay, la del portátil.
pub fn principal(encendidas: &[Conectada], elegida: Option<&str>) -> Option<String> {
    if let Some(elegida) = elegida
        && encendidas.iter().any(|c| c.nombre == elegida)
    {
        return Some(elegida.to_string());
    }
    encendidas.iter().find(|c| !c.interna).or_else(|| encendidas.first()).map(|c| c.nombre.clone())
}

/// ¿Se tocan dos pantallas por un lado? (y no solo por una esquina)
fn pegadas(a: Rectangle<i32, Logical>, b: Rectangle<i32, Logical>) -> bool {
    let comparten_alto = a.loc.y < b.loc.y + b.size.h && b.loc.y < a.loc.y + a.size.h;
    let comparten_ancho = a.loc.x < b.loc.x + b.size.w && b.loc.x < a.loc.x + a.size.w;
    let lado_a_lado = a.loc.x + a.size.w == b.loc.x || b.loc.x + b.size.w == a.loc.x;
    let una_sobre_otra = a.loc.y + a.size.h == b.loc.y || b.loc.y + b.size.h == a.loc.y;
    (lado_a_lado && comparten_alto) || (una_sobre_otra && comparten_ancho)
}

/// ¿Vale una colocación? Sin pantallas montadas una encima de otra y todas
/// unidas (si quedara una suelta, el ratón no podría llegar a ella).
pub fn colocacion_valida(zonas: &[Rectangle<i32, Logical>]) -> bool {
    for (i, a) in zonas.iter().enumerate() {
        if zonas.iter().skip(i + 1).any(|b| a.overlaps(*b)) {
            return false;
        }
    }
    if zonas.len() < 2 {
        return true;
    }
    let mut unidas = vec![0usize];
    let mut pendientes: Vec<usize> = (1..zonas.len()).collect();
    while let Some(posicion) = pendientes.iter().position(|&p| unidas.iter().any(|&u| pegadas(zonas[u], zonas[p]))) {
        unidas.push(pendientes.remove(posicion));
    }
    pendientes.is_empty()
}

/// Dónde va cada pantalla encendida. `pantallas`: nombre, si es la del portátil y
/// su tamaño lógico. Si lo guardado vale para estos tamaños, eso; si no, una al
/// lado de otra con la del portátil a la izquierda. La de más arriba a la
/// izquierda siempre empieza en (0, 0).
pub fn colocar(
    pantallas: &[(Conectada, Size<i32, Logical>)],
    guardadas: &BTreeMap<String, (i32, i32)>,
) -> Vec<(String, Point<i32, Logical>)> {
    let elegidas: Option<Vec<Rectangle<i32, Logical>>> = pantallas
        .iter()
        .map(|(c, tamano)| guardadas.get(&c.nombre).map(|&(x, y)| Rectangle::new(Point::from((x, y)), *tamano)))
        .collect();
    if let Some(zonas) = elegidas
        && colocacion_valida(&zonas)
    {
        let x0 = zonas.iter().map(|z| z.loc.x).min().unwrap_or(0);
        let y0 = zonas.iter().map(|z| z.loc.y).min().unwrap_or(0);
        return pantallas
            .iter()
            .zip(zonas)
            .map(|((c, _), z)| (c.nombre.clone(), z.loc - Point::from((x0, y0))))
            .collect();
    }
    let mut orden: Vec<&(Conectada, Size<i32, Logical>)> = pantallas.iter().collect();
    orden.sort_by_key(|(c, _)| !c.interna);
    let mut x = 0;
    orden
        .into_iter()
        .map(|(c, tamano)| {
            let donde = Point::from((x, 0));
            x += tamano.w;
            (c.nombre.clone(), donde)
        })
        .collect()
}

/// Las pantallas han cambiado de sitio (o alguna se ha apagado): dónde va ahora
/// lo que estaba en `punto`. Lo que estaba en una pantalla sigue en ella, en el
/// mismo sitio de la pantalla; si esa pantalla ya no está, pasa a la principal.
pub fn trasladar(
    punto: Point<i32, Logical>,
    antes: &[(String, Rectangle<i32, Logical>)],
    despues: &[(String, Rectangle<i32, Logical>)],
    principal: Option<&str>,
) -> Point<i32, Logical> {
    let Some((nombre, vieja)) = antes.iter().find(|(_, zona)| zona.contains(punto)) else { return punto };
    let nueva = despues
        .iter()
        .find(|(n, _)| n == nombre)
        .or_else(|| despues.iter().find(|(n, _)| Some(n.as_str()) == principal))
        .or_else(|| despues.first());
    match nueva {
        Some((_, nueva)) => nueva.loc + (punto - vieja.loc),
        None => punto,
    }
}

fn archivo() -> Option<std::path::PathBuf> {
    crate::fondo::carpeta_config().map(|c| c.join("pantallas.json"))
}

/// Lo guardado para una combinación de pantallas (o lo de siempre, si no hay nada).
pub fn cargar(clave: &str) -> Disposicion {
    archivo()
        .and_then(|a| std::fs::read_to_string(a).ok())
        .and_then(|texto| serde_json::from_str::<BTreeMap<String, Disposicion>>(&texto).ok())
        .and_then(|mut todas| todas.remove(clave))
        .unwrap_or_default()
}

pub fn guardar(clave: &str, disposicion: &Disposicion) {
    let Some(archivo) = archivo() else { return };
    let mut todas: BTreeMap<String, Disposicion> = std::fs::read_to_string(&archivo)
        .ok()
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default();
    todas.insert(clave.to_string(), disposicion.clone());
    if let Some(carpeta) = archivo.parent() {
        let _ = std::fs::create_dir_all(carpeta);
    }
    if let Ok(texto) = serde_json::to_string_pretty(&todas) {
        let _ = std::fs::write(archivo, texto);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn pantalla(nombre: &str, interna: bool) -> Conectada {
        Conectada { nombre: nombre.into(), interna }
    }

    fn portatil_y_monitor() -> Vec<Conectada> {
        vec![pantalla("HDMI-A-1", false), pantalla("eDP-1", true)]
    }

    #[test]
    fn la_clave_no_depende_del_orden() {
        let al_reves: Vec<Conectada> = portatil_y_monitor().into_iter().rev().collect();
        assert_eq!(clave(&portatil_y_monitor()), "HDMI-A-1+eDP-1");
        assert_eq!(clave(&al_reves), "HDMI-A-1+eDP-1");
    }

    #[test]
    fn cuales_se_encienden() {
        let las_dos = portatil_y_monitor();
        assert_eq!(encendidas(&las_dos, &ModoPantallas::Ampliar, false).len(), 2);
        assert_eq!(encendidas(&las_dos, &ModoPantallas::Duplicar, false).len(), 2);
        // Tapa cerrada con monitor: solo el monitor
        assert_eq!(encendidas(&las_dos, &ModoPantallas::Ampliar, true), vec!["HDMI-A-1".to_string()]);
        // Solo una
        let solo_portatil = ModoPantallas::Solo { pantalla: "eDP-1".into() };
        assert_eq!(encendidas(&las_dos, &solo_portatil, false), vec!["eDP-1".to_string()]);
        // …pero con la tapa cerrada no se puede quedar todo apagado
        assert_eq!(encendidas(&las_dos, &solo_portatil, true), vec!["HDMI-A-1".to_string()]);
        // La elegida ya no está enchufada
        let solo_otra = ModoPantallas::Solo { pantalla: "DP-3".into() };
        assert_eq!(encendidas(&las_dos, &solo_otra, false).len(), 2);
        // El portátil solo con la tapa cerrada sigue encendido
        let solo = vec![pantalla("eDP-1", true)];
        assert_eq!(encendidas(&solo, &ModoPantallas::Ampliar, true), vec!["eDP-1".to_string()]);
    }

    #[test]
    fn cual_es_la_principal() {
        let las_dos = portatil_y_monitor();
        assert_eq!(principal(&las_dos, None).as_deref(), Some("HDMI-A-1"));
        assert_eq!(principal(&las_dos, Some("eDP-1")).as_deref(), Some("eDP-1"));
        assert_eq!(principal(&las_dos, Some("DP-9")).as_deref(), Some("HDMI-A-1"));
        assert_eq!(principal(&[pantalla("eDP-1", true)], None).as_deref(), Some("eDP-1"));
        assert_eq!(principal(&[], None), None);
    }

    #[test]
    fn por_defecto_el_portatil_a_la_izquierda() {
        let pantallas = vec![
            (pantalla("HDMI-A-1", false), Size::from((1920, 1080))),
            (pantalla("eDP-1", true), Size::from((1536, 864))),
        ];
        let colocadas = colocar(&pantallas, &BTreeMap::new());
        assert_eq!(colocadas[0], ("eDP-1".to_string(), Point::from((0, 0))));
        assert_eq!(colocadas[1], ("HDMI-A-1".to_string(), Point::from((1536, 0))));
    }

    #[test]
    fn lo_guardado_se_respeta_si_vale() {
        let pantallas = vec![
            (pantalla("HDMI-A-1", false), Size::from((1920, 1080))),
            (pantalla("eDP-1", true), Size::from((1920, 1080))),
        ];
        // El portátil debajo del monitor, guardado con otro origen
        let guardadas = BTreeMap::from([("HDMI-A-1".to_string(), (100, 50)), ("eDP-1".to_string(), (100, 1130))]);
        let colocadas = colocar(&pantallas, &guardadas);
        assert_eq!(colocadas[0], ("HDMI-A-1".to_string(), Point::from((0, 0))));
        assert_eq!(colocadas[1], ("eDP-1".to_string(), Point::from((0, 1080))));
        // Montadas una encima de otra: no vale, se colocan como siempre
        let montadas = BTreeMap::from([("HDMI-A-1".to_string(), (0, 0)), ("eDP-1".to_string(), (500, 0))]);
        assert_eq!(colocar(&pantallas, &montadas)[0].0, "eDP-1");
        // Separadas: tampoco
        let separadas = BTreeMap::from([("HDMI-A-1".to_string(), (0, 0)), ("eDP-1".to_string(), (2500, 0))]);
        assert_eq!(colocar(&pantallas, &separadas)[0].0, "eDP-1");
        // Solo por la esquina: tampoco (el ratón no pasaría)
        let esquina = BTreeMap::from([("HDMI-A-1".to_string(), (0, 0)), ("eDP-1".to_string(), (1920, 1080))]);
        assert_eq!(colocar(&pantallas, &esquina)[0].0, "eDP-1");
    }

    #[test]
    fn las_ventanas_siguen_en_su_pantalla() {
        let z = |x, y, w, h| Rectangle::new(Point::from((x, y)), Size::from((w, h)));
        let ampliado = vec![("eDP-1".to_string(), z(0, 0, 1536, 864)), ("HDMI-A-1".to_string(), z(1536, 0, 1920, 1080))];
        let solo_monitor = vec![("HDMI-A-1".to_string(), z(0, 0, 1920, 1080))];
        let principal = Some("HDMI-A-1");
        // Estaba en el monitor: sigue en el mismo sitio del monitor
        assert_eq!(trasladar(Point::from((1636, 200)), &ampliado, &solo_monitor, principal), Point::from((100, 200)));
        // Estaba en el portátil, que se apaga: pasa al monitor
        assert_eq!(trasladar(Point::from((300, 200)), &ampliado, &solo_monitor, principal), Point::from((300, 200)));
        // Y al volver a ampliar, lo del monitor vuelve con él
        assert_eq!(trasladar(Point::from((100, 200)), &solo_monitor, &ampliado, principal), Point::from((1636, 200)));
        // Las pantallas cambian de lado
        let al_reves = vec![("HDMI-A-1".to_string(), z(0, 0, 1920, 1080)), ("eDP-1".to_string(), z(1920, 0, 1536, 864))];
        assert_eq!(trasladar(Point::from((10, 10)), &ampliado, &al_reves, principal), Point::from((1930, 10)));
        // Lo que no estaba en ninguna pantalla no se toca
        assert_eq!(trasladar(Point::from((9000, 10)), &ampliado, &al_reves, principal), Point::from((9000, 10)));
    }

    #[test]
    fn tres_pantallas_unidas() {
        let z = |x, y, w, h| Rectangle::new(Point::from((x, y)), Size::from((w, h)));
        assert!(colocacion_valida(&[z(0, 0, 100, 100), z(100, 0, 100, 100), z(200, 50, 100, 100)]));
        assert!(!colocacion_valida(&[z(0, 0, 100, 100), z(100, 0, 100, 100), z(300, 0, 100, 100)]));
        assert!(colocacion_valida(&[z(0, 0, 100, 100)]));
    }
}
