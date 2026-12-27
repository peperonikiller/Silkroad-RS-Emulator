//! Official launcher A100. Validated release chain, oldest first when installing.
use crate::config::PatchConfig;
use silkroad_gateway_protocol::PatchFile;
use std::io::Read;
use std::{collections::HashSet, fs, path::Path};
use tracing::warn;

pub(crate) enum PatchInformation {
    UpToDate,
    RequiresUpdate {
        files: Vec<PatchFile>,
        target_version: u32,
        origin: String,
        host: String,
    },
    Outdated,
}

struct Release {
    version: u32,
    files: Vec<PatchFile>,
}

pub(crate) struct Patcher(Option<(PatchConfig, Vec<Release>)>);

fn valid_path(path: &str) -> bool {
    let mut parts = path.split('/');
    let archive = parts.next().unwrap_or_default();
    matches!(
        archive,
        "media.pk2" | "data.pk2" | "map.pk2" | "particles.pk2" | "music.pk2"
    ) && path.len() <= 180
        && path.contains('/')
        && parts.all(|p| {
            !p.is_empty()
                && !p.starts_with('.')
                && !p.ends_with('.')
                && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        })
        && !matches!(
            path.rsplit('.').next().unwrap().to_ascii_lowercase().as_str(),
            "exe" | "com" | "dll" | "ps1" | "bat" | "cmd" | "js" | "vbs" | "msi" | "hta" | "lnk"
        )
}

fn release(config: &PatchConfig) -> Option<Vec<Release>> {
    let base = reqwest::Url::parse(&config.remote_url).ok()?;
    if base.scheme() != "https"
        || base.host_str().is_none()
        || !base.username().is_empty()
        || base.password().is_some()
        || base.port().is_some()
        || base.query().is_some()
        || base.fragment().is_some()
        || base.path() != "/community/patch"
        || base.as_str() != config.remote_url
    {
        return None;
    }
    // A large cumulative list can disconnect the official launcher. An optional
    // first line "base N" declares a delta. Validate every hop before serving any.
    let mut chain = Vec::new();
    let mut version = config.expected_client_version;
    loop {
        if chain.len() >= 8 {
            return None;
        }
        let dir = Path::new(&config.dir).join(version.to_string());
        let index = fs::read_to_string(dir.join("index.txt")).ok()?;
        let mut lines = index.lines().peekable();
        let previous = if let Some(raw) = lines.peek()?.strip_prefix("base ") {
            let number = raw.parse::<u32>().ok()?;
            if !(config.minimum_client_version..version).contains(&number) {
                return None;
            }
            lines.next();
            Some(number)
        } else {
            None
        };
        let files = read_files(&dir, lines)?;
        chain.push(Release { version, files });
        match previous {
            Some(n) if n > config.minimum_client_version => version = n,
            _ => break,
        }
    }
    chain.reverse();
    Some(chain)
}

fn read_files<'a>(dir: &Path, lines: impl Iterator<Item = &'a str>) -> Option<Vec<PatchFile>> {
    let mut unique = HashSet::new();
    let mut files = Vec::new();
    for (i, line) in lines.enumerate() {
        let (size, path) = line.split_once(' ')?;
        let size: u32 = size.parse().ok()?;
        if i >= 512
            || !(19..=70_000_000).contains(&size)
            || !valid_path(path)
            || !unique.insert(path.to_ascii_lowercase())
            || fs::metadata(dir.join(path)).ok()?.len() != size as u64
        {
            return None;
        }
        // Both lengths must agree before the launcher allocates the output buffer.
        let mut header = [0u8; 18];
        fs::File::open(dir.join(path)).ok()?.read_exact(&mut header).ok()?;
        let len = u32::from_le_bytes(header[..4].try_into().ok()?);
        if !(1..=64 * 1024 * 1024).contains(&len) || header[4] != 0 || header[10..18] != (len as u64).to_le_bytes() {
            return None;
        }
        let (folder, name) = path.rsplit_once('/')?;
        // 1.696 CDNDownloadMgr indexes open containers by their logical
        // stem (media), not their physical filename (Media.pk2).
        let (archive, subdir) = folder.split_once('/').unwrap_or((folder, ""));
        let stem = archive.strip_suffix(".pk2")?;
        let logical = if subdir.is_empty() {
            stem.into()
        } else {
            format!("{stem}/{subdir}")
        };
        files.push(PatchFile::new(
            i as u32 + 1,
            name.into(),
            logical.replace('/', "\\"),
            size,
            true,
        ));
    }
    (!files.is_empty()).then_some(files)
}

impl Patcher {
    pub(crate) fn new(config: PatchConfig) -> Self {
        let files = release(&config).unwrap_or_default();
        if files.is_empty() {
            warn!("No valid launcher release. Only matching versions will be accepted.");
        }
        Self(Some((config, files)))
    }
    pub(crate) fn allow_all() -> Self {
        Self(None)
    }

    pub(crate) fn for_peer(&self, peer: std::net::IpAddr, module: &str, version: u32) -> PatchInformation {
        if self.0.as_ref().is_some_and(|(cfg, _)| cfg.loopback_only) && !peer.to_canonical().is_loopback() {
            return PatchInformation::UpToDate;
        }
        self.get_patch_information(module, version)
    }

    pub fn get_patch_information(&self, module: &str, version: u32) -> PatchInformation {
        let Some((config, files)) = &self.0 else {
            return PatchInformation::UpToDate;
        };
        let current = config.expected_client_version;
        if version == current {
            return PatchInformation::UpToDate;
        }
        if module == "SR_Client" && (config.minimum_client_version..current).contains(&version) {
            if let Some(next) = files.iter().find(|step| step.version > version) {
                return PatchInformation::RequiresUpdate {
                    files: next.files.clone(),
                    target_version: next.version,
                    origin: config.remote_url[8..].split('/').next().unwrap().into(),
                    host: format!("{}/{}", config.remote_url, next.version),
                };
            }
        }
        PatchInformation::Outdated
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_updates_require_a_complete_versioned_release() {
        let dir = std::env::temp_dir().join(format!("native-patch-{}", std::process::id()));
        let root = dir.join("697");
        fs::create_dir_all(root.join("media.pk2/ui")).unwrap();
        let mut cfg = PatchConfig {
            remote_url: "https://example.org/community/patch".into(),
            dir: dir.to_str().unwrap().into(),
            expected_client_version: 697,
            minimum_client_version: 695,
            loopback_only: true,
        };
        fs::write(root.join("index.txt"), "21 media.pk2/ui/news.txt\n").unwrap();
        assert!(release(&cfg).is_none());
        let mut payload = [0u8; 21];
        payload[0] = 1;
        payload[10] = 1;
        fs::write(root.join("media.pk2/ui/news.txt"), payload).unwrap();
        let patcher = Patcher::new(cfg.clone());
        let PatchInformation::RequiresUpdate { files, host, .. } = patcher.get_patch_information("SR_Client", 696)
        else {
            panic!()
        };
        assert!(matches!(
            patcher.for_peer("192.0.2.1".parse().unwrap(), "SR_Client", 696),
            PatchInformation::UpToDate
        ));
        assert!(matches!(
            patcher.for_peer("127.0.0.1".parse().unwrap(), "SR_Client", 696),
            PatchInformation::RequiresUpdate { .. }
        ));
        assert_eq!(host, "https://example.org/community/patch/697");
        assert_eq!(files[0].file_path, r"media\ui");
        assert_eq!(files[0].filename, "news.txt");
        assert!(files[0].in_pk2);
        assert!(matches!(
            patcher.get_patch_information("SR_Client", 697),
            PatchInformation::UpToDate
        ));
        for (module, v) in [("other", 696), ("SR_Client", 694), ("SR_Client", 698)] {
            assert!(matches!(
                patcher.get_patch_information(module, v),
                PatchInformation::Outdated
            ));
        }
        // The client checks again after each installed update.
        let next = dir.join("698");
        fs::create_dir_all(next.join("media.pk2/ui")).unwrap();
        fs::write(next.join("media.pk2/ui/gate.txt"), payload).unwrap();
        cfg.expected_client_version = 698;
        let manifest = next.join("index.txt");
        for base in ["694", "698", "699", "oops"] {
            fs::write(&manifest, format!("base {base}\n21 media.pk2/ui/gate.txt\n")).unwrap();
            assert!(release(&cfg).is_none());
        }
        fs::write(&manifest, "base 697\n21 media.pk2/ui/gate.txt\n").unwrap();
        let steps = Patcher::new(cfg.clone());
        for (from, to, name) in [(695, 697, "news.txt"), (696, 697, "news.txt"), (697, 698, "gate.txt")] {
            let PatchInformation::RequiresUpdate {
                target_version,
                files,
                host,
                ..
            } = steps.get_patch_information("SR_Client", from)
            else {
                panic!("missing step for {from}");
            };
            assert_eq!(target_version, to);
            assert_eq!(host, format!("https://example.org/community/patch/{to}"));
            assert_eq!(files.len(), 1);
            assert_eq!(files[0].filename, name);
        }
        assert!(matches!(
            steps.get_patch_information("SR_Client", 698),
            PatchInformation::UpToDate
        ));
        fs::remove_file(root.join("index.txt")).unwrap();
        assert!(release(&cfg).is_none());
        fs::write(root.join("index.txt"), "21 media.pk2/ui/news.txt\n").unwrap();
        cfg.remote_url = "http://example.org/community/patch".into();
        assert!(release(&cfg).is_none());
        for path in [
            "media.pk2/../x",
            "test/x",
            "media.pk2/x.EXE",
            "media.pk2/C:x",
            "media.pk2//foo",
        ] {
            assert!(!valid_path(path));
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
