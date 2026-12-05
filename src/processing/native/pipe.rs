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

pub(super) const RESPONSE_ACK: &[u8; 1] = b"R";
pub(super) const RESPONSE_PAGES: u64 = 1 << 63;
pub(super) const MIN_PAGE_BODY: usize = 128 * 1024;

fn response_frame(
    input: &mut (impl Write + AsRawFd),
    pipe: &mut (impl Read + AsRawFd),
    limit: usize,
    deadline: Instant,
) -> Result<Vec<u8>, Error> {
    let mut size = [0; 8];
    read_exact(pipe, &mut size, deadline)?;
    let size = u64::from_le_bytes(size);
    let borrowed = size & RESPONSE_PAGES != 0;
    let size = size & !RESPONSE_PAGES;
    if borrowed && (!cfg!(target_os = "linux") || size < (37 + MIN_PAGE_BODY) as u64) {
        return Err("invalid native page response");
    }
    if size > limit as u64 {
        return Err("native frame exceeds limit");
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(size as usize)
        .map_err(|_| "native frame allocation failed")?;
    bytes.resize(size as usize, 0);
    read_exact(pipe, &mut bytes, deadline)?;
    if borrowed {
        write_all(input, &mut [IoSlice::new(RESPONSE_ACK)], deadline)?;
    }
    Ok(bytes)
}

pub(super) enum Upload<S> {
    Bytes(S),
    Local(crate::local::LocalFile),
}

impl<S: AsRef<[u8]>> Upload<S> {
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Bytes(source) => source.as_ref().len(),
            Self::Local(file) => file.len(),
        }
    }
}

#[cfg(target_os = "linux")]
fn send_file(
    file: &crate::local::LocalFile,
    input: &mut (impl Write + AsRawFd),
    deadline: Instant,
) -> Result<(), Error> {
    let mut offset: libc::loff_t = 0;
    while (offset as usize) < file.len() {
        remaining(deadline)?;
        // SAFETY: both descriptors remain live. The kernel advances the private
        // positioned offset only for bytes actually queued into the worker pipe.
        let n = unsafe {
            libc::splice(
                file.file().as_raw_fd(),
                &mut offset,
                input.as_raw_fd(),
                std::ptr::null_mut(),
                file.len() - offset as usize,
                libc::SPLICE_F_NONBLOCK,
            )
        };
        if n > 0 {
            continue;
        }
        if n == 0 {
            return Err("source file changed while reading");
        }
        let error = std::io::Error::last_os_error();
        match error.kind() {
            ErrorKind::Interrupted => continue,
            ErrorKind::WouldBlock => wait(input, libc::POLLOUT, deadline)?,
            _ if matches!(
                error.raw_os_error(),
                Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP | libc::EPERM | libc::EXDEV)
            ) =>
            {
                break
            }
            _ => return Err("source read failed"),
        }
    }
    if (offset as usize) < file.len() {
        // Filesystems and container policies may implement only ordinary reads.
        file.stream_from(offset as usize, |chunk| {
            write_all(input, &mut [IoSlice::new(chunk)], deadline)
        })?;
    }
    Ok(())
}

pub(super) fn exchange(
    input: &mut (impl Write + AsRawFd),
    output: &mut (impl Read + AsRawFd),
    options: &[u8],
    source: Upload<impl AsRef<[u8]>>,
    mark: &[u8],
    deadline: Instant,
    queued: impl FnOnce(),
) -> Result<Vec<u8>, Error> {
    let options_len = (options.len() as u64).to_le_bytes();
    let source_len = source.len() as u64;
    #[cfg(target_os = "linux")]
    let source_len = if matches!(source, Upload::Local(_)) {
        source_len | super::worker::ACK_SOURCE
    } else {
        source_len
    };
    let source_len = source_len.to_le_bytes();
    let mark_len = (mark.len() as u64).to_le_bytes();
    let mut header = [
        IoSlice::new(&options_len),
        IoSlice::new(options),
        IoSlice::new(&source_len),
    ];
    match source {
        Upload::Bytes(bytes) => {
            let mut frames = [
                header[0],
                header[1],
                header[2],
                IoSlice::new(bytes.as_ref()),
                IoSlice::new(&mark_len),
                IoSlice::new(mark),
            ];
            write_all(input, &mut frames, deadline)?;
            queued();
        }
        Upload::Local(file) => {
            write_all(input, &mut header, deadline)?;
            queued();
            #[cfg(target_os = "linux")]
            {
                send_file(&file, input, deadline)?;
                let mut ack = [0];
                read_exact(output, &mut ack, deadline)?;
                if &ack != b"S" {
                    return Err("invalid native source acknowledgement");
                }
            }
            #[cfg(not(target_os = "linux"))]
            file.stream_from(0, |chunk| {
                write_all(input, &mut [IoSlice::new(chunk)], deadline)
            })?;
            file.finish()?;
            // The worker cannot begin decoding until the complete source has passed
            // the EOF and identity checks and we send the final watermark frame.
            write_all(
                input,
                &mut [IoSlice::new(&mark_len), IoSlice::new(mark)],
                deadline,
            )?;
        }
    }
    response_frame(input, output, super::worker::OUTPUT_LIMIT, deadline)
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
            Upload::Bytes(source),
            b"mark",
            Instant::now() + Duration::from_secs(5),
            || {},
        );
        drop((client, output));
        worker.join().unwrap();
        assert_eq!(result.unwrap(), b"done");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn file_pages_are_private_before_the_parent_commits_the_request() {
        // Use the real two-pipe topology. Mutate the inode after all source bytes
        // reached the worker but before it acknowledges owning those private bytes.
        for mutate in [false, true] {
            let path = std::env::temp_dir()
                .join(format!("pixstride-upload-{}-{mutate}", std::process::id()));
            let mut opened = std::fs::File::options()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&path)
                .unwrap();
            std::fs::remove_file(&path).unwrap();
            let source = vec![0x8bu8; 2 * 1024 * 1024 + 17];
            opened.write_all(&source).unwrap();
            let file =
                crate::local::LocalFile::new(opened.try_clone().unwrap(), crate::MAX_FILE as u64)
                    .unwrap();
            let (mut worker_in, mut input) = std::io::pipe().unwrap();
            let (mut output, mut worker_out) = std::io::pipe().unwrap();
            nonblocking(&input).unwrap();
            nonblocking(&output).unwrap();
            let child = std::thread::spawn(move || {
                assert_eq!(
                    super::super::worker::frame(&mut worker_in, 64)
                        .unwrap()
                        .unwrap(),
                    b"options"
                );
                let mut ack = Vec::new();
                let received =
                    super::super::worker::source_frame(&mut worker_in, &mut ack, true).unwrap();
                assert_eq!(received, source);
                if mutate {
                    opened.set_len(0).unwrap();
                }
                worker_out.write_all(&ack).unwrap();
                let mark = super::super::worker::frame(&mut worker_in, 64).unwrap();
                if mutate {
                    assert!(mark.is_none(), "changed input must never be committed");
                } else {
                    assert_eq!(mark.unwrap(), b"mark");
                    worker_out.write_all(&4u64.to_le_bytes()).unwrap();
                    worker_out.write_all(b"done").unwrap();
                }
            });
            let result = exchange(
                &mut input,
                &mut output,
                b"options",
                Upload::<&[u8]>::Local(file),
                b"mark",
                Instant::now() + Duration::from_secs(5),
                || {},
            );
            drop(input);
            child.join().unwrap();
            if mutate {
                assert_eq!(result, Err("source file changed while reading"));
            } else {
                assert_eq!(result.unwrap(), b"done");
            }
        }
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

    #[cfg(target_os = "linux")]
    #[test]
    fn borrowed_response_is_acknowledged_only_after_its_complete_body() {
        let (mut reader, mut writer) = std::io::pipe().unwrap();
        let (mut ack_in, mut ack_out) = std::io::pipe().unwrap();
        nonblocking(&reader).unwrap();
        nonblocking(&ack_out).unwrap();
        let body = vec![0xb4; MIN_PAGE_BODY + 37];
        let size = ((body.len() as u64) | RESPONSE_PAGES).to_le_bytes();
        let producer = std::thread::spawn(move || {
            writer.write_all(&size).unwrap();
            writer.write_all(&body[..body.len() - 1]).unwrap();
            drop(writer);
            let mut ack = Vec::new();
            ack_in.read_to_end(&mut ack).unwrap();
            assert!(ack.is_empty());
        });
        assert!(response_frame(
            &mut ack_out,
            &mut reader,
            super::super::worker::OUTPUT_LIMIT,
            Instant::now() + Duration::from_secs(3)
        )
        .is_err());
        drop(ack_out);
        producer.join().unwrap();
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
