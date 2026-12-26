// Only changed PK2 byte ranges are journaled, never an archive snapshot.
use anyhow::{ensure, Result};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    os::windows::io::AsRawHandle,
    path::Path,
};
use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};

// Gateway, store and launcher bitmaps, including their directory blocks.
const LIMIT: u64 = 6 * 1024 * 1024;
type Record = (u64, Vec<u8>);
type Undo = ([u32; 3], u64, Vec<Record>);

pub(crate) fn identity(file: &File) -> io::Result<[u32; 3]> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok([info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow])
}

pub fn save(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(format!(
        "{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let mut f = File::create_new(&tmp)?;
    let result = (|| {
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub fn recover(file: &mut File, path: &Path) -> Result<()> {
    if !path.try_exists()? {
        return Ok(());
    }
    ensure!(path.metadata()?.len() < LIMIT * 5, "Unrecognized pending update.");
    let (id, len, records): Undo = serde_json::from_slice(&fs::read(path)?)?;
    let current = file.metadata()?.len();
    ensure!(
        id == identity(file)?
            && current >= len
            && current - len <= LIMIT
            && records.len() <= 512
            && records.iter().all(|(off, data)| *off >= 256
                && *off <= len
                && data.len() as u64 <= LIMIT
                && data.len() as u64 <= len - *off),
        "Pending update does not match this Media.pk2. Check the game files."
    );
    for (offset, data) in records.into_iter().rev() {
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(&data)?;
    }
    file.set_len(len)?;
    file.sync_all()?;
    fs::remove_file(path)?;
    Ok(())
}

pub struct Journal<'a> {
    file: &'a mut File,
    path: &'a Path,
    undo: Undo,
}
impl<'a> Journal<'a> {
    pub fn new(file: &'a mut File, path: &'a Path) -> io::Result<Self> {
        let undo = (identity(file)?, file.metadata()?.len(), Vec::new());
        Ok(Self { file, path, undo })
    }
}
impl Read for Journal<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file.read(buf)
    }
}
impl Seek for Journal<'_> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.file.seek(pos)
    }
}
impl Write for Journal<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let offset = self.file.stream_position()?;
        let len = self.undo.1;
        if offset < 256
            || buf.len() as u64 > LIMIT
            || self.undo.2.iter().map(|r| r.1.len() as u64).sum::<u64>() + buf.len() as u64 > LIMIT
            || offset + buf.len() as u64 > len + LIMIT
            || self.undo.2.len() >= 512
        {
            return Err(io::Error::other("Unexpected archive write"));
        }
        let mut original = vec![0; buf.len().min(len.saturating_sub(offset) as usize)];
        self.file.read_exact(&mut original)?;
        self.file.seek(SeekFrom::Start(offset))?;
        self.undo.2.push((offset.min(len), original));
        save(self.path, &serde_json::to_vec(&self.undo)?)?;
        self.file.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[test]
fn interrupted_update_rolls_back_overwrites_and_appends() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("rr-undo-{}-test", std::process::id()));
    fs::create_dir(&dir)?;
    let src = dir.join("sample");
    let path = dir.join("pending");
    let mut file = File::create_new(&src)?;
    file.write_all(&[7; 1024])?;
    {
        let mut staged = Journal::new(&mut file, &path)?;
        staged.seek(SeekFrom::Start(500))?;
        staged.write_all(b"before")?;
        staged.seek(SeekFrom::Start(503))?;
        staged.write_all(b"overlap")?;
        staged.seek(SeekFrom::End(0))?;
        staged.write_all(b"append")?;
    }
    recover(&mut file, &path)?;
    assert_eq!(fs::read(&src)?, vec![7; 1024]);
    drop(file);
    fs::remove_dir_all(dir)?;
    Ok(())
}
