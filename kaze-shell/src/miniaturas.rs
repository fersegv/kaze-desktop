//! Miniaturas de imágenes, leídas en otro hilo para que la interfaz nunca se congele.
//!
//! Hay un solo "trabajador" que las va haciendo de una en una (así, aunque haya
//! muchas fotos, no se dispara la memoria). Cuando una está lista, se entrega en
//! el hilo de la interfaz como textura, lista para pintar.

use std::{cell::RefCell, collections::HashMap, path::PathBuf, sync::mpsc};

use gtk::{gdk, gdk_pixbuf::Pixbuf, glib};

type AlTerminar = Box<dyn FnOnce(gdk::Texture)>;

/// Píxeles de una miniatura: bytes, ancho, alto, bytes por fila y si tiene transparencia.
type Pixeles = (glib::Bytes, i32, i32, usize, bool);

struct Trabajador {
    pedidos: mpsc::Sender<(u64, PathBuf, i32, i32)>,
    esperando: std::rc::Rc<RefCell<HashMap<u64, AlTerminar>>>,
    siguiente: u64,
}

thread_local! {
    static TRABAJADOR: RefCell<Option<Trabajador>> = const { RefCell::new(None) };
}

/// Pide la miniatura de `ruta` (que quepa en ancho × alto). `al_terminar` se llama
/// en el hilo de la interfaz cuando está lista; si la imagen no se puede leer, no se llama.
pub fn pedir(ruta: PathBuf, ancho: i32, alto: i32, al_terminar: impl FnOnce(gdk::Texture) + 'static) {
    TRABAJADOR.with(|trabajador| {
        let mut trabajador = trabajador.borrow_mut();
        let trabajador = trabajador.get_or_insert_with(arrancar);
        trabajador.siguiente += 1;
        let id = trabajador.siguiente;
        trabajador.esperando.borrow_mut().insert(id, Box::new(al_terminar));
        let _ = trabajador.pedidos.send((id, ruta, ancho, alto));
    });
}

fn arrancar() -> Trabajador {
    let (pedidos, recibidos) = mpsc::channel::<(u64, PathBuf, i32, i32)>();
    let (listas, llegadas) = async_channel::unbounded::<(u64, Option<Pixeles>)>();

    std::thread::spawn(move || {
        while let Ok((id, ruta, ancho, alto)) = recibidos.recv() {
            let pixeles = Pixbuf::from_file_at_scale(&ruta, ancho, alto, true).ok().map(|imagen| {
                // Las fotos del móvil traen la orientación aparte: la aplicamos
                let imagen = imagen.apply_embedded_orientation().unwrap_or(imagen);
                (
                    imagen.read_pixel_bytes(),
                    imagen.width(),
                    imagen.height(),
                    imagen.rowstride() as usize,
                    imagen.has_alpha(),
                )
            });
            if listas.send_blocking((id, pixeles)).is_err() {
                return;
            }
        }
    });

    let esperando: std::rc::Rc<RefCell<HashMap<u64, AlTerminar>>> = Default::default();
    let esperando_futuro = esperando.clone();
    glib::spawn_future_local(async move {
        while let Ok((id, pixeles)) = llegadas.recv().await {
            let Some(al_terminar) = esperando_futuro.borrow_mut().remove(&id) else { continue };
            let Some((bytes, ancho, alto, fila, alfa)) = pixeles else { continue };
            let formato = if alfa {
                gdk::MemoryFormat::R8g8b8a8
            } else {
                gdk::MemoryFormat::R8g8b8
            };
            let textura = gdk::MemoryTexture::new(ancho, alto, formato, &bytes, fila);
            al_terminar(textura.into());
        }
    });

    Trabajador {
        pedidos,
        esperando,
        siguiente: 0,
    }
}

/// ¿Es una imagen que sabemos leer (por la extensión)?
pub fn es_imagen(ruta: &std::path::Path) -> bool {
    ruta.extension()
        .and_then(|e| e.to_str())
        .map(|e| matches!(e.to_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp"))
        .unwrap_or(false)
}
