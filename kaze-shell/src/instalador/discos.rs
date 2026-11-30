//! Los discos del equipo, tal como los cuenta `lsblk`, para elegir dónde instalar.

use serde::Deserialize;

/// Lo mínimo que tiene que medir el disco (uno "de 25 GB") y lo que recomendamos
/// (uno "de 64 GB"). Los discos miden algo menos de lo que anuncian.
pub const MINIMO: u64 = 24_000_000_000;
pub const RECOMENDADO: u64 = 60_000_000_000;
pub const MINIMO_TEXTO: &str = "25 GB";
pub const RECOMENDADO_TEXTO: &str = "64 GB";

/// La orden que lista los discos.
pub const LSBLK: &[&str] = &[
    "lsblk",
    "-J",
    "-b",
    "-o",
    "NAME,PATH,SIZE,TYPE,TRAN,ROTA,RM,RO,MODEL,VENDOR,FSTYPE,LABEL,MOUNTPOINTS,PARTTYPENAME",
];

#[derive(Deserialize)]
struct Salida {
    blockdevices: Vec<Bloque>,
}

#[derive(Deserialize)]
struct Bloque {
    name: String,
    path: Option<String>,
    size: Option<u64>,
    #[serde(rename = "type")]
    tipo: Option<String>,
    tran: Option<String>,
    rota: Option<bool>,
    rm: Option<bool>,
    ro: Option<bool>,
    model: Option<String>,
    vendor: Option<String>,
    fstype: Option<String>,
    label: Option<String>,
    #[serde(default)]
    mountpoints: Vec<Option<String>>,
    parttypename: Option<String>,
    #[serde(default)]
    children: Vec<Bloque>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase {
    Nvme,
    Ssd,
    Hdd,
    Usb,
    Virtual,
}

impl Clase {
    pub fn nombre(self) -> &'static str {
        match self {
            Clase::Nvme => "SSD NVMe",
            Clase::Ssd => "SSD",
            Clase::Hdd => "Disco duro",
            Clase::Usb => "Disco USB",
            Clase::Virtual => "Disco virtual",
        }
    }

    pub fn icono(self) -> &'static str {
        match self {
            Clase::Usb => "usb",
            Clase::Nvme => "chip",
            _ => "disco",
        }
    }
}

/// Qué hay ahora en el disco (lo que se va a perder).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contenido {
    Vacio,
    Windows,
    Kaze,
    Linux,
    Datos,
}

impl Contenido {
    pub fn nombre(self) -> &'static str {
        match self {
            Contenido::Vacio => "Vacío",
            Contenido::Windows => "Contiene Windows",
            Contenido::Kaze => "Contiene Kaze OS",
            Contenido::Linux => "Contiene otro Linux",
            Contenido::Datos => "Contiene archivos",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Particion {
    pub tamano: u64,
    /// "Windows", "Arranque", "Datos"… para la barra del disco
    pub que: &'static str,
    /// De qué color pintarla (clase de CSS)
    pub color: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disco {
    /// "/dev/sda"
    pub ruta: String,
    /// "Samsung SSD 980 PRO"
    pub modelo: String,
    pub tamano: u64,
    pub clase: Clase,
    pub contenido: Contenido,
    pub particiones: Vec<Particion>,
    /// Es el USB desde el que está arrancado Kaze (o el disco del sistema en marcha)
    pub en_uso: bool,
}

impl Disco {
    /// Por qué no se puede instalar aquí (o `None` si se puede).
    pub fn pega(&self) -> Option<String> {
        if self.en_uso {
            return Some("Kaze OS está funcionando desde aquí".into());
        }
        if self.tamano < MINIMO {
            return Some(format!("Demasiado pequeño: hacen falta {MINIMO_TEXTO}"));
        }
        None
    }
}

/// Lee la salida de `lsblk -J -b`. Solo discos de verdad (ni lectores, ni zram, ni
/// imágenes montadas), ordenados: primero los que sirven, de mayor a menor.
pub fn leer(json: &str) -> Vec<Disco> {
    let Ok(salida) = serde_json::from_str::<Salida>(json) else { return Vec::new() };
    let mut discos: Vec<Disco> = salida.blockdevices.iter().filter_map(disco).collect();
    discos.sort_by(|a, b| a.pega().is_some().cmp(&b.pega().is_some()).then(b.tamano.cmp(&a.tamano)));
    discos
}

fn disco(bloque: &Bloque) -> Option<Disco> {
    let tamano = bloque.size.unwrap_or(0);
    if bloque.tipo.as_deref() != Some("disk")
        || tamano == 0
        || bloque.ro == Some(true)
        || bloque.name.starts_with("zram")
        || bloque.name.starts_with("loop")
        || bloque.name.starts_with("sr")
    {
        return None;
    }
    let transporte = bloque.tran.as_deref().unwrap_or("");
    let clase = if transporte == "usb" || bloque.rm == Some(true) {
        Clase::Usb
    } else if transporte == "nvme" || bloque.name.starts_with("nvme") {
        Clase::Nvme
    } else if transporte == "virtio" || bloque.name.starts_with("vd") {
        Clase::Virtual
    } else if bloque.rota == Some(true) {
        Clase::Hdd
    } else {
        Clase::Ssd
    };
    let modelo = [bloque.vendor.as_deref(), bloque.model.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|parte| !parte.is_empty() && !parte.starts_with("0x") && *parte != "ATA")
        .collect::<Vec<_>>()
        .join(" ");
    let modelo = if modelo.is_empty() { clase.nombre().to_string() } else { modelo };

    let mut todos = vec![bloque];
    let mut pendientes: Vec<&Bloque> = bloque.children.iter().collect();
    while let Some(hijo) = pendientes.pop() {
        todos.push(hijo);
        pendientes.extend(hijo.children.iter());
    }
    let en_uso = todos.iter().any(|b| {
        b.fstype.as_deref() == Some("iso9660")
            || b.label.as_deref() == Some("KAZE-OS")
            || b.mountpoints.iter().flatten().any(|punto| {
                matches!(punto.as_str(), "/" | "/sysroot" | "/boot" | "/boot/efi" | "/var" | "/run/initramfs/live")
            })
    });

    let sistema = |b: &&Bloque, nombres: &[&str]| nombres.contains(&b.fstype.as_deref().unwrap_or(""));
    let tipo_de = |b: &Bloque| b.parttypename.clone().unwrap_or_default().to_lowercase();
    let hay_windows = todos.iter().any(|b| {
        tipo_de(b).contains("microsoft reserved")
            || tipo_de(b).contains("windows recovery")
            || (sistema(b, &["ntfs"]) && b.label.as_deref().is_some_and(|e| e.to_lowercase().contains("windows")))
    }) || (todos.iter().any(|b| sistema(b, &["ntfs", "BitLocker"])) && todos.iter().any(|b| tipo_de(b).contains("efi")));
    let hay_linux =
        todos.iter().any(|b| sistema(b, &["ext4", "btrfs", "xfs", "LVM2_member", "crypto_LUKS", "swap", "f2fs"]));
    let hay_kaze = todos.iter().any(|b| sistema(b, &["btrfs", "xfs", "ext4"]) && b.label.as_deref() == Some("root"))
        && todos.iter().any(|b| b.label.as_deref() == Some("boot"));
    let hay_algo = todos.iter().any(|b| b.fstype.is_some());
    let contenido = if hay_windows {
        Contenido::Windows
    } else if hay_kaze {
        Contenido::Kaze
    } else if hay_linux {
        Contenido::Linux
    } else if hay_algo {
        Contenido::Datos
    } else {
        Contenido::Vacio
    };

    let particiones = bloque
        .children
        .iter()
        .filter(|hijo| hijo.tipo.as_deref() == Some("part"))
        .map(|hijo| {
            let tipo = tipo_de(hijo);
            let fs = hijo.fstype.as_deref().unwrap_or("");
            let (que, color) = if tipo.contains("efi") || hijo.label.as_deref() == Some("boot") {
                ("Arranque", "arranque")
            } else if tipo.contains("microsoft reserved") || tipo.contains("windows") || fs == "ntfs" || fs == "BitLocker" {
                ("Windows", "windows")
            } else if matches!(fs, "ext4" | "btrfs" | "xfs" | "LVM2_member" | "crypto_LUKS" | "swap" | "f2fs") {
                ("Linux", "linux")
            } else if fs.is_empty() {
                ("Sin formato", "nada")
            } else {
                ("Archivos", "datos")
            };
            Particion { tamano: hijo.size.unwrap_or(0), que, color }
        })
        .collect();

    Some(Disco {
        ruta: bloque.path.clone().unwrap_or_else(|| format!("/dev/{}", bloque.name)),
        modelo,
        tamano,
        clase,
        contenido,
        particiones,
        en_uso,
    })
}

/// 256060514304 → "256 GB" (como lo anuncian los fabricantes: en base 10).
pub fn tamano(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e12 {
        let teras = b / 1e12;
        if (teras - teras.round()).abs() < 0.05 {
            format!("{} TB", teras.round())
        } else {
            format!("{teras:.1} TB").replace('.', ",")
        }
    } else if b >= 1e9 {
        format!("{:.0} GB", b / 1e9)
    } else {
        format!("{:.0} MB", b / 1e6)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const EJEMPLO: &str = r#"{"blockdevices":[
      {"name":"zram0","path":"/dev/zram0","size":8589934592,"type":"disk","tran":null,"rota":false,"rm":false,"ro":false,"model":null,"vendor":null,"fstype":"swap","label":"zram0","mountpoints":["[SWAP]"],"parttypename":null},
      {"name":"sr0","path":"/dev/sr0","size":4294967296,"type":"rom","tran":"sata","rota":true,"rm":true,"ro":false,"model":"VBOX CD-ROM","vendor":"VBOX","fstype":"iso9660","label":"KAZE-OS","mountpoints":["/run/initramfs/live"],"parttypename":null},
      {"name":"sda","path":"/dev/sda","size":42949672960,"type":"disk","tran":"sata","rota":true,"rm":false,"ro":false,"model":"VBOX HARDDISK","vendor":"ATA     ","fstype":null,"label":null,"mountpoints":[null],"parttypename":null},
      {"name":"nvme0n1","path":"/dev/nvme0n1","size":256060514304,"type":"disk","tran":"nvme","rota":false,"rm":false,"ro":false,"model":"SAMSUNG MZVLB256","vendor":null,"fstype":null,"label":null,"mountpoints":[null],"parttypename":null,
        "children":[
          {"name":"nvme0n1p1","path":"/dev/nvme0n1p1","size":272629760,"type":"part","fstype":"vfat","label":"SYSTEM","mountpoints":[null],"parttypename":"EFI System"},
          {"name":"nvme0n1p2","path":"/dev/nvme0n1p2","size":16777216,"type":"part","fstype":null,"label":null,"mountpoints":[null],"parttypename":"Microsoft reserved"},
          {"name":"nvme0n1p3","path":"/dev/nvme0n1p3","size":254700000000,"type":"part","fstype":"ntfs","label":"Windows","mountpoints":[null],"parttypename":"Microsoft basic data"}
        ]},
      {"name":"sdb","path":"/dev/sdb","size":1000204886016,"type":"disk","tran":"usb","rota":false,"rm":false,"ro":false,"model":"Elements SE","vendor":"WD      ","fstype":null,"label":null,"mountpoints":[null],"parttypename":null,
        "children":[{"name":"sdb1","path":"/dev/sdb1","size":1000203837440,"type":"part","fstype":"exfat","label":"kiwii","mountpoints":[null],"parttypename":"Microsoft basic data"}]},
      {"name":"sdd","path":"/dev/sdd","size":16106127360,"type":"disk","tran":"sata","rota":false,"rm":false,"ro":false,"model":"KINGSTON SA400","vendor":"ATA     ","fstype":null,"label":null,"mountpoints":[null],"parttypename":null},
      {"name":"sdc","path":"/dev/sdc","size":8004304896,"type":"disk","tran":"usb","rota":true,"rm":true,"ro":false,"model":"DataTraveler","vendor":"Kingston","fstype":"iso9660","label":"KAZE-OS","mountpoints":[null],"parttypename":null,
        "children":[{"name":"sdc1","path":"/dev/sdc1","size":4000000000,"type":"part","fstype":"iso9660","label":"KAZE-OS","mountpoints":["/run/initramfs/live"],"parttypename":null}]}
    ]}"#;

    #[test]
    fn solo_discos_de_verdad() {
        let discos = leer(EJEMPLO);
        let rutas: Vec<&str> = discos.iter().map(|d| d.ruta.as_str()).collect();
        // Primero los que sirven (de mayor a menor); el USB de Kaze, al final
        assert_eq!(rutas, ["/dev/sdb", "/dev/nvme0n1", "/dev/sda", "/dev/sdd", "/dev/sdc"]);
    }

    #[test]
    fn que_es_cada_uno() {
        let discos = leer(EJEMPLO);
        let de = |ruta: &str| discos.iter().find(|d| d.ruta == ruta).unwrap().clone();
        let nvme = de("/dev/nvme0n1");
        assert_eq!(nvme.clase, Clase::Nvme);
        assert_eq!(nvme.contenido, Contenido::Windows);
        assert_eq!(nvme.modelo, "SAMSUNG MZVLB256");
        assert_eq!(nvme.particiones.iter().map(|p| p.que).collect::<Vec<_>>(), ["Arranque", "Windows", "Windows"]);
        assert_eq!(nvme.pega(), None);
        let vacio = de("/dev/sda");
        assert_eq!(vacio.contenido, Contenido::Vacio);
        assert_eq!(vacio.modelo, "VBOX HARDDISK");
        assert_eq!(vacio.clase, Clase::Hdd);
        assert_eq!(vacio.pega(), None);
        let externo = de("/dev/sdb");
        assert_eq!(externo.clase, Clase::Usb);
        assert_eq!(externo.contenido, Contenido::Datos);
        assert_eq!(externo.modelo, "WD Elements SE");
        let usb = de("/dev/sdc");
        assert!(usb.en_uso);
        assert!(usb.pega().is_some());
        // 16 GB ya no llegan
        assert!(de("/dev/sdd").pega().unwrap().contains("25 GB"));
    }

    #[test]
    fn el_pequeno_no_vale() {
        let json = r#"{"blockdevices":[{"name":"sda","size":8000000000,"type":"disk","mountpoints":[null]}]}"#;
        let discos = leer(json);
        assert_eq!(discos.len(), 1);
        assert!(discos[0].pega().unwrap().contains("pequeño"));
        assert!(leer("no es json").is_empty());
    }

    #[test]
    fn tamanos() {
        assert_eq!(tamano(256060514304), "256 GB");
        assert_eq!(tamano(1000204886016), "1 TB");
        assert_eq!(tamano(1500000000000), "1,5 TB");
        assert_eq!(tamano(16106127360), "16 GB");
        assert_eq!(tamano(42949672960), "43 GB");
        assert_eq!(tamano(524288000), "524 MB");
    }
}
