//! Local source root pinned by directory descriptor on supported Unix platforms.
//!
//! Each relative path component is opened with `O_NOFOLLOW`. The
//! directory descriptor remains authoritative if the configured path is
//! renamed or replaced. Each read is checked against its initial file metadata.

use crate::{Buffer, Error};
#[cfg(test)]
#[path = "local_tests.rs"]
mod tests;
use std::os::{
    fd::{AsRawFd, FromRawFd},
    unix::fs::{FileExt, MetadataExt, OpenOptionsExt},
};
use std::{
    ffi::{c_char, c_int, CString},
    fs::{File, Metadata, OpenOptions},
    io,
    path::Path,
};

#[cfg(target_os = "macos")]
pub(crate) const O_NONBLOCK: i32 = 0x4;
#[cfg(target_os = "macos")]
pub(crate) const O_NOFOLLOW: i32 = 0x100;
#[cfg(target_os = "macos")]
const O_DIRECTORY: i32 = 0x100000;
#[cfg(target_os = "macos")]
const O_CLOEXEC: i32 = 0x1000000;
#[cfg(target_os = "linux")]
pub(crate) const O_NONBLOCK: i32 = 0x800;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub(crate) const O_NOFOLLOW: i32 = 0x20000;
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub(crate) const O_NOFOLLOW: i32 = 0x8000;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const O_DIRECTORY: i32 = 0x10000;
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const O_DIRECTORY: i32 = 0x4000;
#[cfg(target_os = "linux")]
const O_CLOEXEC: i32 = 0x80000;
const O_RDONLY: i32 = 0;
const MAX_SOURCE: u64 = 64 * 1024 * 1024;
const MAX_SOURCE_NAME: usize = 12_000;

unsafe extern "C" {
    fn openat(fd: c_int, name: *const c_char, flags: c_int, ...) -> c_int;
}

pub struct LocalRoot {
    directory: File,
}

impl LocalRoot {
    pub fn open(path: &Path) -> Result<Self, String> {
        // Preserve configured-root symlink resolution at startup, then pin the
        // chosen directory. O_NOFOLLOW rejects a final-component substitution
        // occurring between canonicalization and this open.
        let canonical = std::fs::canonicalize(path).map_err(|_| "invalid local source root")?;
        let directory = OpenOptions::new()
            .read(true)
            .custom_flags(O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
            .open(canonical)
            .map_err(|_| "cannot open local source root safely")?;
        if !directory
            .metadata()
            .map_err(|_| "cannot inspect local source root")?
            .is_dir()
        {
            return Err("local source root must be a directory".into());
        }
        Ok(Self { directory })
    }

    fn open_name(&self, source: &str) -> Result<File, String> {
        let name = source
            .strip_prefix("local:///")
            .ok_or("local source must start with local:///")?;
        if name.is_empty()
            || name.len() > MAX_SOURCE_NAME
            || name.split('/').count() > 64
            || name
                .bytes()
                .any(|b| b < 32 || b == 127 || matches!(b, b'\\' | b'?' | b'#'))
        {
            return Err("invalid local source path".into());
        }
        let mut directory = None;
        let mut components = name.split('/').peekable();
        while let Some(component) = components.next() {
            if matches!(component, "" | "." | "..") {
                return Err("invalid local path component".into());
            }
            let component = CString::new(component).map_err(|_| "invalid local source name")?;
            let flags = O_RDONLY
                | O_NONBLOCK
                | O_NOFOLLOW
                | O_CLOEXEC
                | if components.peek().is_some() {
                    O_DIRECTORY
                } else {
                    0
                };
            let file = loop {
                // SAFETY: directory pins the parent while openat resolves one
                // NUL-terminated component. NOFOLLOW applies at every level;
                // no creation flag is set, and success transfers one owned fd.
                let parent = directory.as_ref().unwrap_or(&self.directory);
                let fd = unsafe { openat(parent.as_raw_fd(), component.as_ptr(), flags) };
                if fd >= 0 {
                    break unsafe { File::from_raw_fd(fd) };
                }
                if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                    return Err("file not found or cannot be opened safely".into());
                }
            };
            if components.peek().is_none() {
                return Ok(file);
            }
            directory = Some(file);
        }
        Err("local object required".into())
    }

    pub fn open_source(&self, source: &str) -> Result<LocalFile, String> {
        LocalFile::new(self.open_name(source)?, MAX_SOURCE).map_err(str::to_owned)
    }
}

fn same_identity(before: &Metadata, after: &Metadata) -> bool {
    after.file_type().is_file()
        && after.dev() == before.dev()
        && after.ino() == before.ino()
        && after.len() == before.len()
        && after.mtime() == before.mtime()
        && after.mtime_nsec() == before.mtime_nsec()
        && after.ctime() == before.ctime()
        && after.ctime_nsec() == before.ctime_nsec()
}

/// A pinned regular file and the identity against which its private copy is validated.
pub(crate) struct LocalFile {
    file: File,
    before: Metadata,
}

impl LocalFile {
    pub(crate) fn new(file: File, limit: u64) -> Result<Self, Error> {
        let before = file.metadata().map_err(|_| "cannot inspect source file")?;
        if !before.is_file() {
            return Err("source is not a regular file");
        }
        if before.len() > limit.min(MAX_SOURCE) {
            return Err("source exceeds read limit");
        }
        Ok(Self { file, before })
    }

    pub(crate) fn len(&self) -> usize {
        // The size is bounded to 64 MiB on the supported 64-bit Unix targets.
        self.before.len() as usize
    }

    pub(crate) fn modified(&self) -> Option<std::time::SystemTime> {
        self.before.modified().ok()
    }

    fn read_at(&self, bytes: &mut [u8], offset: usize) -> Result<usize, Error> {
        loop {
            match self.file.read_at(bytes, offset as u64) {
                Ok(n) => return Ok(n),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err("source read failed"),
            }
        }
    }

    fn read_exact_at(&self, mut bytes: &mut [u8], mut offset: usize) -> Result<(), Error> {
        while !bytes.is_empty() {
            let n = self.read_at(bytes, offset)?;
            if n == 0 {
                return Err("source file changed while reading");
            }
            bytes = &mut bytes[n..];
            offset += n;
        }
        Ok(())
    }

    pub(crate) fn finish(&self) -> Result<(), Error> {
        if self.read_at(&mut [0], self.len())? != 0 {
            return Err("source file changed while reading");
        }
        let after = self
            .file
            .metadata()
            .map_err(|_| "cannot inspect source file")?;
        if !same_identity(&self.before, &after) {
            return Err("source file changed while reading");
        }
        Ok(())
    }

    pub(crate) fn read(&self) -> Result<Buffer, Error> {
        let mut bytes = Buffer::new(self.len())?;
        self.read_exact_at(bytes.as_mut_slice(), 0)?;
        self.finish()?;
        Ok(bytes)
    }

    #[cfg(feature = "native-codecs")]
    pub(crate) fn stream_from(
        &self,
        mut offset: usize,
        mut send: impl FnMut(&[u8]) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let mut chunk = [0; 64 * 1024];
        while offset < self.len() {
            let size = chunk.len().min(self.len() - offset);
            self.read_exact_at(&mut chunk[..size], offset)?;
            send(&chunk[..size])?;
            offset += size;
        }
        Ok(())
    }

    #[cfg(all(feature = "native-codecs", target_os = "linux"))]
    pub(crate) fn file(&self) -> &File {
        &self.file
    }

    #[cfg(feature = "native-codecs")]
    pub(crate) fn needs_worker(&self, request: &crate::request::Request) -> Result<bool, Error> {
        use crate::processing::native;
        use crate::request::OutputFormat;

        let mut header = [0; 32];
        let n = self.len().min(header.len());
        self.read_exact_at(&mut header[..n], 0)?;
        let header = &header[..n];
        if native::needs(header) {
            return Ok(true);
        }
        if !request.extra.accelerated
            || !request.strip_metadata
            || (request.format == Some(OutputFormat::Webp)
                && request.quality.is_some_and(|q| q != 100))
        {
            return Ok(false);
        }
        match native::sniff(header) {
            // The compatibility facade has no built-in image shortcut for
            // these inputs in accelerated mode. Establish that its metadata
            // checks would succeed before streaming directly to the worker.
            Some(OutputFormat::Jpeg)
                if self.len() >= 1024 * 1024 && request.format != Some(OutputFormat::Png) =>
            {
                // The parser returns success only at SOS or EOI. A short
                // prefix therefore cannot hide a later pre-scan metadata error.
                let mut prefix = [0; 4096];
                prefix[..header.len()].copy_from_slice(header);
                self.read_exact_at(&mut prefix[header.len()..], header.len())?;
                Ok(crate::metadata::jpeg_metadata(&prefix, true)
                    .is_ok_and(|metadata| metadata.icc.is_none()))
            }
            Some(OutputFormat::Png)
                if self.len() >= 1024 * 1024
                    && request.format.is_some_and(|f| f != OutputFormat::Png) =>
            {
                self.has_plain_png_chunks()
            }
            Some(OutputFormat::Gif) => Ok(true),
            Some(OutputFormat::Bmp) if header.len() >= 18 => {
                let dib = u32::from_le_bytes(header[14..18].try_into().unwrap());
                Ok(matches!(dib, 12 | 40 | 52 | 56 | 64 | 108) && self.len() >= 14 + dib as usize)
            }
            Some(OutputFormat::Tiff) if header.len() >= 8 => self.has_plain_tiff_directory(header),
            _ => Ok(false),
        }
    }

    #[cfg(feature = "native-codecs")]
    fn has_plain_png_chunks(&self) -> Result<bool, Error> {
        // Only the data chunks may be skipped. The complete decoder still
        // receives the entire verified snapshot, including all data CRCs.
        let mut head = [0; 33];
        self.read_exact_at(&mut head, 0)?;
        if &head[8..16] != b"\0\0\0\rIHDR"
            || crc32fast::hash(&head[12..29])
                != u32::from_be_bytes(head[29..33].try_into().unwrap())
        {
            return Ok(false);
        }
        let mut at = head.len();
        let mut saw_data = false;
        let mut chunk = [0; 8];
        for _ in 0..1024 {
            if self.len() - at < 12 {
                return Ok(false);
            }
            self.read_exact_at(&mut chunk, at)?;
            let len = u32::from_be_bytes(chunk[..4].try_into().unwrap()) as usize;
            if len > self.len() - at - 12 {
                return Ok(false);
            }
            match &chunk[4..] {
                b"IDAT" => saw_data = true,
                b"PLTE" if at == 33 && (3..=768).contains(&len) && len.is_multiple_of(3) => (),
                b"IEND" => return Ok(saw_data && len == 0 && at + 12 == self.len()),
                _ => return Ok(false),
            }
            at += 12 + len;
        }
        Ok(false)
    }

    #[cfg(feature = "native-codecs")]
    fn has_plain_tiff_directory(&self, header: &[u8]) -> Result<bool, Error> {
        // The first IFD may follow megabytes of compressed strips. Read only
        // its directory. Profiles, orientation, multiple pages and unusual
        // directory sizes retain the full metadata parser.
        let little = header.starts_with(b"II");
        let at = crate::metadata::read32(header, 4, little)? as usize;
        if at < 8 || at > self.len() {
            return Ok(false);
        }
        let mut directory = [0; 512];
        let size = (self.len() - at).min(directory.len());
        let dir = &mut directory[..size];
        self.read_exact_at(dir, at)?;
        let Ok(count) = crate::metadata::read16(dir, 0, little) else {
            return Ok(false);
        };
        let end = 2 + usize::from(count) * 12;
        if crate::metadata::read32(dir, end, little) != Ok(0) {
            return Ok(false);
        }
        for entry in dir[2..end].chunks_exact(12) {
            if matches!(crate::metadata::read16(entry, 0, little)?, 0x0112 | 0x8773) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
