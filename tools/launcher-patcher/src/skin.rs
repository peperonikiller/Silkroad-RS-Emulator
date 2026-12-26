//! Only replace the launcher's own bitmaps and link table. No game textures.
use crate::{journal, profile::Target};
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path};

pub type Theme = Vec<Vec<u8>>;
const BACKUP: &str = "RustyRoad-Theme.backup";
const HEADER: &[u8] = b"RR-SKIN-1\0";
pub const FILES: &[(&str, &[u8])] = &[
    ("/launcher/reflinkurl.txt", &[]),
    ("/launcher/bg_1.dat", include_bytes!("../skin/bg.bmp")),
    ("/launcher/bg_2.dat", include_bytes!("../skin/bg.bmp")),
    ("/launcher/bg_3.dat", include_bytes!("../skin/bg.bmp")),
    ("/launcher_europe/bg_4.dat", include_bytes!("../skin/bg.bmp")),
    ("/launcher_europe/bg_5.dat", include_bytes!("../skin/bg.bmp")),
    ("/launcher/bg_division_1.dat", include_bytes!("../skin/bg_division.bmp")),
    ("/launcher/bg_division_2.dat", include_bytes!("../skin/bg_division.bmp")),
    ("/launcher/bg_division_3.dat", include_bytes!("../skin/bg_division.bmp")),
    (
        "/launcher_europe/bg_division_4.dat",
        include_bytes!("../skin/bg_division.bmp"),
    ),
    (
        "/launcher_europe/bg_division_5.dat",
        include_bytes!("../skin/bg_division.bmp"),
    ),
    ("/launcher/homepage_1.dat", include_bytes!("../skin/homepage.bmp")),
    ("/launcher/homepage_2.dat", include_bytes!("../skin/homepage.bmp")),
    ("/launcher/homepage_3.dat", include_bytes!("../skin/homepage.bmp")),
    (
        "/launcher_europe/homepage_4.dat",
        include_bytes!("../skin/homepage.bmp"),
    ),
    (
        "/launcher_europe/homepage_5.dat",
        include_bytes!("../skin/homepage.bmp"),
    ),
    ("/launcher/start.dat", include_bytes!("../skin/start.bmp")),
    ("/launcher/option.dat", include_bytes!("../skin/option.bmp")),
    ("/launcher/guide.dat", include_bytes!("../skin/guide.bmp")),
    ("/launcher/movie.dat", include_bytes!("../skin/movie.bmp")),
    ("/launcher/exit.dat", include_bytes!("../skin/exit.bmp")),
    ("/launcher/patch.dat", include_bytes!("../skin/patch.bmp")),
    ("/launcher/gauge.dat", include_bytes!("../skin/gauge.bmp")),
    ("/launcher/gauge_back.dat", include_bytes!("../skin/gauge_back.bmp")),
    (
        "/launcher/window_option.dat",
        include_bytes!("../skin/window_option.bmp"),
    ),
    (
        "/launcher/window_update.dat",
        include_bytes!("../skin/window_update.bmp"),
    ),
    ("/launcher/update_focus.dat", include_bytes!("../skin/update_focus.bmp")),
    (
        "/launcher/update_select.dat",
        include_bytes!("../skin/update_select.bmp"),
    ),
    (
        "/launcher/sf_language_button.dat",
        include_bytes!("../skin/sf_language_button.bmp"),
    ),
    (
        "/launcher/sf_language_big_img04.dat",
        include_bytes!("../skin/sf_language_big_img04.bmp"),
    ),
    (
        "/launcher/sf_language_big_img06.dat",
        include_bytes!("../skin/sf_language_big_img06.bmp"),
    ),
    (
        "/launcher/sf_language_big_img07.dat",
        include_bytes!("../skin/sf_language_big_img07.bmp"),
    ),
    (
        "/launcher/sf_language_big_img10.dat",
        include_bytes!("../skin/sf_language_big_img10.bmp"),
    ),
    (
        "/launcher/sf_language_big_img11.dat",
        include_bytes!("../skin/sf_language_big_img11.bmp"),
    ),
];

pub fn check(index: usize, bytes: &[u8]) -> Result<()> {
    let (name, art) = FILES[index];
    if index == 0 {
        ensure!(
            !bytes.is_empty() && bytes.len() <= 8192 && !bytes.contains(&0),
            "Unexpected launcher links."
        );
    } else {
        ensure!(
            bytes.starts_with(b"BM") && bytes.len() >= 54 && bytes.len() <= 400000 && bytes[18..30] == art[18..30],
            "Unexpected launcher image {name}."
        );
    }
    Ok(())
}

fn backup(data: &Theme) -> Vec<u8> {
    let mut blob = HEADER.to_vec();
    for bytes in data {
        blob.extend((bytes.len() as u32).to_le_bytes());
        blob.extend(bytes);
    }
    blob.extend(Sha256::digest(&blob));
    blob
}
fn read_backup(data: &[u8]) -> Result<Theme> {
    ensure!(
        data.len() >= HEADER.len() + 32 && data.starts_with(HEADER),
        "Unknown theme backup."
    );
    let (payload, hash) = data.split_at(data.len() - 32);
    ensure!(
        Sha256::digest(payload)[..] == *hash,
        "Launcher theme backup is damaged."
    );
    let mut input = &payload[HEADER.len()..];
    let mut records = Vec::new();
    for index in 0..FILES.len() {
        let mut len = [0; 4];
        input.read_exact(&mut len)?;
        let n = u32::from_le_bytes(len) as usize;
        let bytes = input.get(..n).context("Incomplete launcher backup")?;
        check(index, bytes)?;
        records.push(bytes.to_vec());
        input = &input[n..];
    }
    ensure!(input.is_empty(), "Unexpected theme backup contents.");
    Ok(records)
}

pub fn render(host: &str) -> Result<Theme> {
    let host = Target::parse(host, "443")?.host;
    let mut links = String::from("//////LINK URL PATH\r\n");
    for (i, suffix) in ["", "#forum/news", "#forum/help", "#downloads", "#downloads"]
        .iter()
        .enumerate()
    {
        links.push_str(&format!("{{ {}, \"https://{host}/{suffix}\" }},\r\n", i + 1));
    }
    let mut out = vec![links.into_bytes()];
    out.extend(FILES.iter().skip(1).map(|(_, art)| art.to_vec()));
    Ok(out)
}

pub fn prepare(root: &Path, before: &Theme, host: Option<&str>) -> Result<Theme> {
    let path = root.join(BACKUP);
    if path.try_exists()? {
        ensure!(path.metadata()?.len() <= 5 * 1024 * 1024, "Oversized launcher backup.");
        let saved = read_backup(&fs::read(&path)?)?;
        for (i, (current, original)) in before.iter().zip(&saved).enumerate().skip(1) {
            ensure!(
                current == original || current == FILES[i].1,
                "{} was changed outside the patcher. Check your launcher files.",
                FILES[i].0
            );
        }
        return host.map_or(Ok(saved), render);
    }
    if let Some(host) = host {
        let after = render(host)?;
        journal::save(&path, &backup(before))?;
        Ok(after)
    } else {
        // Earlier versions never changed the theme.
        Ok(before.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn theme_integrity_and_routes() {
        let mut t = render("example.org").unwrap();
        let links = std::str::from_utf8(&t[0]).unwrap();
        assert_eq!(links.matches("https://example.org/").count(), 5);
        assert!(links.contains("#forum/help") && links.contains("#forum/news"));
        assert_eq!(links.matches("#downloads").count(), 2);
        assert!(render("example.org/path").is_err());
        let mut stored = backup(&t);
        assert_eq!(read_backup(&stored).unwrap(), t);
        stored[33] ^= 1;
        assert!(read_backup(&stored).is_err());
        t[1][18] ^= 1;
        assert!(read_backup(&backup(&t)).is_err());
    }
}
