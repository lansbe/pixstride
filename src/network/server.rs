//! Local compatibility endpoint. No image cache; one complete source read per request.
use super::handler::handle;
use crate::{fetch, local::LocalRoot, request, Error};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};

pub(crate) struct Admission(Arc<AtomicUsize>);
impl Admission {
    fn try_acquire(count: &Arc<AtomicUsize>, limit: usize) -> Option<Self> {
        count
            .try_update(Ordering::Acquire, Ordering::Relaxed, |n| {
                if n < limit {
                    Some(n + 1)
                } else {
                    None
                }
            })
            .ok()
            .map(|_| Self(Arc::clone(count)))
    }
}
impl Drop for Admission {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

type Admitted = (Box<dyn super::socket::Socket>, Admission);

/// One idle thread at a time owns the listener and serves the connection it
/// accepts itself, so a request never waits for a hand-off between threads.
/// There is one more thread than admitted clients: while every admitted
/// request is in progress the spare one answers further connections with 503.
struct Front {
    listener: super::socket::Listener,
    turn: Mutex<()>,
    admitted: Arc<AtomicUsize>,
    limit: usize,
}
impl Front {
    /// The next admitted connection, or `None` once the server is stopping.
    fn next(&self) -> Result<Option<Admitted>, Error> {
        let _turn = self.turn.lock().unwrap_or_else(|e| e.into_inner());
        while super::lifecycle::wait(&self.listener)? {
            let Ok(socket) = self.listener.accept() else {
                continue;
            };
            // The guard covers a completed response until its socket is closed.
            match Admission::try_acquire(&self.admitted, self.limit) {
                Some(admission) => return Ok(Some((socket, admission))),
                None => crate::overload::reject(socket),
            }
        }
        Ok(None)
    }
}

pub fn serve(ip: std::net::IpAddr, port: u16, path: Option<&std::path::Path>) -> Result<(), Error> {
    let root = Arc::new(
        path.map(LocalRoot::open)
            .transpose()
            .map_err(|_| "invalid local source root")?,
    );
    let settings = Arc::new(super::settings::Settings::from_env()?);
    let (concurrency, max_clients) = super::engine::policy()?;
    let _telemetry = super::telemetry::initialize()?;
    let config = Arc::new(request::Config::from_env()?);
    let watermark = Arc::new(crate::watermark::Config::from_env()?);
    fetch::initialize()?;
    let pool = Arc::new(fetch::Pool::new().map_err(|_| "HTTPS transport unavailable")?);
    let listener =
        super::socket::Listener::bind(ip, port).map_err(|_| "cannot bind server port")?;
    let engine = Arc::new(super::engine::Engine::new(concurrency));
    super::lifecycle::initialize()?;
    let metrics_listener = super::metrics_listener::Listener::start(Arc::clone(&settings))?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "cannot configure listener")?;
    let front = Arc::new(Front {
        listener,
        turn: Mutex::new(()),
        admitted: Arc::new(AtomicUsize::new(0)),
        limit: max_clients,
    });
    let mut handles = Vec::new();
    for index in 0..=max_clients {
        let front = Arc::clone(&front);
        let root = Arc::clone(&root);
        let config = Arc::clone(&config);
        let watermark = Arc::clone(&watermark);
        let pool = Arc::clone(&pool);
        let engine = Arc::clone(&engine);
        let settings = Arc::clone(&settings);
        let worker = std::thread::Builder::new()
            .name(format!("image-worker-{index}"))
            .spawn(move || -> Result<(), Error> {
                while let Some((socket, admission)) = front.next()? {
                    let mut socket = super::connection::Connection::new(socket);
                    for index in 0..32 {
                        super::protocol::allow_keep_alive(settings.keep_alive > 0 && index < 31);
                        let response = handle(
                            &mut socket,
                            port,
                            &root,
                            &config,
                            &watermark,
                            &pool,
                            &engine,
                            &settings,
                        );
                        if response.is_err()
                            || !super::protocol::keeping_alive()
                            || !socket.next(std::time::Duration::from_secs(settings.keep_alive))
                        {
                            break;
                        }
                    }
                    super::protocol::allow_keep_alive(false);
                    // Close the socket before the slot is free for another client.
                    drop(socket);
                    drop(admission);
                }
                Ok(())
            })
            .map_err(|_| "cannot start image worker")?;
        handles.push(worker);
    }
    eprintln!("pixstride listening on {ip}:{port}, no image cache");
    let mut result = Ok(());
    for worker in handles {
        // A failed listener ends every worker in turn; report the failure once.
        if let Ok(Err(error)) = worker.join() {
            result = Err(error);
        }
    }
    metrics_listener.finish();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::{Shutdown, TcpListener, TcpStream},
    };

    #[test]
    fn the_accepting_thread_serves_and_the_spare_one_rejects_beyond_the_limit() {
        let tcp = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = tcp.local_addr().unwrap();
        tcp.set_nonblocking(true).unwrap();
        let front = Arc::new(Front {
            listener: crate::network::socket::Listener::Tcp(tcp),
            turn: Mutex::new(()),
            admitted: Arc::new(AtomicUsize::new(0)),
            limit: 1,
        });
        let mut first = TcpStream::connect(address).unwrap();
        first.write_all(b"x").unwrap();
        let (socket, admission) = front.next().unwrap().unwrap();
        let spare = {
            let front = Arc::clone(&front);
            std::thread::spawn(move || front.next().unwrap().is_some())
        };
        let mut second = TcpStream::connect(address).unwrap();
        second.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        second.shutdown(Shutdown::Write).unwrap();
        let mut reply = String::new();
        second.read_to_string(&mut reply).unwrap();
        assert!(reply.starts_with("HTTP/1.1 503 "), "{reply}");
        // The slot is free only after the served socket is closed.
        drop(socket);
        drop(admission);
        let mut third = TcpStream::connect(address).unwrap();
        third.write_all(b"x").unwrap();
        assert!(spare.join().unwrap());
        assert_eq!(front.admitted.load(Ordering::Acquire), 0);
    }
}
