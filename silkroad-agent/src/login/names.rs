use silkroad_protocol::character::CharacterListError;

const MAX_LENGTH: usize = 12;
use pk2_sync::sync::readonly::Pk2;
use std::collections::HashSet;
use std::io::{Read, Seek};
use std::sync::OnceLock;

static FILTER: OnceLock<NameFilter> = OnceLock::new();

#[derive(Default)]
struct NameFilter {
    exact: HashSet<String>,
    contains: HashSet<String>,
}

fn compact(s: &str) -> String {
    s.bytes()
        .filter(|&b| b != b'_')
        .map(|b| match b.to_ascii_lowercase() {
            b'0' => 'o',
            b'1' => 'i',
            b'3' => 'e',
            b'4' => 'a',
            b'5' => 's',
            b'7' => 't',
            b'8' => 'b',
            c => c as char,
        })
        .collect()
}

impl NameFilter {
    fn parse(bytes: &[u8]) -> Option<Self> {
        let body = bytes.strip_prefix(&[255, 254])?;
        let words = body
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect::<Vec<_>>();
        let table = String::from_utf16(&words).ok()?;
        let mut out = Self::default();
        for row in table.lines() {
            // International Latin table in Media 1.696. Each locale has six columns.
            let mut fields = row.split('\t').skip(24);
            let Some(word) = fields.next() else { continue };
            let Some(mode @ ("1" | "2")) = fields.next() else {
                continue;
            };
            if word.len() > MAX_LENGTH
                || word.len() < 2
                || !word.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                continue;
            }
            let term = compact(word);
            // Short fragments such as "ass" must not exclude Assassin or Classic.
            if mode == "2" && term.len() >= 4 {
                out.contains.insert(term);
            } else if term.len() >= 2 {
                out.exact.insert(term);
            }
        }
        (!out.exact.is_empty()).then_some(out)
    }

    fn rejects(&self, name: &str) -> bool {
        let plain = compact(name);
        let trimmed = compact(name.trim_matches(|c: char| c.is_ascii_digit() || c == '_'));
        for key in [&plain, &trimmed] {
            if key.starts_with("gm")
                || [
                    "admin",
                    "gamemaster",
                    "moderator",
                    "rustyroad",
                    "joymax",
                    "silkroad",
                    "fuck",
                    "shit",
                    "bitch",
                    "cunt",
                    "nigger",
                    "faggot",
                ]
                .iter()
                .any(|word| key.contains(word))
                || self.exact.contains(key)
                || self.contains.iter().any(|word| key.contains(word))
            {
                return true;
            }
        }
        name.split('_').any(|part| self.exact.contains(&compact(part)))
    }
}

fn read(media: &Pk2<impl Read + Seek>) -> Option<NameFilter> {
    let mut bytes = Vec::new();
    media
        .open_file("/server_dep/silkroad/textdata/abusefilter.txt")
        .ok()?
        .take(8 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    NameFilter::parse(&bytes)
}

pub(crate) fn load(media: &Pk2<impl Read + Seek>) {
    if let Some(filter) = read(media) {
        tracing::info!(
            exact = filter.exact.len(),
            fragments = filter.contains.len(),
            "Character name rules loaded"
        );
        let _ = FILTER.set(filter);
    } else {
        tracing::warn!("Missing or unreadable abusefilter.txt. Using built-in character name rules");
    }
}

#[test]
fn rejects_impersonation_and_obfuscation_without_short_substring_matches() {
    let mut filter = NameFilter::default();
    filter.exact.insert("ass".to_owned());
    for bad in [
        "x_FuCk_9",
        "G_M_User",
        "4dm1n",
        "Sh1t",
        "Ass99",
        "Ass_123",
        "GameMaster",
    ] {
        assert!(filter.rejects(bad), "{bad}");
    }
    for good in ["Assassin", "Classic", "GuildTest", "Lin", "Dragon1", "x"] {
        assert!(!filter.rejects(good), "{good}");
    }
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn official_latin_name_rules() {
    let path = std::env::var("SILKROAD_MEDIA_PK2").unwrap();
    let media = Pk2::open_readonly(path, crate::world::BLOWFISH_KEY).unwrap();
    let filter = read(&media).unwrap();
    assert!(filter.exact.len() > 500);
    for name in ["Assassin", "Classic", "GuildTest", "Lin", "Dragon1", "x"] {
        assert!(!filter.rejects(name), "{name}");
    }
    assert!(filter.exact.contains("ass"));
}

/// Checks a new character name. Both clients limit names to twelve characters.
///
/// Letters, digits and the underscore are accepted. Anything else could imitate
/// system text or be unreadable for other players. Characters that already have
/// another name keep it, this only applies to new ones.
pub(crate) fn check_new_name(name: &str) -> Result<(), CharacterListError> {
    if name.chars().count() > MAX_LENGTH {
        return Err(CharacterListError::NameTooLong);
    }
    if name.is_empty() || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') {
        return Err(CharacterListError::InvalidName);
    }
    let default = NameFilter::default();
    if FILTER.get().unwrap_or(&default).rejects(name) {
        return Err(CharacterListError::InvalidName);
    }
    Ok(())
}

#[test]
fn only_readable_names_of_the_client_length_are_accepted() {
    for name in ["GuildTest", "QuestRecover", "Lin", "x", "a_1"] {
        assert!(check_new_name(name).is_ok(), "{name}");
    }
    for name in ["", " ", "Guild Test", "[GM]Lin", "Lin\n", "L\u{0456}n", "a'b"] {
        assert!(
            matches!(check_new_name(name), Err(CharacterListError::InvalidName)),
            "{name:?}"
        );
    }
    assert!(matches!(
        check_new_name("QuestRecover1"),
        Err(CharacterListError::NameTooLong)
    ));
}
