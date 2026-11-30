//! Que las apps de Qt y de KDE (Dolphin, Okular, Gwenview, Konsole…) sigan el
//! tema de Kaze: claro u oscuro, y con tu color de énfasis.
//!
//! Esas apps no miran lo que miran las de GTK: leen los colores de
//! `~/.config/kdeglobals` y del "esquema de colores" que ahí se nombra. Cada vez
//! que cambias el tema, Kaze:
//!
//! 1. escribe sus esquemas (`~/.local/share/color-schemes/KazeClaro.colors` y
//!    `KazeOscuro.colors`), con tu color de énfasis;
//! 2. apunta el que toca en `kdeglobals` (y copia ahí los colores, que es donde
//!    los buscan algunas apps), sin tocar nada más del archivo;
//! 3. avisa a las apps abiertas para que cambien al momento.
//!
//! Solo en la sesión de Kaze: en desarrollo, dentro de otro escritorio, no
//! tocamos tu configuración de KDE.

use std::path::PathBuf;

use gtk::{gio, glib, prelude::*};
use kaze_ipc::{Acento, Apariencia, Tema};

type Color = (u8, u8, u8);

/// Los colores de Kaze para un tema, con los nombres que usa KDE.
struct Paleta {
    ventana: Color,
    ventana_alt: Color,
    vista: Color,
    vista_alt: Color,
    boton: Color,
    boton_alt: Color,
    aviso: Color,
    texto: Color,
    texto_flojo: Color,
    enlace: Color,
    visitado: Color,
    negativo: Color,
    neutro: Color,
    positivo: Color,
    acento: Color,
    texto_acento: Color,
}

fn paleta(tema: Tema, acento: Acento) -> Paleta {
    let (acento, texto_acento) = (acento.rgb(tema), Acento::rgb_texto(tema));
    match tema {
        Tema::Oscuro => Paleta {
            ventana: (27, 27, 31),
            ventana_alt: (22, 22, 25),
            vista: (22, 22, 25),
            vista_alt: (27, 27, 31),
            boton: (44, 44, 50),
            boton_alt: (35, 35, 40),
            aviso: (35, 35, 40),
            texto: (236, 236, 240),
            texto_flojo: (150, 150, 158),
            enlace: (143, 176, 240),
            visitado: (185, 158, 245),
            negativo: (242, 130, 120),
            neutro: (245, 176, 120),
            positivo: (143, 214, 168),
            acento,
            texto_acento,
        },
        Tema::Claro => Paleta {
            ventana: (247, 247, 249),
            ventana_alt: (238, 238, 242),
            vista: (255, 255, 255),
            vista_alt: (247, 247, 249),
            boton: (255, 255, 255),
            boton_alt: (238, 238, 242),
            aviso: (255, 255, 255),
            texto: (28, 28, 33),
            texto_flojo: (110, 110, 120),
            enlace: (47, 100, 214),
            visitado: (116, 76, 212),
            negativo: (196, 43, 28),
            neutro: (184, 98, 20),
            positivo: (43, 134, 82),
            acento,
            texto_acento,
        },
    }
}

/// Los grupos de colores (`[Colors:Window]`…) con sus claves y valores.
fn grupos(tema: Tema, acento: Acento) -> Vec<(String, Vec<(&'static str, String)>)> {
    let p = paleta(tema, acento);
    let c = |(r, g, b): Color| format!("{r},{g},{b}");
    let grupo = |nombre: &str, fondo: Color, alterno: Color, texto: Color| {
        (
            format!("Colors:{nombre}"),
            vec![
                ("BackgroundNormal", c(fondo)),
                ("BackgroundAlternate", c(alterno)),
                ("ForegroundNormal", c(texto)),
                ("ForegroundInactive", c(if nombre == "Selection" { texto } else { p.texto_flojo })),
                ("ForegroundActive", c(if nombre == "Selection" { texto } else { p.acento })),
                ("ForegroundLink", c(if nombre == "Selection" { texto } else { p.enlace })),
                ("ForegroundVisited", c(if nombre == "Selection" { texto } else { p.visitado })),
                ("ForegroundNegative", c(p.negativo)),
                ("ForegroundNeutral", c(p.neutro)),
                ("ForegroundPositive", c(p.positivo)),
                ("DecorationFocus", c(p.acento)),
                ("DecorationHover", c(p.acento)),
            ],
        )
    };
    // Las zonas "complementarias" (barras oscuras de algunas apps) siempre van en oscuro
    let oscura = paleta(Tema::Oscuro, acento);
    vec![
        grupo("Window", p.ventana, p.ventana_alt, p.texto),
        grupo("View", p.vista, p.vista_alt, p.texto),
        grupo("Button", p.boton, p.boton_alt, p.texto),
        grupo("Selection", p.acento, p.acento, p.texto_acento),
        grupo("Tooltip", p.aviso, p.ventana_alt, p.texto),
        grupo("Header", p.ventana, p.ventana_alt, p.texto),
        grupo("Header][Inactive", p.ventana, p.ventana_alt, p.texto),
        grupo("Complementary", oscura.ventana_alt, oscura.ventana, oscura.texto),
        (
            "WM".to_string(),
            vec![
                ("activeBackground", c(p.ventana)),
                ("activeForeground", c(p.texto)),
                ("inactiveBackground", c(p.ventana)),
                ("inactiveForeground", c(p.texto_flojo)),
                ("activeBlend", c(p.texto)),
                ("inactiveBlend", c(p.texto_flojo)),
            ],
        ),
    ]
}

fn nombre_esquema(tema: Tema) -> &'static str {
    match tema {
        Tema::Oscuro => "KazeOscuro",
        Tema::Claro => "KazeClaro",
    }
}

/// El archivo del esquema de colores (`KazeClaro.colors` / `KazeOscuro.colors`).
pub fn esquema(tema: Tema, acento: Acento) -> String {
    let nombre = match tema {
        Tema::Oscuro => "Kaze oscuro",
        Tema::Claro => "Kaze claro",
    };
    let mut texto = String::new();
    for (grupo, claves) in grupos(tema, acento) {
        texto.push_str(&format!("[{grupo}]\n"));
        for (clave, valor) in claves {
            texto.push_str(&format!("{clave}={valor}\n"));
        }
        texto.push('\n');
    }
    texto.push_str(&format!("[General]\nColorScheme={}\nName={nombre}\nshadeSortColumn=true\n\n", nombre_esquema(tema)));
    texto.push_str("[KDE]\ncontrast=4\n");
    texto
}

/// `kdeglobals` con el tema de Kaze puesto. Lo demás del archivo (fuentes, tus
/// otros ajustes de las apps de KDE) se queda como estaba.
pub fn kdeglobals(actual: &str, tema: Tema, acento: Acento) -> String {
    let mut cambios = grupos(tema, acento);
    cambios.push(("General".to_string(), vec![("ColorScheme", nombre_esquema(tema).to_string())]));
    let iconos = match tema {
        Tema::Oscuro => "Papirus-Dark",
        Tema::Claro => "Papirus",
    };
    cambios.push(("Icons".to_string(), vec![("Theme", iconos.to_string())]));
    cambios.push(("KDE".to_string(), vec![("widgetStyle", "Breeze".to_string())]));

    // El archivo, grupo a grupo, en su orden
    let mut archivo: Vec<(String, Vec<String>)> = vec![(String::new(), Vec::new())];
    for linea in actual.lines() {
        let limpia = linea.trim();
        if limpia.starts_with('[') && limpia.ends_with(']') {
            archivo.push((limpia[1..limpia.len() - 1].to_string(), Vec::new()));
        } else if let Some((_, lineas)) = archivo.last_mut() {
            lineas.push(linea.to_string());
        }
    }
    for (grupo, claves) in cambios {
        let lineas = match archivo.iter_mut().find(|(nombre, _)| *nombre == grupo) {
            Some((_, lineas)) => lineas,
            None => {
                archivo.push((grupo, Vec::new()));
                &mut archivo.last_mut().expect("recién añadido").1
            }
        };
        for (clave, valor) in claves {
            let nueva = format!("{clave}={valor}");
            match lineas.iter_mut().find(|l| l.split_once('=').is_some_and(|(c, _)| c.trim() == clave)) {
                Some(linea) => *linea = nueva,
                None => {
                    // Antes de las líneas en blanco del final del grupo
                    let fin = lineas.iter().rposition(|l| !l.trim().is_empty()).map(|n| n + 1).unwrap_or(0);
                    lineas.insert(fin, nueva);
                }
            }
        }
    }
    let mut texto = String::new();
    for (grupo, lineas) in &archivo {
        if !grupo.is_empty() {
            texto.push_str(&format!("[{grupo}]\n"));
        }
        let fin = lineas.iter().rposition(|l| !l.trim().is_empty()).map(|n| n + 1).unwrap_or(0);
        for linea in &lineas[..fin] {
            texto.push_str(linea);
            texto.push('\n');
        }
        if fin > 0 || !grupo.is_empty() {
            texto.push('\n');
        }
    }
    texto
}

fn en_kaze() -> bool {
    std::env::var_os("KAZE_TEMA_QT").is_some()
        || std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').next() == Some("Kaze"))
}

/// Pone el tema de Kaze a las apps de Qt/KDE y avisa a las que están abiertas.
pub fn avisar(apariencia: &Apariencia) {
    if !en_kaze() {
        return;
    }
    let (tema, acento) = (apariencia.tema, apariencia.acento);
    let esquemas = glib::user_data_dir().join("color-schemes");
    let _ = std::fs::create_dir_all(&esquemas);
    for cual in [Tema::Claro, Tema::Oscuro] {
        let _ = std::fs::write(esquemas.join(format!("{}.colors", nombre_esquema(cual))), esquema(cual, acento));
    }
    let ruta: PathBuf = glib::user_config_dir().join("kdeglobals");
    let actual = std::fs::read_to_string(&ruta).unwrap_or_default();
    let nuevo = kdeglobals(&actual, tema, acento);
    if nuevo != actual {
        let temporal = ruta.with_extension("kaze");
        if std::fs::write(&temporal, &nuevo).is_ok() {
            let _ = std::fs::rename(&temporal, &ruta);
        }
    }
    // A las apps abiertas: "han cambiado los colores" (y los iconos)
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return };
    for que in [0i32, 4] {
        let _ = bus.emit_signal(None, "/KGlobalSettings", "org.kde.KGlobalSettings", "notifyChange", Some(&(que, 0i32).to_variant()));
    }
    let mut cambiado = std::collections::HashMap::new();
    cambiado.insert("General".to_string(), vec![b"ColorScheme".to_vec()]);
    cambiado.insert("Icons".to_string(), vec![b"Theme".to_vec()]);
    let _ = bus.emit_signal(None, "/kdeglobals", "org.kde.kconfig.notify", "ConfigChanged", Some(&(cambiado,).to_variant()));
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_esquema_tiene_todo() {
        let oscuro = esquema(Tema::Oscuro, Acento::Azul);
        for grupo in ["[Colors:Window]", "[Colors:View]", "[Colors:Button]", "[Colors:Selection]", "[Colors:Tooltip]", "[WM]"] {
            assert!(oscuro.contains(grupo), "{grupo}");
        }
        assert!(oscuro.contains("Name=Kaze oscuro"));
        // Texto claro sobre fondo oscuro, y al revés
        assert!(oscuro.contains("[Colors:View]\nBackgroundNormal=22,22,25\nBackgroundAlternate=27,27,31\nForegroundNormal=236,236,240"));
        let claro = esquema(Tema::Claro, Acento::Verde);
        assert!(claro.contains("[Colors:View]\nBackgroundNormal=255,255,255\nBackgroundAlternate=247,247,249\nForegroundNormal=28,28,33"));
        // La selección, con tu color de énfasis
        assert!(claro.contains("[Colors:Selection]\nBackgroundNormal=43,134,82"));
    }

    #[test]
    fn kdeglobals_respeta_lo_demas() {
        let antes = "[General]\nColorScheme=BreezeDark\nfont=Inter,10\n\n[Icons]\nTheme=breeze\n\n[MiApp]\nalgo=1\n";
        let despues = kdeglobals(antes, Tema::Claro, Acento::Azul);
        assert!(despues.contains("[General]\nColorScheme=KazeClaro\nfont=Inter,10\n"));
        assert!(despues.contains("[Icons]\nTheme=Papirus\n"));
        assert!(despues.contains("[MiApp]\nalgo=1\n"));
        assert!(despues.contains("[Colors:Window]\nBackgroundNormal=247,247,249"));
        assert!(despues.contains("[KDE]\nwidgetStyle=Breeze\n"));
        // Cambiar otra vez no duplica nada
        let oscuro = kdeglobals(&despues, Tema::Oscuro, Acento::Azul);
        assert_eq!(oscuro.matches("ColorScheme=").count(), 1);
        assert_eq!(oscuro.matches("[Colors:Window]").count(), 1);
        assert!(oscuro.contains("ColorScheme=KazeOscuro"));
        assert!(oscuro.contains("Theme=Papirus-Dark"));
        assert_eq!(kdeglobals(&oscuro, Tema::Oscuro, Acento::Azul), oscuro);
        // Desde cero
        assert!(kdeglobals("", Tema::Oscuro, Acento::Rosa).starts_with("[Colors:Window]\n"));
    }
}
