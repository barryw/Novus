use crate::fmt;
use crate::io::{self, BorrowedCursor, IoSlice, IoSliceMut};
use crate::path::Path;
use crate::sync::atomic::{AtomicU32, Ordering};
use crate::sys::fs::{File, OpenOptions};

static NEXT_PIPE: AtomicU32 = AtomicU32::new(0);

pub struct Pipe(File);

pub fn pipe() -> io::Result<(Pipe, Pipe)> {
    let name = format!("PIPE:novus-{:08x}-{:08x}", crate::process::id(), NEXT_PIPE.fetch_add(1, Ordering::Relaxed));
    let path = Path::new(&name);
    let mut reader_options = OpenOptions::new();
    reader_options.read(true);
    let mut writer_options = OpenOptions::new();
    writer_options.write(true);
    writer_options.create(true);
    writer_options.truncate(true);
    // Without a mounted PIPE: handler, DOS would put up a "Please insert
    // volume PIPE:" requester and wait for the user.
    crate::sys::env::without_requesters(|| {
        let reader = File::open(path, &reader_options)?;
        let writer = File::open(path, &writer_options)?;
        Ok((Pipe(reader), Pipe(writer)))
    })
}

impl Pipe {
    pub fn try_clone(&self) -> io::Result<Self> {
        self.0.duplicate().map(Self)
    }

    pub(crate) fn raw_handle(&self) -> u32 {
        self.0.raw_handle()
    }

    pub(crate) fn duplicate_file(&self) -> io::Result<File> {
        self.0.duplicate()
    }

    pub fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }

    pub fn read_buf(&self, buf: BorrowedCursor<'_, u8>) -> io::Result<()> {
        self.0.read_buf(buf)
    }

    pub fn read_vectored(&self, bufs: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        self.0.read_vectored(bufs)
    }

    pub fn is_read_vectored(&self) -> bool {
        false
    }

    pub fn read_to_end(&self, buf: &mut Vec<u8>) -> io::Result<usize> {
        let start = buf.len();
        let mut chunk = [0; 4096];
        loop {
            match self.read(&mut chunk) {
                Ok(0) => return Ok(buf.len() - start),
                Ok(count) => buf.extend_from_slice(&chunk[..count]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            }
        }
    }

    pub fn write(&self, buf: &[u8]) -> io::Result<usize> {
        let count = self.0.write(buf)?;
        // Queue-Handler holds partial blocks until Flush or writer close.
        if count != 0 { self.0.flush()?; }
        Ok(count)
    }

    pub fn write_vectored(&self, bufs: &[IoSlice<'_>]) -> io::Result<usize> {
        io::default_write_vectored(|buf| self.write(buf), bufs)
    }

    pub fn is_write_vectored(&self) -> bool {
        false
    }
}

impl fmt::Debug for Pipe {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("Pipe").field(&self.0).finish()
    }
}
