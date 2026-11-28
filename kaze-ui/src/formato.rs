//! Cómo se escriben tamaños, fechas y cantidades (a la española).

use gtk::glib;

/// "0 bytes", "1 byte", "512 bytes", "12,4 KB", "3,1 MB", "1,25 GB"…
pub fn tamano(bytes: u64) -> String {
    const UNIDADES: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return if bytes == 1 { "1 byte".into() } else { format!("{bytes} bytes") };
    }
    let mut valor = bytes as f64 / 1024.0;
    let mut unidad = 0;
    while valor >= 1024.0 && unidad < UNIDADES.len() - 1 {
        valor /= 1024.0;
        unidad += 1;
    }
    let texto = if valor >= 100.0 {
        format!("{valor:.0}")
    } else if valor >= 10.0 {
        format!("{valor:.1}")
    } else {
        format!("{valor:.2}")
    };
    // Sin ceros que no aportan ("12,0" → "12") y con coma decimal
    let texto = if texto.contains('.') {
        texto.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        texto
    };
    format!("{} {}", texto.replace('.', ","), UNIDADES[unidad])
}

/// "1 elemento", "3 elementos".
pub fn elementos(cantidad: usize) -> String {
    if cantidad == 1 {
        "1 elemento".into()
    } else {
        format!("{} elementos", miles(cantidad as u64))
    }
}

/// 1234567 → "1.234.567".
pub fn miles(numero: u64) -> String {
    let texto = numero.to_string();
    let mut resultado = String::new();
    for (indice, c) in texto.chars().enumerate() {
        if indice > 0 && (texto.len() - indice).is_multiple_of(3) {
            resultado.push('.');
        }
        resultado.push(c);
    }
    resultado
}

/// "28/11/2026 12:45" (en tu zona horaria).
pub fn fecha(fecha: &glib::DateTime) -> String {
    fecha
        .to_local()
        .ok()
        .and_then(|local| local.format("%d/%m/%Y %H:%M").ok())
        .map(|t| t.to_string())
        .unwrap_or_default()
}

/// Lo mismo, desde la hora de un archivo.
pub fn fecha_sistema(momento: std::time::SystemTime) -> String {
    let segundos = momento
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    glib::DateTime::from_unix_local(segundos).map(|f| fecha(&f)).unwrap_or_default()
}

/// Para ordenar nombres como Windows: sin distinguir mayúsculas ni tildes y con los
/// números por su valor ("foto 2" va antes que "foto 10").
pub fn comparar_nombres(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (clave(a), clave(b));
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let numero = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut texto = String::new();
                    while let Some(c) = it.peek().copied().filter(|c| c.is_ascii_digit()) {
                        texto.push(c);
                        it.next();
                    }
                    texto
                };
                let (n, m) = (numero(&mut x), numero(&mut y));
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let orden = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
                if orden != std::cmp::Ordering::Equal {
                    return orden;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

/// ¿Contiene `texto` lo `buscado`? Sin distinguir mayúsculas ni tildes ("cancion" encuentra "Canción").
pub fn contiene(texto: &str, buscado: &str) -> bool {
    clave(texto).contains(&clave(buscado))
}

/// Minúsculas y sin tildes.
fn clave(texto: &str) -> String {
    texto
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            otro => otro,
        })
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn orden_natural() {
        use std::cmp::Ordering::*;
        assert_eq!(comparar_nombres("foto 2.png", "foto 10.png"), Less);
        assert_eq!(comparar_nombres("Árbol", "arena"), Less);
        assert_eq!(comparar_nombres("Árbol", "arbusto"), Less);
        assert_eq!(comparar_nombres("b", "A"), Greater);
        assert_eq!(comparar_nombres("v1.2", "v1.10"), Less);
        assert_eq!(comparar_nombres("x", "x"), Equal);
    }

    #[test]
    fn tamanos_a_la_espanola() {
        assert_eq!(tamano(0), "0 bytes");
        assert_eq!(tamano(1), "1 byte");
        assert_eq!(tamano(1000), "1000 bytes");
        assert_eq!(tamano(1024), "1 KB");
        assert_eq!(tamano(12_700), "12,4 KB");
        assert_eq!(tamano(3 * 1024 * 1024 + 200_000), "3,19 MB");
        assert_eq!(tamano(500 * 1024 * 1024), "500 MB");
        assert_eq!(elementos(1), "1 elemento");
        assert_eq!(elementos(1234), "1.234 elementos");
        assert_eq!(miles(1_234_567), "1.234.567");
    }
}
