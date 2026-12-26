//! The verified Global launcher has one 32 px RT_ICON. Keep its ID, file
//! offsets and resource layout intact. Windows accepts a PNG image in RT_ICON.
use crate::journal;
use anyhow::{ensure, Context, Result};
use std::{fs, path::Path};
pub const ICON: &[u8] = include_bytes!("../skin/RR.ico");
const NAME: &str = "Silkroad.ico";
const BACKUP: &str = "RustyRoad-OriginalIcon.bak";

pub fn embed(exe: &mut [u8]) -> Result<()> {
    let row = ICON[6..]
        .chunks_exact(16)
        .take(u16::from_le_bytes(ICON[4..6].try_into()?) as usize)
        .find(|r| r[..2] == [32, 32])
        .context("Missing 32 pixel icon")?;
    let size = u32::from_le_bytes(row[8..12].try_into()?) as usize;
    let offset = u32::from_le_bytes(row[12..16].try_into()?) as usize;
    let image = &ICON[offset..offset + size];
    const SLOT: usize = 0x2be450;
    const GROUP: usize = 0x2becf8;
    const SIZE: usize = 0x2be104;
    ensure!(image.starts_with(b"\x89PNG\r\n\x1a\n") && size <= GROUP - SLOT);
    ensure!(
        exe[SIZE..SIZE + 4] == 2216u32.to_le_bytes()
            && exe[GROUP + 6..GROUP + 8] == [32, 32]
            && exe[GROUP + 18..GROUP + 20] == [1, 0],
        "Unexpected launcher icon."
    );
    exe[SLOT..GROUP].fill(0);
    exe[SLOT..SLOT + size].copy_from_slice(image);
    exe[SIZE..SIZE + 4].copy_from_slice(&row[8..12]);
    exe[GROUP + 6..GROUP + 18].copy_from_slice(&row[..12]);
    Ok(())
}

fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    ensure!(
        path.symlink_metadata()?.is_file() && path.metadata()?.len() <= 4194304,
        "Check the icon or icon backup in the launcher folder."
    );
    Ok(Some(fs::read(path)?))
}

pub struct Change {
    old: Option<Vec<u8>>,
    next: Option<Vec<u8>>,
}
impl Change {
    pub fn plan(root: &Path, apply: bool) -> Result<Self> {
        let old = read(&root.join(NAME))?;
        let backup = root.join(BACKUP);
        let original = if let Some(saved) = read(&backup)? {
            // An empty backup records that the companion icon did not exist.
            let original = (!saved.is_empty()).then_some(saved);
            ensure!(
                old == original || old.as_deref() == Some(ICON),
                "Silkroad.ico changed since the last patch. Preserve your custom icon before continuing."
            );
            original
        } else {
            if apply {
                ensure!(
                    !old.as_ref().is_some_and(Vec::is_empty),
                    "Empty Silkroad.ico. Check the file first."
                );
                journal::save(&backup, old.as_deref().unwrap_or_default())?;
            }
            old.clone()
        };
        Ok(Self {
            old,
            next: if apply { Some(ICON.to_vec()) } else { original },
        })
    }
    pub fn write(&self, root: &Path, rollback: bool) -> Result<()> {
        let path = root.join(NAME);
        let data = if rollback { &self.old } else { &self.next };
        if self.old == self.next || read(&path)? == *data {
            return Ok(());
        }
        match data {
            Some(bytes) => journal::save(&path, bytes)?,
            None => fs::remove_file(&path)?,
        }
        ensure!(read(&path)? == *data, "Could not verify Silkroad.ico.");
        Ok(())
    }
}

#[test]
fn companion_roundtrip() -> Result<()> {
    for original in [None, Some(b"custom".to_vec())] {
        let root = std::env::temp_dir().join(format!("rr-icons-{}-{}", std::process::id(), original.is_some()));
        fs::create_dir(&root)?;
        if let Some(bytes) = &original {
            fs::write(root.join(NAME), bytes)?;
        }
        let plan = Change::plan(&root, true)?;
        plan.write(&root, false)?;
        assert_eq!(read(&root.join(NAME))?.as_deref(), Some(ICON));
        plan.write(&root, true)?;
        assert_eq!(read(&root.join(NAME))?, original);
        plan.write(&root, false)?;
        Change::plan(&root, false)?.write(&root, false)?;
        assert_eq!(read(&root.join(NAME))?, original);
        fs::write(root.join(NAME), b"changed")?;
        assert!(Change::plan(&root, true).is_err());
        fs::remove_dir_all(root)?;
    }
    Ok(())
}
