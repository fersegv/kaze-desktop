//! Conexión con Kaze Compositor: recibimos la lista de ventanas y le mandamos órdenes.
//!
//! Un hilo aparte escucha el socket (y se reconecta si el compositor se reinicia),
//! y le pasa los mensajes a la interfaz por un canal.

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    sync::{Arc, Mutex},
    time::Duration,
};

use kaze_ipc::{Evento, Orden};

/// Para mandar órdenes al compositor desde la interfaz.
#[derive(Clone, Default)]
pub struct Canal {
    escritor: Arc<Mutex<Option<UnixStream>>>,
}

impl Canal {
    pub fn enviar(&self, orden: &Orden) {
        if let Ok(mut escritor) = self.escritor.lock()
            && let Some(socket) = escritor.as_mut()
            && socket.write_all(kaze_ipc::a_linea(orden).as_bytes()).is_err()
        {
            *escritor = None;
        }
    }
}

/// Empieza a escuchar al compositor. Los eventos llegan por el receptor devuelto.
pub fn conectar() -> (Canal, async_channel::Receiver<Evento>) {
    let canal = Canal::default();
    let (emisor, receptor) = async_channel::unbounded();
    let Ok(ruta) = std::env::var(kaze_ipc::VARIABLE_SOCKET) else {
        eprintln!("Kaze Shell: no hay {} (¿se ha arrancado fuera de Kaze?)", kaze_ipc::VARIABLE_SOCKET);
        return (canal, receptor);
    };

    let escritor = canal.escritor.clone();
    std::thread::spawn(move || {
        loop {
            if let Ok(socket) = UnixStream::connect(&ruta) {
                if let Ok(copia) = socket.try_clone() {
                    *escritor.lock().unwrap() = Some(copia);
                }
                for linea in BufReader::new(socket).lines() {
                    let Ok(linea) = linea else { break };
                    if let Some(evento) = kaze_ipc::de_linea::<Evento>(&linea)
                        && emisor.send_blocking(evento).is_err()
                    {
                        return;
                    }
                }
                *escritor.lock().unwrap() = None;
            }
            // El compositor no está (o se ha reiniciado): reintentamos en un momento
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    (canal, receptor)
}
