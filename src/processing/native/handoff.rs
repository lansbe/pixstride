//! How a local source file reaches a pooled worker: as its open descriptor,
//! which the worker reads into private memory, or as pages through the pipe.
use super::pipe::{read_exact, write_all};
use super::worker::{ACK_SOURCE, DESCRIPTOR_SOURCE};
use crate::{local::LocalFile, Error};
use std::{
    io::{ErrorKind, IoSlice, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::net::UnixStream,
    },
    time::Instant,
};

/// The worker learns the number of its end of the descriptor socket here.
pub(super) const SOCKET: &str = "PIXSTRIDE_WORKER_DESCRIPTORS";
/// A smaller file fits the pipe in one piece. A larger one keeps the parent
/// and the worker on the pipe's lock for as long as the worker copies.
const SMALLEST: usize = 1024 * 1024;
pub(super) const READY: u8 = b'S';
pub(super) const CHANGED: u8 = b'C';

/// Room for the control message of one descriptor on every supported target.
type Control = [u64; 4];

fn message(part: &mut libc::iovec, control: &mut Control) -> libc::msghdr {
    // SAFETY: a message header of zeroes is valid and names no buffer.
    let mut message: libc::msghdr = unsafe { std::mem::zeroed() };
    message.msg_iov = part;
    message.msg_iovlen = 1;
    message.msg_control = control.as_mut_ptr().cast();
    message
}

/// Queue one byte that carries `file`. The socket does not block.
pub(super) fn send(socket: &UnixStream, file: RawFd) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    const FLAGS: libc::c_int = libc::MSG_NOSIGNAL;
    #[cfg(not(target_os = "linux"))]
    const FLAGS: libc::c_int = 0;
    let size = std::mem::size_of::<RawFd>() as libc::c_uint;
    let mut control: Control = [0; 4];
    let mut byte = *b"D";
    let mut part = libc::iovec {
        iov_base: byte.as_mut_ptr().cast(),
        iov_len: 1,
    };
    let mut message = message(&mut part, &mut control);
    // SAFETY: the control buffer is aligned for a header and holds the one
    // message written here; every pointer outlives the call.
    unsafe {
        let space = libc::CMSG_SPACE(size) as usize;
        assert!(space <= std::mem::size_of::<Control>());
        message.msg_controllen = space as _;
        let header = libc::CMSG_FIRSTHDR(&message);
        (*header).cmsg_level = libc::SOL_SOCKET;
        (*header).cmsg_type = libc::SCM_RIGHTS;
        (*header).cmsg_len = libc::CMSG_LEN(size) as _;
        libc::CMSG_DATA(header)
            .cast::<RawFd>()
            .write_unaligned(file);
        loop {
            match libc::sendmsg(socket.as_raw_fd(), &message, FLAGS) {
                1 => return Ok(()),
                n if n >= 0 => return Err(ErrorKind::WriteZero.into()),
                _ => {
                    let error = std::io::Error::last_os_error();
                    if error.kind() != ErrorKind::Interrupted {
                        return Err(error);
                    }
                }
            }
        }
    }
}

/// Take the descriptor that the next byte of the socket carries.
pub(super) fn receive(socket: &UnixStream) -> Result<OwnedFd, Error> {
    #[cfg(target_os = "linux")]
    const FLAGS: libc::c_int = libc::MSG_CMSG_CLOEXEC;
    #[cfg(not(target_os = "linux"))]
    const FLAGS: libc::c_int = 0;
    let size = std::mem::size_of::<RawFd>() as libc::c_uint;
    let mut control: Control = [0; 4];
    let mut byte = [0u8];
    let mut part = libc::iovec {
        iov_base: byte.as_mut_ptr().cast(),
        iov_len: 1,
    };
    let mut message = message(&mut part, &mut control);
    message.msg_controllen = std::mem::size_of::<Control>() as _;
    // SAFETY: the kernel writes at most the stated lengths; the header is
    // read only after a successful call and from the aligned buffer.
    unsafe {
        let received = loop {
            let n = libc::recvmsg(socket.as_raw_fd(), &mut message, FLAGS);
            if n >= 0 || std::io::Error::last_os_error().kind() != ErrorKind::Interrupted {
                break n;
            }
        };
        let header = if received == 1 {
            libc::CMSG_FIRSTHDR(&message)
        } else {
            std::ptr::null_mut()
        };
        if header.is_null()
            || (*header).cmsg_level != libc::SOL_SOCKET
            || (*header).cmsg_type != libc::SCM_RIGHTS
            || (*header).cmsg_len as u64 != u64::from(libc::CMSG_LEN(size))
        {
            return Err("native source descriptor missing");
        }
        let file = libc::CMSG_DATA(header).cast::<RawFd>().read_unaligned();
        if file < 0 {
            return Err("native source descriptor missing");
        }
        #[cfg(not(target_os = "linux"))]
        libc::fcntl(file, libc::F_SETFD, libc::FD_CLOEXEC);
        Ok(OwnedFd::from_raw_fd(file))
    }
}

/// The worker's end of the socket, when its parent left one open for it.
pub(super) fn inherited() -> Option<UnixStream> {
    let number: RawFd = std::env::var(SOCKET).ok()?.parse().ok()?;
    // SAFETY: the status call only inspects the number. The parent opened
    // this socket for this process alone, and nothing else here owns it.
    unsafe {
        let mut status: libc::stat = std::mem::zeroed();
        if number < 3
            || libc::fstat(number, &mut status) != 0
            || status.st_mode & libc::S_IFMT != libc::S_IFSOCK
        {
            return None;
        }
        libc::fcntl(number, libc::F_SETFD, libc::FD_CLOEXEC);
        Some(UnixStream::from_raw_fd(number))
    }
}

/// Read `size` bytes of the handed file into memory of this process alone.
/// `None` reports a file that ended early.
pub(super) fn body(socket: &UnixStream, size: u64) -> Result<Option<Vec<u8>>, Error> {
    use std::os::unix::fs::FileExt;
    let file = std::fs::File::from(receive(socket)?);
    if size > crate::MAX_FILE as u64 {
        return Err("native frame exceeds limit");
    }
    let mut data = vec![0; size as usize];
    let mut at = 0;
    while at < data.len() {
        match file.read_at(&mut data[at..], at as u64) {
            Ok(0) => return Ok(None),
            Ok(n) => at += n,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return Err("source read failed"),
        }
    }
    Ok(Some(data))
}

#[cfg(target_os = "linux")]
fn splice(
    file: &LocalFile,
    input: &mut (impl Write + AsRawFd),
    deadline: Instant,
) -> Result<(), Error> {
    let mut offset: libc::loff_t = 0;
    while (offset as usize) < file.len() {
        super::pipe::remaining(deadline)?;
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
            ErrorKind::WouldBlock => super::pipe::wait(input, libc::POLLOUT, deadline)?,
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
    // Filesystems and container policies may implement only ordinary reads.
    file.stream_from(offset as usize, |chunk| {
        write_all(input, &mut [IoSlice::new(chunk)], deadline)
    })
}

/// Send the request's options and its source file, and return once the
/// worker's bytes are private and the file is known not to have changed.
pub(super) fn local(
    file: &LocalFile,
    input: &mut (impl Write + AsRawFd),
    output: &mut (impl Read + AsRawFd),
    descriptors: Option<&UnixStream>,
    options: &[u8],
    deadline: Instant,
) -> Result<(), Error> {
    let handed = file.len() >= SMALLEST
        && descriptors.is_some_and(|socket| send(socket, file.file().as_raw_fd()).is_ok());
    let flags = if handed {
        ACK_SOURCE | DESCRIPTOR_SOURCE
    } else if cfg!(target_os = "linux") {
        ACK_SOURCE
    } else {
        0
    };
    let options_len = (options.len() as u64).to_le_bytes();
    let source_len = (file.len() as u64 | flags).to_le_bytes();
    let mut header = [
        IoSlice::new(&options_len),
        IoSlice::new(options),
        IoSlice::new(&source_len),
    ];
    write_all(input, &mut header, deadline)?;
    if !handed {
        #[cfg(target_os = "linux")]
        splice(file, input, deadline)?;
        #[cfg(not(target_os = "linux"))]
        file.stream_from(0, |chunk| {
            write_all(input, &mut [IoSlice::new(chunk)], deadline)
        })?;
    }
    if flags != 0 {
        let mut ack = [0];
        read_exact(output, &mut ack, deadline)?;
        match ack[0] {
            READY => {}
            CHANGED if handed => return Err("source file changed while reading"),
            _ => return Err("invalid native source acknowledgement"),
        }
    }
    // The worker cannot begin decoding until the complete source has passed
    // the EOF and identity checks and the final watermark frame follows.
    file.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn open(bytes: &[u8], name: &str) -> std::fs::File {
        let path =
            std::env::temp_dir().join(format!("pixstride-handoff-{}-{name}", std::process::id()));
        let mut file = std::fs::File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        file.write_all(bytes).unwrap();
        file
    }

    #[test]
    fn a_descriptor_crosses_the_socket_and_a_bare_byte_is_refused() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let file = open(b"handed over", "one");
        send(&ours, file.as_raw_fd()).unwrap();
        assert_eq!(body(&theirs, 11).unwrap().unwrap(), b"handed over");
        send(&ours, file.as_raw_fd()).unwrap();
        assert_eq!(body(&theirs, 12).unwrap(), None);
        (&ours).write_all(b"D").unwrap();
        assert_eq!(
            receive(&theirs).unwrap_err(),
            "native source descriptor missing"
        );
    }

    // The two pipes and the socket of a real worker. The file is cut short
    // before the worker reads it, or after its bytes are private but before
    // the parent grants the request.
    #[test]
    fn a_handed_file_is_private_before_the_parent_commits_the_request() {
        for cut in [None, Some(false), Some(true)] {
            let source = vec![0x8bu8; 2 * SMALLEST + 17];
            let opened = open(&source, &format!("{cut:?}"));
            let file = LocalFile::new(opened.try_clone().unwrap(), crate::MAX_FILE as u64).unwrap();
            let (mut worker_in, mut input) = std::io::pipe().unwrap();
            let (mut output, mut worker_out) = std::io::pipe().unwrap();
            let (ours, theirs) = UnixStream::pair().unwrap();
            ours.set_nonblocking(true).unwrap();
            super::super::pipe::nonblocking(&input).unwrap();
            super::super::pipe::nonblocking(&output).unwrap();
            let child = std::thread::spawn(move || {
                use super::super::worker::{frame, source_frame};
                assert_eq!(frame(&mut worker_in, 64).unwrap().unwrap(), b"options");
                if cut == Some(false) {
                    opened.set_len(SMALLEST as u64).unwrap();
                }
                let mut ack = Vec::new();
                let received = source_frame(&mut worker_in, &mut ack, Some(&theirs), true);
                if cut == Some(true) {
                    opened.set_len(0).unwrap();
                }
                worker_out.write_all(&ack).unwrap();
                if cut == Some(false) {
                    assert_eq!(received, Err("source file changed while reading"));
                    return;
                }
                assert_eq!(received.unwrap(), source);
                let mark = frame(&mut worker_in, 64).unwrap();
                if cut.is_some() {
                    assert!(mark.is_none(), "changed input must never be committed");
                } else {
                    assert_eq!(mark.unwrap(), b"mark");
                    worker_out.write_all(&4u64.to_le_bytes()).unwrap();
                    worker_out.write_all(b"done").unwrap();
                }
            });
            let result = super::super::pipe::exchange(
                &mut input,
                &mut output,
                Some(&ours),
                b"options",
                super::super::pipe::Upload::<&[u8]>::Local(file),
                b"mark",
                Instant::now() + Duration::from_secs(5),
            );
            drop(input);
            child.join().unwrap();
            if cut.is_some() {
                assert_eq!(result, Err("source file changed while reading"));
            } else {
                assert_eq!(result.unwrap(), b"done");
            }
        }
    }
}
