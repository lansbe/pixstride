//! Bounded, recyclable native processes; pixels and operations are never cached.
use super::{parse_output, pipe, timeout};
use crate::{pipeline::Processed, Error};
use std::{
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Condvar, Mutex, OnceLock},
    time::{Duration, Instant},
};

const MAX_WORKERS: usize = 4;
const MAX_REQUESTS: usize = 256;

/// Wake an idle worker on the processor of the thread that hands it a request.
/// Left to itself the scheduler wakes it where it last ran, usually another,
/// sleeping processor, and both directions of the exchange then wait for that
/// processor to wake. The restriction lasts only until the request is queued.
#[cfg(target_os = "linux")]
struct Placement(libc::cpu_set_t);

#[cfg(target_os = "linux")]
impl Placement {
    fn of(child: &Child) -> Option<Self> {
        if std::env::var_os("PIXSTRIDE_LAB_PIN").is_some_and(|v| v == "0") {
            return None;
        }
        // SAFETY: an all-zero set is valid, and the kernel fills at most its size.
        let mut allowed: libc::cpu_set_t = unsafe { std::mem::zeroed() };
        let read = unsafe {
            libc::sched_getaffinity(
                child.id() as libc::pid_t,
                size_of::<libc::cpu_set_t>(),
                &mut allowed,
            )
        };
        (read == 0 && unsafe { libc::CPU_COUNT(&allowed) } > 1).then_some(Self(allowed))
    }

    fn set(child: &Child, set: &libc::cpu_set_t) {
        // Best effort: a refused change leaves the worker where the scheduler put it.
        unsafe {
            libc::sched_setaffinity(child.id() as libc::pid_t, size_of::<libc::cpu_set_t>(), set);
        }
    }

    fn join_caller(&self, child: &Child) -> bool {
        let cpu = unsafe { libc::sched_getcpu() };
        if cpu < 0 || cpu as usize >= libc::CPU_SETSIZE as usize {
            return false;
        }
        let cpu = cpu as usize;
        if !unsafe { libc::CPU_ISSET(cpu, &self.0) } {
            return false;
        }
        let mut one: libc::cpu_set_t = unsafe { std::mem::zeroed() };
        unsafe { libc::CPU_SET(cpu, &mut one) };
        Self::set(child, &one);
        true
    }

    fn release(&self, child: &Child) {
        Self::set(child, &self.0);
    }
}

struct Worker {
    child: Child,
    input: ChildStdin,
    output: ChildStdout,
    requests: usize,
    timeout: u64,
    #[cfg(target_os = "linux")]
    placement: Option<Placement>,
}

impl Worker {
    fn spawn(timeout: u64) -> Result<Self, Error> {
        let mut command = Command::new(crate::config::native_executable()?);
        command
            .arg("native-worker-pool")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env_clear();
        for name in [
            "PATH",
            "LANG",
            "LC_ALL",
            "LD_LIBRARY_PATH",
            "DYLD_LIBRARY_PATH",
            "VIPS_PLUGIN_PATH",
            "FONTCONFIG_PATH",
            "FONTCONFIG_FILE",
        ] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command
            .env("VIPS_CONCURRENCY", "1")
            .env("VIPS_DISC_THRESHOLD", "1073741824")
            .env("MALLOC_ARENA_MAX", "2")
            .env("MALLOC_MMAP_THRESHOLD_", "4194304")
            .env("MALLOC_TRIM_THRESHOLD_", "4194304")
            .env("PIXSTRIDE_PROCESS_TIMEOUT", timeout.to_string());
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        command
            .env("MALLOC_ARENA_MAX", crate::allocator::WORKER_ARENAS)
            .env("GLIBC_TUNABLES", crate::allocator::WORKER_TUNABLES);
        #[cfg(target_os = "linux")]
        command.env("PIXSTRIDE_WORKER_RESPONSE_PAGES", "1");
        if let Some(value) = std::env::var_os("PIXSTRIDE_LAB_VECTOR") {
            command.env("VIPS_VECTOR", value);
        }
        if std::env::var_os("PIXSTRIDE_LAB_NOVECTOR").is_some() {
            command.env("VIPS_NOVECTOR", "1");
        }
        let mut child = command.spawn().map_err(|_| "cannot start native worker")?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err("native worker pipe unavailable");
        };
        let worker = Self {
            #[cfg(target_os = "linux")]
            placement: Placement::of(&child),
            child,
            input,
            output,
            requests: 0,
            timeout,
        };
        pipe::nonblocking(&worker.input)?;
        pipe::nonblocking(&worker.output)?;
        Ok(worker)
    }

    fn exchange(
        &mut self,
        options: &[u8],
        source: pipe::Upload<impl AsRef<[u8]>>,
        mark: &[u8],
    ) -> Result<Processed, Error> {
        let deadline = Instant::now() + Duration::from_secs(self.timeout);
        #[cfg(target_os = "linux")]
        let (child, placement) = (&self.child, self.placement.as_ref());
        #[cfg(target_os = "linux")]
        let placement = placement.filter(|p| p.join_caller(child));
        let result = pipe::exchange(
            &mut self.input,
            &mut self.output,
            options,
            source,
            mark,
            deadline,
            || {
                #[cfg(target_os = "linux")]
                if let Some(placement) = placement {
                    placement.release(child);
                }
            },
        )
        .and_then(parse_output);
        #[cfg(target_os = "linux")]
        if result.is_err() {
            // The request may have failed before it was queued.
            if let Some(placement) = placement {
                placement.release(child);
            }
        }
        if result.is_err() {
            use std::os::unix::process::ExitStatusExt;
            let status = match self.child.try_wait() {
                Ok(Some(status)) => Some(status),
                _ => {
                    let _ = self.child.kill();
                    self.child.wait().ok()
                }
            };
            if status.is_some_and(|status| {
                status.code() == Some(101)
                    || status.signal().is_some_and(|signal| {
                        [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGABRT].contains(&signal)
                    })
            }) {
                return Err("native worker crashed");
            }
        }
        result
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct State {
    idle: Vec<Worker>,
    total: usize,
    closed: bool,
}

struct Pool {
    state: Mutex<State>,
    ready: Condvar,
}

static POOL: OnceLock<Pool> = OnceLock::new();

struct Lease<'a> {
    pool: &'a Pool,
    worker: Option<Worker>,
    healthy: bool,
}

impl Pool {
    fn acquire(&self) -> Result<Lease<'_>, Error> {
        let state = self.state.lock().map_err(|_| "native pool unavailable")?;
        let (mut state, deadline) = self
            .ready
            .wait_timeout_while(state, Duration::from_secs(15), |s| {
                !s.closed && s.idle.is_empty() && s.total >= MAX_WORKERS
            })
            .map_err(|_| "native pool unavailable")?;
        if state.closed
            || (deadline.timed_out() && state.idle.is_empty() && state.total >= MAX_WORKERS)
        {
            return Err("native queue deadline exceeded");
        }
        let worker = state.idle.pop();
        if worker.is_none() {
            state.total += 1;
        }
        Ok(Lease {
            pool: self,
            worker,
            healthy: false,
        })
    }
}

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.pool.state.lock() {
            if self.healthy
                && !state.closed
                && self
                    .worker
                    .as_ref()
                    .is_some_and(|w| w.requests < MAX_REQUESTS)
            {
                state.idle.push(self.worker.take().unwrap());
            } else {
                state.total -= 1;
            }
            self.pool.ready.notify_one();
        }
    }
}

pub(super) fn process(
    options: &[u8],
    source: pipe::Upload<impl AsRef<[u8]>>,
    mark: &[u8],
) -> Result<Processed, Error> {
    let timeout = timeout()?;
    let pool = POOL.get_or_init(|| Pool {
        state: Mutex::new(State {
            idle: Vec::new(),
            total: 0,
            closed: false,
        }),
        ready: Condvar::new(),
    });
    let mut lease = pool.acquire()?;
    if lease
        .worker
        .as_mut()
        .is_some_and(|w| w.timeout != timeout || w.child.try_wait().map_or(true, |s| s.is_some()))
    {
        lease.worker = None;
    }
    if lease.worker.is_none() {
        lease.worker = Some(Worker::spawn(timeout)?);
    }
    let worker = lease.worker.as_mut().unwrap();
    let result = worker.exchange(options, source, mark);
    worker.requests += 1;
    lease.healthy = result.is_ok();
    result
}

pub(super) fn shutdown() {
    let idle = POOL.get().and_then(|pool| {
        let mut state = pool.state.lock().ok()?;
        state.closed = true;
        let idle = std::mem::take(&mut state.idle);
        state.total -= idle.len();
        pool.ready.notify_all();
        Some(idle)
    });
    drop(idle);
}
