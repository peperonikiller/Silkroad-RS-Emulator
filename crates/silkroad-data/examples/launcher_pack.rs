//! Extract only the selected entries for tools/launcher-release.py. Never open a pack for writing.
use pk2_sync::sync::readonly::Pk2;
use std::{
    env,
    error::Error,
    io::{self, Read, Write},
    path::PathBuf,
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let dir = PathBuf::from(args.next().ok_or("missing pack directory")?);
    let key = env::var("SILKROAD_PK2_KEY")?;
    let mut output = io::stdout().lock();
    for entry in args {
        let entry = entry.to_str().ok_or("invalid path")?;
        let (name, path) = entry.split_once('/').ok_or("expected archive/path")?;
        if !matches!(
            name,
            "media.pk2" | "data.pk2" | "map.pk2" | "particles.pk2" | "music.pk2"
        ) {
            return Err("unsupported archive".into());
        }
        let disk = std::fs::read_dir(&dir)?
            .filter_map(Result::ok)
            .find(|f| f.file_name().to_string_lossy().eq_ignore_ascii_case(name))
            .ok_or("archive not found")?;
        let pk2 = Pk2::open_readonly(disk.path(), &key)?;
        let file = pk2.open_file(&format!("/{path}"))?;
        let mut bytes = Vec::new();
        file.take(64 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
        if bytes.is_empty() || bytes.len() > 64 * 1024 * 1024 {
            return Err("empty or oversized entry".into());
        }
        output.write_all(&(bytes.len() as u32).to_le_bytes())?;
        output.write_all(&bytes)?;
    }
    Ok(())
}
