//! USB y discos externos: al conectarlos se abren solos (se "montan"), sale un aviso
//! para abrirlos, y se pueden expulsar con seguridad desde el aviso o desde el centro
//! de control (donde también salen mientras estén conectados, con su icono en la barra).
//!
//! Quien de verdad monta y expulsa es UDisks (el servicio del sistema para discos);
//! le pedimos las cosas por D-Bus. Los discos de dentro del equipo no se tocan.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
};

use gtk::{gio, glib, prelude::*};

use crate::avisos::Avisos;

const UDISKS: &str = "org.freedesktop.UDisks2";
const RAIZ: &str = "/org/freedesktop/UDisks2";
const BLOQUE: &str = "org.freedesktop.UDisks2.Block";
const SISTEMA_ARCHIVOS: &str = "org.freedesktop.UDisks2.Filesystem";
const UNIDAD: &str = "org.freedesktop.UDisks2.Drive";

type Interfaces = HashMap<String, HashMap<String, glib::Variant>>;

/// Una partición que se puede montar (lo que ves como "un USB").
#[derive(Clone, Debug, PartialEq)]
struct Volumen {
    ruta: String,
    unidad: String,
    etiqueta: String,
    tamano: u64,
    montado_en: Option<PathBuf>,
    /// UDisks dice que se monte sola (pendrives, discos externos)
    auto: bool,
    ignorar: bool,
}

/// El aparato físico (el pendrive entero).
#[derive(Clone, Debug, PartialEq, Default)]
struct Aparato {
    nombre: String,
    expulsable: bool,
    apagable: bool,
    extraible: bool,
    /// Un lector de CD/DVD (también los "discos" de las máquinas virtuales)
    optico: bool,
}

#[derive(Clone)]
pub struct Unidades {
    i: Rc<Interior>,
}

struct Interior {
    avisos: Avisos,
    conexion: RefCell<Option<gio::DBusConnection>>,
    volumenes: RefCell<HashMap<String, Volumen>>,
    aparatos: RefCell<HashMap<String, Aparato>>,
    /// Los que hemos montado nosotros al conectarlos (para avisar solo de esos)
    recien: RefCell<Vec<String>>,
    /// Aún leyendo lo que ya estaba conectado al entrar
    arrancando: Cell<bool>,
    /// En el centro de control y en la barra
    seccion: gtk::Box,
    lista: gtk::Box,
    icono_bandeja: gtk::Image,
    _suscripciones: RefCell<Vec<gio::SignalSubscription>>,
}

impl Unidades {
    pub fn nuevas(avisos: Avisos) -> Self {
        let seccion = gtk::Box::new(gtk::Orientation::Vertical, 4);
        seccion.add_css_class("centro-unidades");
        let titulo = gtk::Label::new(Some("Unidades"));
        titulo.add_css_class("centro-seccion");
        titulo.set_xalign(0.0);
        let lista = gtk::Box::new(gtk::Orientation::Vertical, 2);
        seccion.append(&titulo);
        seccion.append(&lista);
        seccion.set_visible(false);
        let icono_bandeja = kaze_ui::iconos::imagen("usb", 16);
        icono_bandeja.set_visible(false);
        icono_bandeja.set_tooltip_text(Some("USB y discos conectados"));

        let unidades = Unidades {
            i: Rc::new(Interior {
                avisos,
                conexion: RefCell::new(None),
                volumenes: RefCell::new(HashMap::new()),
                aparatos: RefCell::new(HashMap::new()),
                recien: RefCell::new(Vec::new()),
                arrancando: Cell::new(true),
                seccion,
                lista,
                icono_bandeja,
                _suscripciones: RefCell::new(Vec::new()),
            }),
        };
        let yo = unidades.clone();
        glib::spawn_future_local(async move {
            match gio::bus_get_future(gio::BusType::System).await {
                Ok(conexion) => yo.conectar(conexion).await,
                Err(error) => eprintln!("Kaze Shell: sin bus del sistema, no se verán los USB: {error}"),
            }
        });
        unidades
    }

    /// La sección para el centro de control.
    pub fn seccion(&self) -> gtk::Box {
        self.i.seccion.clone()
    }

    /// El icono para la bandeja de la barra (sale si hay alguna conectada).
    pub fn icono_bandeja(&self) -> gtk::Image {
        self.i.icono_bandeja.clone()
    }

    async fn conectar(&self, conexion: gio::DBusConnection) {
        self.i.conexion.replace(Some(conexion.clone()));
        let mut suscripciones = Vec::new();
        for senal in ["InterfacesAdded", "InterfacesRemoved"] {
            let debil = Rc::downgrade(&self.i);
            suscripciones.push(conexion.subscribe_to_signal(
                Some(UDISKS),
                Some("org.freedesktop.DBus.ObjectManager"),
                Some(senal),
                Some(RAIZ),
                None,
                gio::DBusSignalFlags::NONE,
                move |aviso| {
                    let Some(i) = debil.upgrade() else { return };
                    let yo = Unidades { i };
                    let ruta = aviso.parameters.child_value(0).str().unwrap_or_default().to_string();
                    if aviso.signal_name == "InterfacesAdded" {
                        if let Some(interfaces) = aviso.parameters.child_value(1).get::<Interfaces>() {
                            yo.objeto_nuevo(&ruta, &interfaces);
                        }
                    } else {
                        let quitadas = aviso.parameters.child_value(1).get::<Vec<String>>().unwrap_or_default();
                        yo.objeto_quitado(&ruta, &quitadas);
                    }
                },
            ));
        }
        // Se monta o se desmonta (también desde otro programa)
        let debil = Rc::downgrade(&self.i);
        suscripciones.push(conexion.subscribe_to_signal(
            Some(UDISKS),
            Some("org.freedesktop.DBus.Properties"),
            Some("PropertiesChanged"),
            None,
            None,
            gio::DBusSignalFlags::NONE,
            move |aviso| {
                let Some(i) = debil.upgrade() else { return };
                let Some((interfaz, cambios, _)) =
                    aviso.parameters.get::<(String, HashMap<String, glib::Variant>, Vec<String>)>()
                else {
                    return;
                };
                if interfaz == SISTEMA_ARCHIVOS && let Some(puntos) = cambios.get("MountPoints") {
                    let yo = Unidades { i };
                    let montado = primer_punto(puntos);
                    if let Some(volumen) = yo.i.volumenes.borrow_mut().get_mut(aviso.object_path) {
                        volumen.montado_en = montado;
                    }
                    yo.pintar();
                }
            },
        ));
        self.i._suscripciones.replace(suscripciones);

        // Lo que ya estaba conectado al entrar
        let respuesta = conexion
            .call_future(
                Some(UDISKS),
                RAIZ,
                "org.freedesktop.DBus.ObjectManager",
                "GetManagedObjects",
                None,
                None,
                gio::DBusCallFlags::NONE,
                5000,
            )
            .await;
        if let Ok(respuesta) = respuesta {
            let objetos = respuesta.child_value(0);
            // Primero los aparatos (los volúmenes los necesitan para su nombre)
            for pasada in 0..2 {
                for entrada in objetos.iter() {
                    let ruta = entrada.child_value(0).str().unwrap_or_default().to_string();
                    let Some(interfaces) = entrada.child_value(1).get::<Interfaces>() else { continue };
                    let es_aparato = interfaces.contains_key(UNIDAD);
                    if (pasada == 0) == es_aparato {
                        self.objeto_nuevo(&ruta, &interfaces);
                    }
                }
            }
        }
        self.i.arrancando.set(false);
        self.pintar();
    }

    fn objeto_nuevo(&self, ruta: &str, interfaces: &Interfaces) {
        if let Some(datos) = interfaces.get(UNIDAD) {
            self.i.aparatos.borrow_mut().insert(ruta.to_string(), aparato_de(datos));
            return;
        }
        let (Some(bloque), Some(sistema)) = (interfaces.get(BLOQUE), interfaces.get(SISTEMA_ARCHIVOS)) else { return };
        let volumen = volumen_de(ruta, bloque, sistema);
        let extraible = self.i.aparatos.borrow().get(&volumen.unidad).is_some_and(|a| a.extraible);
        if volumen.ignorar || !(volumen.auto || extraible) {
            return;
        }
        let montar = volumen.montado_en.is_none();
        self.i.volumenes.borrow_mut().insert(ruta.to_string(), volumen);
        if montar {
            // Al conectarlo (no lo que ya estaba al entrar): se avisa
            if !self.i.arrancando.get() {
                self.i.recien.borrow_mut().push(ruta.to_string());
            }
            self.montar(ruta.to_string());
        }
        self.pintar();
    }

    fn objeto_quitado(&self, ruta: &str, quitadas: &[String]) {
        if quitadas.iter().any(|q| q == UNIDAD) {
            self.i.aparatos.borrow_mut().remove(ruta);
        }
        if quitadas.iter().any(|q| q == SISTEMA_ARCHIVOS || q == BLOQUE) {
            self.i.volumenes.borrow_mut().remove(ruta);
            self.i.recien.borrow_mut().retain(|r| r != ruta);
            self.pintar();
        }
    }

    fn nombre(&self, volumen: &Volumen) -> String {
        if !volumen.etiqueta.is_empty() {
            return volumen.etiqueta.clone();
        }
        let aparato = self.i.aparatos.borrow().get(&volumen.unidad).map(|a| a.nombre.clone()).unwrap_or_default();
        if !aparato.is_empty() {
            return aparato;
        }
        format!("Unidad de {}", kaze_ui::formato::tamano(volumen.tamano))
    }

    /// El icono de una unidad: un disco si es un CD/DVD; si no, un pendrive.
    fn icono(&self, volumen: &Volumen) -> &'static str {
        if self.i.aparatos.borrow().get(&volumen.unidad).is_some_and(|a| a.optico) { "disco" } else { "usb" }
    }

    fn montar(&self, ruta: String) {
        let Some(conexion) = self.i.conexion.borrow().clone() else { return };
        let yo = self.clone();
        glib::spawn_future_local(async move {
            let opciones: HashMap<String, glib::Variant> = HashMap::new();
            let respuesta = conexion
                .call_future(
                    Some(UDISKS),
                    &ruta,
                    SISTEMA_ARCHIVOS,
                    "Mount",
                    Some(&(opciones,).to_variant()),
                    Some(glib::VariantTy::new("(s)").unwrap()),
                    gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION,
                    30_000,
                )
                .await;
            let avisar = {
                let mut recien = yo.i.recien.borrow_mut();
                let estaba = recien.iter().any(|r| r == &ruta);
                recien.retain(|r| r != &ruta);
                estaba
            };
            let Some(volumen) = yo.i.volumenes.borrow().get(&ruta).cloned() else { return };
            let nombre = yo.nombre(&volumen);
            match respuesta {
                Ok(valor) => {
                    let carpeta = PathBuf::from(valor.child_value(0).str().unwrap_or_default());
                    if let Some(v) = yo.i.volumenes.borrow_mut().get_mut(&ruta) {
                        v.montado_en = Some(carpeta.clone());
                    }
                    yo.pintar();
                    if avisar {
                        yo.avisar_conectada(&ruta, &nombre, yo.icono(&volumen), carpeta);
                    }
                }
                Err(error) => {
                    eprintln!("Kaze Shell: no se pudo abrir {nombre}: {error}");
                    if avisar {
                        yo.i.avisos.publicar_sistema(
                            "Dispositivos",
                            yo.icono(&volumen),
                            &format!("No se puede abrir «{nombre}»"),
                            "Puede que esté dañada o tenga un formato que Kaze no sabe leer.",
                            false,
                            &[],
                            |_| {},
                        );
                    }
                }
            }
        });
    }

    fn avisar_conectada(&self, ruta: &str, nombre: &str, icono: &str, carpeta: PathBuf) {
        let yo = self.clone();
        let ruta = ruta.to_string();
        self.i.avisos.publicar_sistema(
            "Dispositivos",
            icono,
            &format!("«{nombre}» conectada"),
            "Ya puedes usarla. Expúlsala antes de quitarla.",
            false,
            &[("abrir", "Abrir"), ("expulsar", "Expulsar")],
            move |accion| match accion {
                "expulsar" => yo.expulsar(&ruta),
                // "abrir" o pulsar el aviso
                _ => kaze_ui::sistema::abrir_carpeta(&carpeta),
            },
        );
    }

    /// Desmonta todo lo del aparato y lo apaga: ya se puede quitar.
    fn expulsar(&self, ruta: &str) {
        let Some(conexion) = self.i.conexion.borrow().clone() else { return };
        let Some(volumen) = self.i.volumenes.borrow().get(ruta).cloned() else { return };
        let nombre = self.nombre(&volumen);
        let aparato_ruta = volumen.unidad.clone();
        let aparato = self.i.aparatos.borrow().get(&aparato_ruta).cloned().unwrap_or_default();
        // Todas las particiones del mismo aparato que estén montadas
        let montados: Vec<String> = self
            .i
            .volumenes
            .borrow()
            .values()
            .filter(|v| v.unidad == aparato_ruta && v.montado_en.is_some())
            .map(|v| v.ruta.clone())
            .collect();
        let yo = self.clone();
        glib::spawn_future_local(async move {
            let vacio = || (HashMap::<String, glib::Variant>::new(),).to_variant();
            for ruta in montados {
                let respuesta = conexion
                    .call_future(Some(UDISKS), &ruta, SISTEMA_ARCHIVOS, "Unmount", Some(&vacio()), None, gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION, 30_000)
                    .await;
                if let Err(error) = respuesta {
                    let ocupado = error.to_string().contains("busy") || error.to_string().contains("ocupad");
                    yo.i.avisos.publicar_sistema(
                        "Dispositivos",
                        "usb",
                        &format!("No se puede expulsar «{nombre}»"),
                        if ocupado {
                            "Hay algo abierto en ella (un archivo, una carpeta en Archivos…). Ciérralo y vuelve a intentarlo."
                        } else {
                            "Inténtalo de nuevo en un momento."
                        },
                        false,
                        &[],
                        |_| {},
                    );
                    return;
                }
            }
            // Apagarla (para que se pueda quitar sin miedo); si no se puede, da igual
            if !aparato_ruta.is_empty() && aparato_ruta != "/" {
                let metodo = if aparato.expulsable { Some("Eject") } else if aparato.apagable { Some("PowerOff") } else { None };
                if let Some(metodo) = metodo {
                    let _ = conexion
                        .call_future(Some(UDISKS), &aparato_ruta, UNIDAD, metodo, Some(&vacio()), None, gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION, 30_000)
                        .await;
                }
            }
            yo.i.avisos.publicar_sistema(
                "Dispositivos",
                "expulsar",
                &format!("Ya puedes quitar «{nombre}»"),
                "Se ha expulsado de forma segura.",
                false,
                &[],
                |_| {},
            );
            yo.pintar();
        });
    }

    /// La lista del centro de control y el icono de la barra.
    fn pintar(&self) {
        let lista = &self.i.lista;
        while let Some(hijo) = lista.first_child() {
            lista.remove(&hijo);
        }
        let mut volumenes: Vec<Volumen> = self.i.volumenes.borrow().values().filter(|v| v.montado_en.is_some()).cloned().collect();
        volumenes.sort_by(|a, b| a.ruta.cmp(&b.ruta));
        for volumen in &volumenes {
            let fila = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            fila.add_css_class("centro-unidad");
            let abrir = gtk::Button::new();
            abrir.add_css_class("centro-unidad-abrir");
            abrir.set_hexpand(true);
            abrir.set_tooltip_text(Some("Abrir en Archivos"));
            let contenido = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            contenido.append(&kaze_ui::iconos::imagen(self.icono(volumen), 18));
            let textos = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let nombre = gtk::Label::new(Some(&self.nombre(volumen)));
            nombre.set_xalign(0.0);
            nombre.set_ellipsize(gtk::pango::EllipsizeMode::End);
            let detalle = gtk::Label::new(Some(&kaze_ui::formato::tamano(volumen.tamano)));
            detalle.add_css_class("centro-unidad-detalle");
            detalle.set_xalign(0.0);
            textos.append(&nombre);
            textos.append(&detalle);
            contenido.append(&textos);
            abrir.set_child(Some(&contenido));
            if let Some(carpeta) = volumen.montado_en.clone() {
                abrir.connect_clicked(move |_| kaze_ui::sistema::abrir_carpeta(&carpeta));
            }
            let expulsar = kaze_ui::iconos::boton("expulsar", "Expulsar");
            expulsar.add_css_class("centro-unidad-expulsar");
            expulsar.set_valign(gtk::Align::Center);
            let (yo, ruta) = (self.clone(), volumen.ruta.clone());
            expulsar.connect_clicked(move |_| yo.expulsar(&ruta));
            fila.append(&abrir);
            fila.append(&expulsar);
            lista.append(&fila);
        }
        let hay = !volumenes.is_empty();
        self.i.seccion.set_visible(hay);
        self.i.icono_bandeja.set_visible(hay);
    }
}

fn texto_bytes(valor: Option<&glib::Variant>) -> String {
    valor
        .and_then(|v| v.get::<Vec<u8>>())
        .map(|b| String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap_or_default()).to_string())
        .unwrap_or_default()
}

fn primer_punto(puntos: &glib::Variant) -> Option<PathBuf> {
    let lista = puntos.get::<Vec<Vec<u8>>>()?;
    lista
        .first()
        .map(|b| PathBuf::from(String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap_or_default()).to_string()))
        .filter(|p| !p.as_os_str().is_empty())
}

fn volumen_de(ruta: &str, bloque: &HashMap<String, glib::Variant>, sistema: &HashMap<String, glib::Variant>) -> Volumen {
    let texto = |clave: &str| bloque.get(clave).and_then(|v| v.str().map(str::to_string)).unwrap_or_default();
    let si = |clave: &str| bloque.get(clave).and_then(|v| v.get::<bool>()).unwrap_or(false);
    let unidad = bloque
        .get("Drive")
        .and_then(|v| v.str().map(str::to_string))
        .unwrap_or_default();
    let mut etiqueta = texto("HintName");
    if etiqueta.is_empty() {
        etiqueta = texto("IdLabel");
    }
    Volumen {
        ruta: ruta.to_string(),
        unidad: unidad.clone(),
        etiqueta,
        tamano: bloque.get("Size").and_then(|v| v.get::<u64>()).unwrap_or(0),
        montado_en: sistema.get("MountPoints").and_then(primer_punto),
        auto: si("HintAuto"),
        // Lo que UDisks dice que no se toque, lo del sistema, y lo que no es de un aparato
        ignorar: si("HintIgnore") || si("HintSystem") || unidad.is_empty() || unidad == "/" || texto_bytes(bloque.get("Device")).starts_with("/dev/loop"),
    }
}

fn aparato_de(datos: &HashMap<String, glib::Variant>) -> Aparato {
    let texto = |clave: &str| datos.get(clave).and_then(|v| v.str().map(str::to_string)).unwrap_or_default().trim().to_string();
    let si = |clave: &str| datos.get(clave).and_then(|v| v.get::<bool>()).unwrap_or(false);
    let nombre = [texto("Vendor"), texto("Model")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
    Aparato {
        nombre,
        expulsable: si("Ejectable"),
        apagable: si("CanPowerOff"),
        extraible: si("Removable") || si("MediaRemovable") || texto("ConnectionBus") == "usb",
        optico: si("Optical")
            || datos
                .get("MediaCompatibility")
                .and_then(|v| v.get::<Vec<String>>())
                .is_some_and(|m| m.iter().any(|t| t.starts_with("optical"))),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_volumenes_y_aparatos() {
        let bloque: HashMap<String, glib::Variant> = HashMap::from([
            ("IdLabel".to_string(), "FER".to_variant()),
            ("Size".to_string(), 32_000_000_000u64.to_variant()),
            ("HintAuto".to_string(), true.to_variant()),
            ("Drive".to_string(), glib::variant::ObjectPath::try_from("/org/freedesktop/UDisks2/drives/Kingston").unwrap().to_variant()),
            ("Device".to_string(), b"/dev/sdb1\0".to_vec().to_variant()),
        ]);
        let sistema: HashMap<String, glib::Variant> =
            HashMap::from([("MountPoints".to_string(), vec![b"/run/media/fer/FER\0".to_vec()].to_variant())]);
        let v = volumen_de("/org/freedesktop/UDisks2/block_devices/sdb1", &bloque, &sistema);
        assert_eq!(v.etiqueta, "FER");
        assert!(v.auto && !v.ignorar);
        assert_eq!(v.montado_en, Some(PathBuf::from("/run/media/fer/FER")));
        let aparato = aparato_de(&HashMap::from([
            ("Vendor".to_string(), "Kingston".to_variant()),
            ("Model".to_string(), "DataTraveler 3.0 ".to_variant()),
            ("ConnectionBus".to_string(), "usb".to_variant()),
        ]));
        assert_eq!(aparato.nombre, "Kingston DataTraveler 3.0");
        assert!(aparato.extraible);
    }
}
