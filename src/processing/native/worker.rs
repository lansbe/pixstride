//! Bounded native pipe protocol and per-request process resource budgets.
use super::{engine, timeout};
use crate::{request::Request, Error};
use std::io::{Read, Write};

#[cfg(all(target_os = "linux", target_env = "gnu"))]
type Resource = libc::__rlimit_resource_t;
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
type Resource = libc::c_int;

pub(super) const OUTPUT_LIMIT: usize = crate::MAX_FILE + 37;

// For a spliced file the kernel may hold live file pages until the child reads
// them. Signal when all source bytes are private so the parent can check its
// snapshot before granting the worker the final (watermark) frame.
pub(super) const ACK_SOURCE: u64 = 1 << 63;
// The source is an open file on the descriptor socket, not bytes in the pipe.
// The worker reads it into its own memory and signals in the same way.
pub(super) const DESCRIPTOR_SOURCE: u64 = 1 << 62;

fn frame_size(input: &mut impl Read) -> Result<Option<u64>, Error> {
    let mut size = [0; 8];
    match input.read_exact(&mut size[..1]) {
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Ok(()) => {}
        Err(_) => return Err("native frame read failed"),
    }
    input
        .read_exact(&mut size[1..])
        .map_err(|_| "truncated native frame")?;
    Ok(Some(u64::from_le_bytes(size)))
}

fn frame_body(input: &mut impl Read, size: u64, limit: usize) -> Result<Vec<u8>, Error> {
    if size > limit as u64 {
        return Err("native frame exceeds limit");
    }
    let mut data = vec![0; size as usize];
    input
        .read_exact(&mut data)
        .map_err(|_| "truncated native frame")?;
    Ok(data)
}

pub(super) fn frame(input: &mut impl Read, limit: usize) -> Result<Option<Vec<u8>>, Error> {
    frame_size(input)?
        .map(|size| frame_body(input, size, limit))
        .transpose()
}

pub(super) fn source_frame(
    input: &mut impl Read,
    out: &mut impl Write,
    descriptors: Option<&std::os::unix::net::UnixStream>,
    persistent: bool,
) -> Result<Vec<u8>, Error> {
    use super::handoff::{body, CHANGED, READY};
    let size = frame_size(input)?.ok_or("truncated native request")?;
    let flags = if persistent {
        size & (ACK_SOURCE | DESCRIPTOR_SOURCE)
    } else {
        0
    };
    let size = size ^ flags;
    let mut signal = |byte| {
        out.write_all(&[byte])
            .and_then(|_| out.flush())
            .map_err(|_| "native source acknowledgement failed")
    };
    let source = if flags & DESCRIPTOR_SOURCE != 0 {
        let socket = descriptors.ok_or("native source descriptor missing")?;
        let Some(source) = body(socket, size)? else {
            signal(CHANGED)?;
            return Err("source file changed while reading");
        };
        source
    } else {
        frame_body(input, size, crate::MAX_FILE)?
    };
    if flags != 0 {
        signal(READY)?;
    }
    Ok(source)
}

fn required(input: &mut impl Read, limit: usize) -> Result<Vec<u8>, Error> {
    frame(input, limit)?.ok_or("truncated native request")
}

/// Give back the pages of a lent body that the parent has already copied
/// and return the offset up to which they were. A pipe holds at most
/// `capacity` unread bytes, so everything lent before that has been read:
/// the body and the parent's copy are then never resident together.
///
/// # Safety
/// `body` starts a live allocation this worker alone owns, at least `sent`
/// bytes long, and nothing reads its first `sent - capacity` bytes again.
#[cfg(target_os = "linux")]
unsafe fn release_copied(body: *const u8, released: usize, sent: usize, capacity: usize) -> usize {
    let copied = sent.saturating_sub(capacity);
    if copied <= released {
        return released;
    }
    // The pipe keeps its own reference to any page it still holds.
    crate::png_encode::discard(body, released, copied)
}

#[cfg(target_os = "linux")]
fn write_pages(
    input: &mut impl Read,
    out: &mut (impl Write + std::os::fd::AsRawFd),
    bytes: Vec<u8>,
) -> Result<(), Error> {
    let bytes = std::mem::ManuallyDrop::new(bytes);
    let mut sent = 0;
    let mut released = 0;
    // SAFETY: querying the capacity of an open descriptor has no other effect.
    let capacity = unsafe { libc::fcntl(out.as_raw_fd(), libc::F_GETPIPE_SZ) };
    let capacity = usize::try_from(capacity).unwrap_or(usize::MAX);
    let result = (|| {
        out.flush().map_err(|_| "native output write failed")?;
        while sent < bytes.len() {
            let remaining = &bytes[sent..];
            let slice = libc::iovec {
                iov_base: remaining.as_ptr().cast_mut().cast(),
                iov_len: remaining.len(),
            };
            // SAFETY: the Vec remains immutable until the parent has copied every
            // byte and acknowledged this frame. No page ownership is given away.
            let n = unsafe { libc::vmsplice(out.as_raw_fd(), &slice, 1, 0) };
            if n > 0 {
                sent += n as usize;
                // SAFETY: later loans start at `sent`; nothing reads the
                // bytes before it again, and the body is dropped unread.
                released = unsafe { release_copied(bytes.as_ptr(), released, sent, capacity) };
                continue;
            }
            if n == 0 {
                return Err("native page output stopped");
            }
            let e = std::io::Error::last_os_error();
            if e.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            if matches!(
                e.raw_os_error(),
                Some(libc::EINVAL | libc::EPERM | libc::ENOSYS | libc::EOPNOTSUPP)
            ) {
                out.write_all(remaining)
                    .and_then(|_| out.flush())
                    .map_err(|_| "native output write failed")?;
                break;
            }
            return Err("native page output failed");
        }
        let mut ack = [0u8];
        input
            .read_exact(&mut ack)
            .map_err(|_| "missing native response acknowledgement")?;
        if &ack != super::pipe::RESPONSE_ACK {
            return Err("invalid native response acknowledgement");
        }
        Ok(())
    })();
    if result.is_ok() || sent == 0 {
        drop(std::mem::ManuallyDrop::into_inner(bytes));
    }
    // On failure after a loan, the pool discards the worker. The OS releases
    // the backing allocation when the process exits even if an ACK never came.
    result
}

fn output(
    input: &mut impl Read,
    out: &mut (impl Write + std::os::fd::AsRawFd),
    image: engine::NativeResult,
    persistent: bool,
    page_output: bool,
) -> Result<(), Error> {
    let engine::NativeResult {
        body,
        dimensions,
        origin,
        format,
    } = image;
    if body.len() > crate::MAX_FILE {
        return Err("native output exceeds limit");
    }
    let borrow = cfg!(target_os = "linux")
        && persistent
        && page_output
        && body.len() >= super::pipe::MIN_PAGE_BODY;
    if persistent {
        let len = (body.len() + 37) as u64
            | if borrow {
                super::pipe::RESPONSE_PAGES
            } else {
                0
            };
        out.write_all(&len.to_le_bytes())
            .map_err(|_| "native output write failed")?;
    }
    let id = match format {
        crate::request::OutputFormat::Png => 0,
        crate::request::OutputFormat::Jpeg => 1,
        crate::request::OutputFormat::Webp => 2,
        crate::request::OutputFormat::Gif => 3,
        crate::request::OutputFormat::Bmp => 4,
        crate::request::OutputFormat::Tiff => 5,
        crate::request::OutputFormat::Ico => 6,
        crate::request::OutputFormat::Avif => 7,
        crate::request::OutputFormat::Heic => 8,
        crate::request::OutputFormat::Jxl => 9,
        crate::request::OutputFormat::Svg => 10,
    };
    out.write_all(b"PXN2")
        .and_then(|_| out.write_all(&(dimensions[0] as u64).to_le_bytes()))
        .and_then(|_| out.write_all(&(dimensions[1] as u64).to_le_bytes()))
        .and_then(|_| out.write_all(&(origin[0] as u64).to_le_bytes()))
        .and_then(|_| out.write_all(&(origin[1] as u64).to_le_bytes()))
        .and_then(|_| out.write_all(&[id]))
        .map_err(|_| "native output write failed")?;
    #[cfg(target_os = "linux")]
    if borrow {
        return write_pages(input, out, body);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = input;
    out.write_all(&body)
        .and_then(|_| out.flush())
        .map_err(|_| "native output write failed")
}

pub(super) fn run(persistent: bool) -> Result<(), Error> {
    limits(persistent)?;
    let page_output = cfg!(target_os = "linux")
        && persistent
        && std::env::var_os("PIXSTRIDE_WORKER_RESPONSE_PAGES").is_some_and(|v| v == "1");
    let mut input = std::io::stdin().lock();
    let mut out = std::io::stdout().lock();
    let descriptors = persistent.then(super::handoff::inherited).flatten();
    while let Some(options) = frame(&mut input, 65536)? {
        let request: Request =
            serde_json::from_slice(&options).map_err(|_| "invalid native request")?;
        let source = source_frame(&mut input, &mut out, descriptors.as_ref(), persistent)?;
        let mark = required(&mut input, 16 * 1024 * 1024)?;
        renew_cpu_budget(persistent)?;
        output(
            &mut input,
            &mut out,
            engine::process(source, &request, &mark)?,
            persistent,
            page_output,
        )?;
        if !persistent {
            break;
        }
    }
    Ok(())
}

fn set_limit(resource: Resource, value: u64) -> Result<(), Error> {
    let limit = libc::rlimit {
        rlim_cur: value as libc::rlim_t,
        rlim_max: value as libc::rlim_t,
    };
    // SAFETY: libc supplies the resource ABI; this only changes the dedicated child.
    if unsafe { libc::setrlimit(resource, &limit) } != 0 {
        return Err("cannot set native resource limit");
    }
    Ok(())
}

fn limits(persistent: bool) -> Result<(), Error> {
    set_limit(libc::RLIMIT_CORE, 0)?;
    set_limit(libc::RLIMIT_NOFILE, 128)?;
    #[cfg(target_os = "linux")]
    {
        set_limit(libc::RLIMIT_AS, 1024 * 1024 * 1024)?;
        if persistent {
            // A reused child cannot outlive a killed server. The second getppid
            // closes the race where its parent exits before prctl is installed.
            let parent = unsafe { libc::getppid() };
            if unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) } != 0
                || unsafe { libc::getppid() } != parent
            {
                return Err("cannot bind native worker lifetime to parent");
            }
        }
    }
    renew_cpu_budget(persistent)
}

fn cpu_budget(seconds: u64, micros: u64, timeout: u64) -> u64 {
    seconds
        .saturating_add(micros.div_ceil(1_000_000))
        .saturating_add(timeout + 1)
}

fn renew_cpu_budget(persistent: bool) -> Result<(), Error> {
    let timeout = timeout()?;
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    let mut limit: libc::rlimit = unsafe { std::mem::zeroed() };
    // CPU limits are cumulative. Renew only the soft limit, preserving any
    // administrator-imposed hard ceiling, instead of granting an unbounded job.
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) } != 0
        || unsafe { libc::getrlimit(libc::RLIMIT_CPU, &mut limit) } != 0
    {
        return Err("cannot read native CPU budget");
    }
    let value = cpu_budget(
        (usage.ru_utime.tv_sec + usage.ru_stime.tv_sec).max(0) as u64,
        (usage.ru_utime.tv_usec + usage.ru_stime.tv_usec).max(0) as u64,
        timeout,
    ) as libc::rlim_t;
    limit.rlim_cur = value.min(limit.rlim_max);
    if !persistent {
        limit.rlim_max = limit.rlim_cur;
    }
    if unsafe { libc::setrlimit(libc::RLIMIT_CPU, &limit) } != 0 {
        return Err("cannot renew native CPU budget");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frames_are_separate_and_clean_eof_differs_from_truncation() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&3u64.to_le_bytes());
        bytes.extend_from_slice(b"abc");
        bytes.extend_from_slice(&1u64.to_le_bytes());
        bytes.push(b'z');
        let mut input = bytes.as_slice();
        assert_eq!(frame(&mut input, 3).unwrap(), Some(b"abc".to_vec()));
        assert_eq!(frame(&mut input, 3).unwrap(), Some(b"z".to_vec()));
        assert_eq!(frame(&mut input, 3).unwrap(), None);
        assert!(frame(&mut &[1u8][..], 3).is_err());
        assert!(frame(&mut &[4u8, 0, 0, 0, 0, 0, 0, 0][..], 3).is_err());
        assert!(frame(&mut &[3u8, 0, 0, 0, 0, 0, 0, 0, b'a'][..], 3).is_err());
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn pooled_and_legacy_responses_round_trip_across_short_pipe_reads() {
        use std::os::fd::AsRawFd;
        let cutoff = super::super::pipe::MIN_PAGE_BODY;
        for (persistent, page_output, size) in [
            (true, true, cutoff - 1),
            (true, true, cutoff),
            (true, true, cutoff * 3 + 51),
            (true, false, cutoff + 1),
            (false, true, cutoff + 1),
        ] {
            let expected: Vec<_> = (0..size).map(|x| (x % 251) as u8).collect();
            let image = engine::NativeResult {
                body: expected.clone(),
                dimensions: [91, 77],
                origin: [123, 99],
                format: crate::request::OutputFormat::Bmp,
            };
            let (mut reader, mut writer) = std::io::pipe().unwrap();
            let (mut ack_in, mut ack_out) = std::io::pipe().unwrap();
            // Keep the pipe smaller than the encoded frame to exercise partial writes.
            unsafe { libc::fcntl(reader.as_raw_fd(), libc::F_SETPIPE_SZ, 4096) };
            let producer = std::thread::spawn(move || {
                output(&mut ack_in, &mut writer, image, persistent, page_output)
            });
            let needs_ack = persistent && page_output && size >= cutoff;
            if persistent {
                let len = frame_size(&mut reader).unwrap().unwrap();
                assert_eq!(len & super::super::pipe::RESPONSE_PAGES != 0, needs_ack);
                assert_eq!(len & !super::super::pipe::RESPONSE_PAGES, size as u64 + 37);
            }
            let mut header = [0; 37];
            reader.read_exact(&mut header).unwrap();
            assert_eq!(&header[..4], b"PXN2");
            assert_eq!(header[36], 4);
            let mut bytes = vec![0; size];
            for chunk in bytes.chunks_mut(997) {
                reader.read_exact(chunk).unwrap();
            }
            assert_eq!(bytes, expected);
            if needs_ack {
                ack_out.write_all(super::super::pipe::RESPONSE_ACK).unwrap();
            }
            drop(ack_out);
            producer.join().unwrap().unwrap();
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn pages_the_parent_has_copied_leave_memory_and_the_rest_stay() {
        let page = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap();
        let body: Vec<u8> = (0..page * 64 + 123).map(|x| (x % 251) as u8).collect();
        let base = body.as_ptr();
        // Whole pages inside `from..to`: how many there are and how many are resident.
        let pages = |from: usize, to: usize| {
            let start = (base as usize + from).next_multiple_of(page);
            let count = (base as usize + to).saturating_sub(start) / page;
            let mut state = vec![0u8; count];
            let status =
                unsafe { libc::mincore(start as *mut _, count * page, state.as_mut_ptr()) };
            assert!(count == 0 || status == 0);
            (count, state.iter().filter(|&&s| s & 1 != 0).count())
        };
        let (all, resident) = pages(0, page * 64);
        assert!(all >= 63 && resident == all);
        // Nothing is given back while the pipe may still hold every lent byte.
        assert_eq!(unsafe { release_copied(base, 0, page * 8, page * 8) }, 0);
        assert_eq!(pages(0, page * 64), (all, all));
        let released = unsafe { release_copied(base, 0, page * 40, page * 8) };
        assert!(released > page * 31 && released <= page * 32);
        let (gone, resident) = pages(0, released);
        assert!(gone >= 31 && resident == 0);
        let (kept, resident) = pages(released, page * 64);
        assert!(kept >= 31 && resident == kept);
        assert!(body[released..]
            .iter()
            .enumerate()
            .all(|(i, &v)| v == ((released + i) % 251) as u8));
        // An unknown capacity (not a pipe) gives nothing back.
        assert_eq!(
            unsafe { release_copied(base, released, body.len(), usize::MAX) },
            released
        );
    }

    #[test]
    fn cpu_limit_renews_after_prior_images_and_rounds_partial_seconds_up() {
        assert_eq!(cpu_budget(0, 0, 1), 2);
        assert_eq!(cpu_budget(17, 1, 1), 20);
        assert_eq!(cpu_budget(17, 1_000_001, 10), 30);
    }
}
