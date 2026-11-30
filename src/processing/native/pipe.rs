//! Owned nonblocking native-worker pipes share one absolute exchange deadline.
use crate::Error;
use std::{
    io::{ErrorKind, IoSlice, Read, Write},
    os::fd::AsRawFd,
    time::Instant,
};

pub(super) fn nonblocking(pipe: &impl AsRawFd) -> Result<(), Error> {
    let fd = pipe.as_raw_fd();
    // SAFETY: fd belongs to the live pipe; preserve all flags except O_NONBLOCK.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err("cannot configure native pipe");
    }
    #[cfg(target_os = "linux")]
    // A bounded larger pipe avoids dozens of handoffs for ordinary encoded
    // sources. Kernel/user quotas may deny it: retain the original safe pipe.
    unsafe {
        let capacity = libc::fcntl(fd, libc::F_GETPIPE_SZ);
        if capacity > 0 && capacity < 1024 * 1024 {
            libc::fcntl(fd, libc::F_SETPIPE_SZ, 1024 * 1024);
        }
    }
    Ok(())
}

fn remaining(deadline: Instant) -> Result<std::time::Duration, Error> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or("native processing deadline exceeded")
}

fn wait(pipe: &impl AsRawFd, events: i16, deadline: Instant) -> Result<(), Error> {
    loop {
        let milliseconds = remaining(deadline)?
            .as_millis()
            .saturating_add(1)
            .min(i32::MAX as u128) as i32;
        let mut descriptor = libc::pollfd {
            fd: pipe.as_raw_fd(),
            events,
            revents: 0,
        };
        // SAFETY: one valid descriptor, bounded timeout, no shared mutable poll state.
        let ready = unsafe { libc::poll(&mut descriptor, 1, milliseconds) };
        if ready > 0 {
            if descriptor.revents & libc::POLLNVAL != 0 {
                return Err("invalid native pipe");
            }
            // HUP/ERR are handled by the next read/write; HUP may retain readable bytes.
            return Ok(());
        }
        if ready < 0 && std::io::Error::last_os_error().kind() != ErrorKind::Interrupted {
            return Err("native pipe wait failed");
        }
    }
}

pub(super) fn write_all(
    pipe: &mut (impl Write + AsRawFd),
    mut parts: &mut [IoSlice<'_>],
    deadline: Instant,
) -> Result<(), Error> {
    IoSlice::advance_slices(&mut parts, 0);
    while !parts.is_empty() {
        remaining(deadline)?;
        match pipe.write_vectored(parts) {
            Ok(0) => return Err("native input rejected"),
            Ok(n) => IoSlice::advance_slices(&mut parts, n),
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == ErrorKind::WouldBlock => wait(pipe, libc::POLLOUT, deadline)?,
            Err(_) => return Err("native input rejected"),
        }
    }
    Ok(())
}

pub(super) fn read_exact(
    pipe: &mut (impl Read + AsRawFd),
    mut bytes: &mut [u8],
    deadline: Instant,
) -> Result<(), Error> {
    while !bytes.is_empty() {
        remaining(deadline)?;
        match pipe.read(bytes) {
            Ok(0) => return Err("native worker closed output"),
            Ok(n) => bytes = &mut bytes[n..],
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == ErrorKind::WouldBlock => wait(pipe, libc::POLLIN, deadline)?,
            Err(_) => return Err("native frame read failed"),
        }
    }
    Ok(())
}

pub(super) fn frame(
    pipe: &mut (impl Read + AsRawFd),
    limit: usize,
    deadline: Instant,
) -> Result<Vec<u8>, Error> {
    let mut size = [0; 8];
    read_exact(pipe, &mut size, deadline)?;
    let size = u64::from_le_bytes(size);
    if size > limit as u64 {
        return Err("native frame exceeds limit");
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(size as usize)
        .map_err(|_| "native frame allocation failed")?;
    bytes.resize(size as usize, 0);
    read_exact(pipe, &mut bytes, deadline)?;
    Ok(bytes)
}

pub(super) fn exchange(
    input: &mut (impl Write + AsRawFd),
    output: &mut (impl Read + AsRawFd),
    options: &[u8],
    source: impl AsRef<[u8]>,
    mark: &[u8],
    deadline: Instant,
) -> Result<Vec<u8>, Error> {
    let bytes = source.as_ref();
    let sizes = [options, bytes, mark].map(|part| (part.len() as u64).to_le_bytes());
    let mut frames = [
        IoSlice::new(&sizes[0]),
        IoSlice::new(options),
        IoSlice::new(&sizes[1]),
        IoSlice::new(bytes),
        IoSlice::new(&sizes[2]),
        IoSlice::new(mark),
    ];
    write_all(input, &mut frames, deadline)?;
    // The pipe owns the uploaded bytes. Release any parent snapshot before awaiting the result.
    drop(source);
    frame(output, super::worker::OUTPUT_LIMIT, deadline)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        net::Shutdown,
        os::unix::net::UnixStream,
        time::{Duration, Instant},
    };

    #[test]
    fn uploaded_source_is_released_before_worker_response() {
        use std::sync::mpsc;

        struct Source(Vec<u8>, mpsc::Sender<()>);
        impl AsRef<[u8]> for Source {
            fn as_ref(&self) -> &[u8] {
                &self.0
            }
        }
        impl Drop for Source {
            fn drop(&mut self) {
                let _ = self.1.send(());
            }
        }

        let (mut client, mut peer) = UnixStream::pair().unwrap();
        let mut output = client.try_clone().unwrap();
        nonblocking(&client).unwrap();
        let (released, received) = mpsc::channel();
        let source = Source(vec![0x53; 4096], released);
        let worker = std::thread::spawn(move || {
            for expected in [&b"options"[..], &[0x53; 4096], b"mark"] {
                let bytes = super::super::worker::frame(&mut peer, 4096)
                    .unwrap()
                    .unwrap();
                assert_eq!(bytes, expected);
            }
            // A parent retaining the source while reading the response would deadlock here.
            received.recv_timeout(Duration::from_secs(3)).unwrap();
            peer.write_all(&4u64.to_le_bytes()).unwrap();
            peer.write_all(b"done").unwrap();
        });
        let result = exchange(
            &mut client,
            &mut output,
            b"options",
            source,
            b"mark",
            Instant::now() + Duration::from_secs(5),
        );
        drop((client, output));
        worker.join().unwrap();
        assert_eq!(result.unwrap(), b"done");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn pipe_capacity_increases_only_within_the_kernel_allowed_bound() {
        let (probe, _probe_writer) = std::io::pipe().unwrap();
        let permitted =
            unsafe { libc::fcntl(probe.as_raw_fd(), libc::F_SETPIPE_SZ, 1024 * 1024) } >= 0;
        let (reader, _writer) = std::io::pipe().unwrap();
        let original = unsafe { libc::fcntl(reader.as_raw_fd(), libc::F_GETPIPE_SZ) };
        nonblocking(&reader).unwrap();
        let size = unsafe { libc::fcntl(reader.as_raw_fd(), libc::F_GETPIPE_SZ) };
        assert!(size >= original);
        if permitted {
            assert_eq!(size, 1024 * 1024);
        } else {
            assert!(size <= original.max(1024 * 1024));
        }
    }

    #[test]
    fn transfers_more_than_the_pipe_capacity_without_helper_io_threads() {
        let (mut sender, mut receiver) = UnixStream::pair().unwrap();
        nonblocking(&sender).unwrap();
        nonblocking(&receiver).unwrap();
        assert_ne!(
            unsafe { libc::fcntl(sender.as_raw_fd(), libc::F_GETFL) } & libc::O_NONBLOCK,
            0
        );
        let expected: Vec<u8> = (0..1024 * 1024).map(|i| (i % 251) as u8).collect();
        let deadline = Instant::now() + Duration::from_secs(3);
        let reader = std::thread::spawn(move || {
            let mut actual = vec![0; 1024 * 1024];
            read_exact(&mut receiver, &mut actual, deadline).unwrap();
            actual
        });
        let (first, second) = expected.split_at(333_333);
        write_all(
            &mut sender,
            &mut [
                IoSlice::new(&[]),
                IoSlice::new(first),
                IoSlice::new(second),
                IoSlice::new(&[]),
            ],
            deadline,
        )
        .unwrap();
        assert_eq!(reader.join().unwrap(), expected);
    }

    #[test]
    fn a_silent_peer_and_a_blocked_writer_both_obey_the_deadline() {
        let (mut sender, _silent) = UnixStream::pair().unwrap();
        nonblocking(&sender).unwrap();
        let start = Instant::now();
        assert_eq!(
            read_exact(&mut sender, &mut [0; 1], start + Duration::from_millis(30)),
            Err("native processing deadline exceeded")
        );
        assert!(start.elapsed() < Duration::from_secs(1));
        let start = Instant::now();
        assert_eq!(
            write_all(
                &mut sender,
                &mut [IoSlice::new(&vec![1; 4 * 1024 * 1024])],
                start + Duration::from_millis(30)
            ),
            Err("native processing deadline exceeded")
        );
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn eof_in_the_middle_of_a_frame_is_an_error() {
        let (mut sender, mut receiver) = UnixStream::pair().unwrap();
        nonblocking(&receiver).unwrap();
        sender.write_all(&[1, 2]).unwrap();
        sender.shutdown(Shutdown::Write).unwrap();
        assert_eq!(
            read_exact(
                &mut receiver,
                &mut [0; 3],
                Instant::now() + Duration::from_secs(1)
            ),
            Err("native worker closed output")
        );
    }
}
