//! El disco donde está Kaze. Si va por un puerto USB lento (2.0), todo tarda
//! más en abrir sin que se vea por qué: se avisa una vez para que se cambie de
//! puerto.

use std::path::{Path, PathBuf};

use gtk::glib;

use crate::avisos::Avisos;

/// De `/proc/self/mountinfo`, la partición donde está el sistema ("sdb3",
/// "nvme0n1p3", "dm-0"…).
pub fn disco_del_sistema(montajes: &str) -> Option<String> {
    let montado_en = |sitio: &str| {
        montajes.lines().find_map(|linea| {
            let (antes, despues) = linea.split_once(" - ")?;
            if antes.split_whitespace().nth(4)? != sitio {
                return None;
            }
            let origen = despues.split_whitespace().nth(1)?;
            let nombre = origen.strip_prefix("/dev/")?;
            Some(nombre.rsplit('/').next().unwrap_or(nombre).to_string())
        })
    };
    ["/sysroot", "/var", "/"].into_iter().find_map(montado_en)
}

/// La velocidad del puerto USB por el que va un disco, en megabits por segundo
/// (480: USB 2.0; 5000 o más: USB 3). `None` si no va por USB.
pub fn velocidad_usb(sistema: &Path, disco: &str) -> Option<u32> {
    let mut nombre = disco.to_string();
    // Un disco cifrado o repartido en varios: se mira el de debajo
    for _ in 0..3 {
        let debajo = std::fs::read_dir(sistema.join("class/block").join(&nombre).join("slaves"))
            .ok()
            .and_then(|mut lista| lista.next())
            .and_then(|primero| primero.ok())
            .map(|primero| primero.file_name().to_string_lossy().into_owned());
        match debajo {
            Some(otro) => nombre = otro,
            None => break,
        }
    }
    let ruta = std::fs::canonicalize(sistema.join("class/block").join(&nombre)).ok()?;
    let raiz = std::fs::canonicalize(sistema).ok()?;
    ruta.ancestors()
        .take_while(|carpeta| carpeta.starts_with(&raiz) && *carpeta != raiz)
        .filter(|carpeta| carpeta.components().any(|parte| parte.as_os_str().to_string_lossy().starts_with("usb")))
        .find_map(|carpeta| std::fs::read_to_string(carpeta.join("speed")).ok()?.trim().parse().ok())
}

/// El disco del sistema y, si va por USB, a qué velocidad.
pub fn del_equipo() -> Option<(String, Option<u32>)> {
    let raiz = std::env::var_os("KAZE_DISCO_PRUEBA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"));
    let montajes = std::fs::read_to_string(raiz.join("proc/self/mountinfo")).ok()?;
    let disco = disco_del_sistema(&montajes)?;
    let velocidad = velocidad_usb(&raiz.join("sys"), &disco);
    Some((disco, velocidad))
}

/// Por debajo de esto es un USB 2.0 (o más viejo).
const USB_RAPIDO: u32 = 5000;

/// Avisa, una vez por arranque del equipo, si Kaze está en un USB lento.
pub fn vigilar(avisos: Avisos) {
    glib::timeout_add_local_once(std::time::Duration::from_secs(25), move || {
        let Some((_, Some(velocidad))) = del_equipo() else { return };
        if velocidad >= USB_RAPIDO {
            return;
        }
        let marca = glib::user_runtime_dir().join("kaze-disco-lento");
        if marca.exists() {
            return;
        }
        let _ = std::fs::write(marca, "");
        avisos.publicar_sistema(
            "Kaze",
            "disco",
            "Kaze está en un puerto USB lento",
            "El disco del sistema está conectado a un USB 2.0 y todo tarda más en abrir. Con el equipo \
             apagado, cámbialo a un puerto USB 3 (suelen ser azules) y lo notarás.",
            false,
            &[],
            |_| {},
        );
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const MONTAJES: &str = "\
72 1 0:35 / / ro,relatime shared:1 - overlay composefs ro,seclabel
36 72 0:31 /root /sysroot ro,relatime shared:2 - btrfs /dev/sdb3 rw,seclabel,compress=zstd:1
40 72 0:31 /home /var/home rw,relatime shared:3 - btrfs /dev/sdb3 rw,seclabel
41 72 8:18 / /boot rw,relatime shared:4 - ext4 /dev/sdb2 rw,seclabel
";

    #[test]
    fn el_disco_donde_esta_el_sistema() {
        assert_eq!(disco_del_sistema(MONTAJES).as_deref(), Some("sdb3"));
        let cifrado = "30 1 253:0 / / rw - ext4 /dev/mapper/luks-1234 rw\n";
        assert_eq!(disco_del_sistema(cifrado).as_deref(), Some("luks-1234"));
        assert_eq!(disco_del_sistema("30 1 0:5 / / rw - tmpfs tmpfs rw\n"), None);
    }

    #[test]
    fn a_que_velocidad_va_su_puerto() {
        let sistema = std::env::temp_dir().join(format!("kaze-disco-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&sistema);
        let por_usb = sistema.join("devices/pci0000:00/usb1/1-8/1-8:1.0/host6/target6:0:0/6:0:0:0/block/sdb/sdb3");
        let interno = sistema.join("devices/pci0000:00/0000:00:01.1/nvme/nvme0/nvme0n1/nvme0n1p3");
        std::fs::create_dir_all(&por_usb).unwrap();
        std::fs::create_dir_all(&interno).unwrap();
        std::fs::create_dir_all(sistema.join("class/block")).unwrap();
        std::fs::write(sistema.join("devices/pci0000:00/usb1/speed"), "480\n").unwrap();
        std::fs::write(sistema.join("devices/pci0000:00/usb1/1-8/speed"), "5000\n").unwrap();
        std::os::unix::fs::symlink(&por_usb, sistema.join("class/block/sdb3")).unwrap();
        std::os::unix::fs::symlink(&interno, sistema.join("class/block/nvme0n1p3")).unwrap();
        assert_eq!(velocidad_usb(&sistema, "sdb3"), Some(5000));
        std::fs::write(sistema.join("devices/pci0000:00/usb1/1-8/speed"), "480\n").unwrap();
        assert_eq!(velocidad_usb(&sistema, "sdb3"), Some(480));
        assert_eq!(velocidad_usb(&sistema, "nvme0n1p3"), None);
        assert_eq!(velocidad_usb(&sistema, "no-existe"), None);
        let _ = std::fs::remove_dir_all(&sistema);
    }
}
