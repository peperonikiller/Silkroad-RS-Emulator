//! Keep the report destination, controls and translated text together. No game
//! files are redistributed. Changing server or restoring only touches our rows.
use crate::{journal, profile::Target};
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

const URL: &str = "https://bit.ly/Silkroad_FB_ins";
const OFFSET: usize = 17190900;
// The Global client prepends this shared UTF-16 scheme before asking
// Windows to open a web link. An empty prefix leaves the URL unchanged.
const PREFIX: usize = 0x1065034;
const EDGE: &str = "microsoft-edge:";
const HASH: &str = "52118aaf075877851483d400b6b2905943e47b97b971d85b6cf59c3032c32d34";
const SAVE: &str = "RustyRoad-Report.original.json";
pub const ICONS: [&str; 2] = ["/icon/etc/facebook_1.ddj", "/icon/etc/facebook_2.ddj"];
pub type Icons = Vec<Vec<u8>>;

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

pub fn address(host: &str) -> Result<String> {
    Target::parse(host, "443")?;
    let url = format!("https://{host}/b");
    ensure!(
        url.len() <= URL.len(),
        "Report link needs a website host of at most 20 ASCII characters. Use a short website alias."
    );
    Ok(url)
}

pub struct Game {
    before: Vec<u8>,
    after: Vec<u8>,
}
impl Game {
    pub fn plan(root: &Path, host: Option<&str>) -> Result<Self> {
        let path = root.join("sro_client.exe");
        ensure!(
            path.metadata()?.len() == 20665840,
            "Unsupported game version. Expected the Global 1.696 game executable."
        );
        let before = fs::read(path)?;
        let mut after = before.clone();
        let secure = crate::shop_tls::configure(&mut after, false)?;
        let edge = wide(EDGE);
        let prefix = PREFIX..PREFIX + edge.len();
        let forced = before[prefix.clone()] == edge;
        ensure!(
            forced || before[prefix.clone()].iter().all(|&byte| byte == 0),
            "Unexpected browser preference in the game executable."
        );
        after[prefix.clone()].copy_from_slice(&edge);
        let slot = OFFSET..OFFSET + URL.len() * 2;
        after[slot.clone()].copy_from_slice(&wide(URL));
        ensure!(
            format!("{:x}", Sha256::digest(&after)) == HASH,
            "Unrecognized game executable. No changes made."
        );
        if after[slot.clone()] != before[slot.clone()] {
            let units: Vec<_> = before[slot.clone()]
                .chunks_exact(2)
                .map(|u| u16::from_le_bytes([u[0], u[1]]))
                .collect();
            let old = String::from_utf16(&units)?;
            let site = old
                .trim_end_matches('\0')
                .strip_prefix("https://")
                .and_then(|s| s.strip_suffix("/b"))
                .context("Unexpected report URL")?;
            address(site)?;
        } else {
            ensure!(forced && !secure, "Unexpected browser edit in the game executable.");
        }
        if let Some(host) = host {
            crate::shop_tls::configure(&mut after, true)?;
            after[prefix].fill(0);
            let mut link = wide(&address(host)?);
            link.resize(slot.len(), 0);
            after[slot].copy_from_slice(&link);
        }
        Ok(Self { before, after })
    }

    pub fn write(&self, root: &Path, undo: bool) -> Result<()> {
        if self.before == self.after {
            return Ok(());
        }
        let (src, dst) = if undo {
            (&self.after, &self.before)
        } else {
            (&self.before, &self.after)
        };
        let path = root.join("sro_client.exe");
        ensure!(
            fs::read(&path)? == *src,
            "Game changed during update. Close the client first."
        );
        journal::save(&path, dst).context("Close sro_client.exe before updating the report link")?;
        Ok(())
    }
}

const KEYS: [&str; 2] = ["UIIT_STT_FACEBOOK_EVENT", "UIIT_STT_FACEBOOK_OPEN"];
const LABELS: [&str; 6] = [
    "버그 신고",
    "Report a bug",
    "Hata bildir",
    "Informar de un error",
    "الإبلاغ عن خطأ",
    "Fehler melden",
];
const COLS: [usize; 6] = [3, 9, 13, 14, 15, 16];
type Text = Vec<Vec<String>>;
fn text(bytes: &[u8], restore: Option<&Text>) -> Result<(Vec<u8>, Text)> {
    ensure!(bytes.starts_with(&[255, 254]) && bytes.len() % 2 == 0);
    let input = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|u| u16::from_le_bytes([u[0], u[1]]))
            .collect::<Vec<_>>(),
    )?;
    let mut saved = vec![vec![], vec![]];
    let mut result = String::new();
    for line in input.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let mut fields: Vec<_> = body.split('\t').collect();
        if let Some(index) = KEYS.iter().position(|k| fields.get(2) == Some(k)) {
            ensure!(fields.len() >= 17 && saved[index].is_empty());
            for (j, col) in COLS.into_iter().enumerate() {
                saved[index].push(fields[col].to_owned());
                let value = match restore {
                    Some(rows) => rows
                        .get(index)
                        .and_then(|v| v.get(j))
                        .context("Invalid report text backup")?
                        .as_str(),
                    None => LABELS[j],
                };
                ensure!(value.len() < 512 && !value.contains(['\t', '\r', '\n', '\0']));
                fields[col] = value;
            }
        }
        result.push_str(&fields.join("\t"));
        result.push_str(&line[body.len()..]);
    }
    ensure!(saved.iter().all(|v| v.len() == 6), "Report tooltip entries missing");
    Ok((wide(&result), saved))
}

pub fn media(root: &Path, icons: &Icons, table: &mut Vec<u8>, apply: bool) -> Result<Icons> {
    let path = root.join(SAVE);
    if !apply && !path.exists() {
        return Ok(icons.clone());
    }
    let (labels, old): (Text, Icons) = if path.try_exists()? {
        ensure!(path.metadata()?.len() < 120000);
        serde_json::from_slice(&fs::read(&path)?)?
    } else {
        let (_, labels) = text(table, None)?;
        (labels, icons.clone())
    };
    ensure!(old.len() == 2);
    let art: Icons = old
        .iter()
        .enumerate()
        .map(|(i, b)| paint(b, i == 1))
        .collect::<Result<_>>()?;
    ensure!(
        icons == &old || icons == &art,
        "The game updated its toolbar. Verify the report backup before continuing."
    );
    let (next, _) = text(table, if apply { None } else { Some(&labels) })?;
    if !path.exists() {
        journal::save(&path, &serde_json::to_vec(&(&labels, &old))?)?;
    }
    *table = next;
    Ok(if apply { art } else { old })
}

// 40 px BGRA, a gilded insect in a white dialogue bubble. Supersample
// the line work so the same silhouette reads in both toolbar states.
fn paint(base: &[u8], hover: bool) -> Result<Vec<u8>> {
    ensure!(
        base.len() == 6548
            && base.starts_with(b"JMXVDDJ 1000")
            && &base[32..40] == [40, 0, 0, 0, 40, 0, 0, 0]
            && base[108] == 32
    );
    let mut bytes = base.to_vec();
    for (i, pixel) in bytes[148..].chunks_exact_mut(4).enumerate() {
        let mut total = [0u32; 4];
        for n in 0..16 {
            let x = (i % 40) as f32 + (n % 4) as f32 / 4. + 0.125 - 20.;
            let y = (i / 40) as f32 + (n / 4) as f32 / 4. + 0.125 - 20.;
            let a = x.abs();
            let r = (((a - 12.).max(0.)).powi(2) + ((y.abs() - 12.).max(0.)).powi(2)).sqrt();
            let gold = if hover { [255, 222, 128] } else { [241, 177, 61] };
            let mut rgb = if r > 5.1 {
                gold
            } else if r > 4. {
                [69, 42, 14]
            } else if hover {
                [54, 34, 9]
            } else {
                [15, 12, 8]
            };
            if r > 6.8 {
                continue;
            }
            let dy = y + 0.5;
            let body = a * a / 24. + (dy - 2.).powi(2) / 30.;
            let leg = (dy - 1.5).abs() < 0.85 || ((dy - 1.5).abs() - (2.7 + (a - 4.) * 0.65)).abs() < 0.85;
            if (a < 8.8 && leg && a > 3.)
                || (dy < -4. && dy > -8. && (a + dy + 3.).abs() < 0.85)
                || a * a + (dy + 3.8).powi(2) < 10.
            {
                rgb = gold
            }
            if body < 1. {
                rgb = if a < 0.8 && dy > 0. {
                    [29, 20, 8]
                } else {
                    [255, 250, 222]
                }
            }
            let frame = ((a - 8.).max(0.).powi(2) + ((y + 1.).abs() - 6.).max(0.).powi(2)).sqrt();
            if (frame > 4. && frame < 5.25 && !(y > 8. && x > -8. && x < -2.))
                || (y >= 9. && y < 13.75 && (x + 8.).abs() < 1.)
                || (y > 9. && y < 14. && (x + y - 6.).abs() < 1.)
            {
                rgb = gold
            }
            for j in 0..3 {
                total[j] += rgb[2 - j]
            }
            total[3] += 1;
        }
        for j in 0..3 {
            pixel[j] = (total[j] / total[3].max(1)) as u8
        }
        pixel[3] = (total[3] * 255 / 16) as u8;
    }
    Ok(bytes)
}

#[test]
fn link_fits_without_truncation() {
    assert_eq!(address(crate::profile::PUBLIC).unwrap().len(), URL.len());
    assert!(address("very-long-server-name.example").is_err());
    assert!(address("host.com/path").is_err());
}
