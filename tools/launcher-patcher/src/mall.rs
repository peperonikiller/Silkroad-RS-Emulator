//! Change individual connection values, preserving later updates to other rows.
use crate::{journal, profile::Target};
use anyhow::{ensure, Context, Result};
use std::{collections::BTreeMap, fs, path::Path};

pub const FILES: [&str; 4] = [
    "/type.txt",
    "/server_dep/silkroad/textdata/textuisystem_1200.txt",
    "/server_dep/silkroad/textdata/textuisystem_5600.txt",
    "/server_dep/silkroad/textdata/textuisystem_6100.txt",
];
const BACKUP: &str = "RustyRoad-Shop.backup.json";
const KEYS: [&str; 6] = [
    "WebMallAddr",
    "WebMallAddr2",
    "InstantAccessWebMall",
    "InstantAccessWebMall2",
    "MallPreviewProtocol",
    "MallPreviewAddr",
];
type Fields = BTreeMap<String, String>;
pub type Tables = Vec<Vec<u8>>;
fn change(key: String, old: &str, new: String, saved: &mut Fields, restore: Option<&Fields>) -> Result<String> {
    ensure!(
        saved.insert(key.clone(), old.into()).is_none(),
        "Repeated shop setting: {key}"
    );
    let value = match restore {
        Some(source) => source
            .get(&key)
            .context("Missing saved shop entry. Check your shop backup.")?
            .clone(),
        None => new,
    };
    for v in [old, &value] {
        ensure!(
            !v.is_empty() && v.len() <= 2048 && v.bytes().all(|b| b.is_ascii_graphic() && b != b'"'),
            "Unsupported shop setting: {key}"
        );
    }
    Ok(value)
}

fn rewrite(before: &Tables, host: &str, restore: Option<&Fields>) -> Result<(Tables, Fields)> {
    ensure!(before.len() == FILES.len());
    let mut saved = Fields::new();
    let mut out = Vec::new();
    let mut config = String::new();
    for line in std::str::from_utf8(&before[0])?.split_inclusive('\n') {
        let Some((name, rest)) = line.split_once('=') else {
            config.push_str(line);
            continue;
        };
        let name = name.trim();
        if !KEYS.contains(&name) {
            config.push_str(line);
            continue;
        }
        let (prefix, rest) = rest.split_once('"').context("Expected a quoted shop host")?;
        let (value, suffix) = rest.split_once('"').context("Invalid shop host")?;
        let target = match name {
            "MallPreviewProtocol" => "https".to_owned(),
            "MallPreviewAddr" => format!("{host}/community/mall-preview"),
            _ => format!("{host}/community/gameMallGate.asp"),
        };
        let pos = line.find('=').unwrap() + prefix.len() + 2;
        config.push_str(&line[..pos]);
        config.push_str(&change(name.into(), value, target, &mut saved, restore)?);
        config.push('"');
        config.push_str(suffix);
    }
    ensure!(saved.len() == KEYS.len(), "Missing shop settings in type.txt");
    out.push(config.into_bytes());
    for bytes in &before[1..] {
        ensure!(
            bytes.starts_with(&[255, 254]) && bytes.len() % 2 == 0,
            "Unsupported shop text encoding"
        );
        let text = String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect::<Vec<_>>(),
        )?;
        let mut rewritten = String::new();
        for line in text.split_inclusive('\n') {
            let row = line.trim_end_matches(['\r', '\n']);
            let mut cols: Vec<_> = row.split('\t').map(str::to_owned).collect();
            if let Some(id) = cols.get(2).cloned() {
                if id.starts_with("UIIT_STT_SILKMALL_BUY_SILK_")
                    || id.starts_with("UIIT_STT_SILKMALL_COUPON_EXCHANGE_LINK")
                {
                    for (i, v) in cols.iter_mut().enumerate().skip(3) {
                        if v.contains('.') && v.contains('/') {
                            *v = change(format!("{id}:{i}"), v, format!("https://{host}/"), &mut saved, restore)?;
                        }
                    }
                }
            }
            rewritten.push_str(&cols.join("\t"));
            rewritten.push_str(&line[row.len()..]);
        }
        out.push(rewritten.encode_utf16().flat_map(u16::to_le_bytes).collect());
    }
    ensure!(
        saved
            .keys()
            .any(|k| k.starts_with("UIIT_STT_SILKMALL_BUY_SILK_NEW_LINK_01:")),
        "Missing Silk Charge address"
    );
    if let Some(original) = restore {
        ensure!(
            original.keys().eq(saved.keys()),
            "Shop table changed. Check the original backup."
        )
    }
    Ok((out, saved))
}
pub fn prepare(root: &Path, before: &Tables, host: Option<&str>) -> Result<Tables> {
    let path = root.join(BACKUP);
    let saved = if path.try_exists()? {
        ensure!(path.metadata()?.len() < 256 * 1024, "Invalid shop backup");
        Some(serde_json::from_slice::<Fields>(&fs::read(&path)?)?)
    } else {
        None
    };
    if let Some(host) = host {
        Target::parse(host, "443")?;
        let (after, original) = rewrite(before, host, None)?;
        if let Some(saved) = saved {
            rewrite(before, host, Some(&saved))?;
        } else {
            journal::save(&path, &serde_json::to_vec(&original)?)?;
        }
        Ok(after)
    } else if let Some(saved) = saved {
        Ok(rewrite(before, "", Some(&saved))?.0)
    } else {
        // A pre-shop release only backed up the gateway records.
        Ok(before.clone())
    }
}

#[cfg(test)]
pub fn fixture() -> Tables {
    let mut t = vec![KEYS
        .map(|k| format!("{k} = \"old.example/shop\"\r\n"))
        .concat()
        .into_bytes()];
    for id in ["BUY_SILK_LINK_02", "COUPON_EXCHANGE_LINK", "BUY_SILK_NEW_LINK_01"] {
        t.push(
            format!("\u{feff}1\t1\tUIIT_STT_SILKMALL_{id}\thttps://old.example/\t0\tNULL\r\n1\t2\tOTHER\t無\r\n")
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect(),
        );
    }
    t
}
#[test]
fn selective_restore() -> Result<()> {
    let mut original = fixture();
    let (mut changed, backup) = rewrite(&original, "web.example", None)?;
    assert_eq!(backup.len(), 9);
    assert_eq!(
        std::str::from_utf8(&changed[0])?
            .matches("web.example/community/gameMallGate.asp")
            .count(),
        4
    );
    for t in [&mut changed, &mut original] {
        t[0].extend_from_slice(b"Added = \"new\"\r\n")
    }
    assert_eq!(rewrite(&changed, "", Some(&backup))?.0, original);
    changed[1].truncate(11);
    assert!(rewrite(&changed, "site.example", None).is_err());
    Ok(())
}
