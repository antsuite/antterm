//! Busca datos de cada tarjeta en un hilo propio, como su rama o sus errores: el disco puede tardar o no responder nunca.
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Condvar, Mutex};

/// Con una búsqueda parada solo se guardan las peticiones más recientes.
const MAX_PENDING: usize = 16;

/// Tarjeta y lo que hay que buscar: para la rama, su carpeta.
type Request<P> = (u32, P);
struct Queue<P> {
    pending: VecDeque<Request<P>>,
    closed: bool,
}
struct Worker<P, T> {
    queue: Arc<(Mutex<Queue<P>>, Condvar)>,
    found: Receiver<(Request<P>, T)>,
    /// Se puede leer cuando hay resultados. El otro extremo se guarda para que no se cierre antes de tiempo.
    wake: (UnixStream, UnixStream),
}
/// Lo usa solo el hilo lector. Al soltarlo, el hilo de búsqueda acaba en cuanto el disco se lo permite.
pub(crate) struct Branches<F, P, T> {
    /// Hasta que hace falta el hilo.
    lookup: Option<F>,
    worker: Option<Worker<P, T>>,
}
impl<F: Fn(&P) -> T + Send + 'static, P: Send + 'static, T: Send + 'static> Branches<F, P, T> {
    pub fn new(lookup: F) -> Self {
        Branches { lookup: Some(lookup), worker: None }
    }
    /// No espera nunca al disco.
    pub fn request(&mut self, v: Vec<Request<P>>) {
        if v.is_empty() {
            return;
        }
        if let Some(f) = self.lookup.take() {
            self.worker = Worker::start(f).ok()
        }
        let Some(w) = &self.worker else { return };
        let q = &mut w.queue.0.lock().unwrap().pending;
        q.extend(v);
        q.drain(..q.len().saturating_sub(MAX_PENDING));
        w.queue.1.notify_one()
    }
}
impl<F, P, T> Branches<F, P, T> {
    /// Descriptor que avisa de resultados; negativo si aún no hay hilo.
    pub fn fd(&self) -> RawFd {
        self.worker.as_ref().map_or(-1, |w| w.wake.0.as_raw_fd())
    }
    pub fn found(&self) -> Vec<(Request<P>, T)> {
        let Some(w) = &self.worker else { return Vec::new() };
        // Primero el aviso: un resultado posterior vuelve a avisar.
        let _ = (&w.wake.0).read(&mut [0; 64]);
        w.found.try_iter().collect()
    }
}
impl<P: Send + 'static, T: Send + 'static> Worker<P, T> {
    fn start(lookup: impl Fn(&P) -> T + Send + 'static) -> io::Result<Self> {
        let wake = UnixStream::pair()?;
        wake.0.set_nonblocking(true)?;
        wake.1.set_nonblocking(true)?;
        // El hilo guarda también el extremo de lectura: si el lector cerrara el suyo, avisarle mataría con SIGPIPE a una app
        // que no lo ignore, como la de Mac.
        let (reader, mut signal) = (wake.0.try_clone()?, wake.1.try_clone()?);
        let (tx, found) = channel();
        let queue = Arc::new((Mutex::new(Queue { pending: VecDeque::new(), closed: false }), Condvar::new()));
        let shared = queue.clone();
        std::thread::Builder::new().name("tarjetas".into()).spawn(move || {
            let _reader = reader;
            loop {
                let request = {
                    let mut q = shared.0.lock().unwrap();
                    loop {
                        if q.closed {
                            return;
                        }
                        if let Some(r) = q.pending.pop_front() {
                            break r;
                        }
                        q = shared.1.wait(q).unwrap()
                    }
                };
                let result = lookup(&request.1);
                if tx.send((request, result)).is_err() {
                    return;
                }
                let _ = signal.write(&[0]);
            }
        })?;
        Ok(Worker { queue, found, wake })
    }
}
impl<P, T> Drop for Worker<P, T> {
    fn drop(&mut self) {
        self.queue.0.lock().unwrap().closed = true;
        self.queue.1.notify_one()
    }
}
