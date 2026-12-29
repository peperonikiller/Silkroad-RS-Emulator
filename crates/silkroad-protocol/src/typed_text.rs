//! Names that a player types into the official 1.696 client.
use skrillax_serde::{ByteSize, Deserialize, SerdeContext, SerializationError, Serialize};

/// A text in the code page of the player's system: 00822E80 calls `WideCharToMultiByte` with
/// code page 0. The server cannot know which one that is, so it only reads ASCII and UTF-8. Every
/// other byte becomes U+FFFD. No name on the server has that letter, so the request gets its usual
/// refusal. As a `String` it could not be read at all, and the client waited for an answer.
///
/// Chat, stall texts and the advertisements of parties and academies come in UTF-8 (005982D0).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, ByteSize)]
pub struct TypedText(String);

impl TypedText {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl PartialEq<str> for TypedText {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for TypedText {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl std::ops::Deref for TypedText {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for TypedText {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

impl From<String> for TypedText {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl From<TypedText> for String {
    fn from(text: TypedText) -> Self {
        text.0
    }
}

impl std::fmt::Display for TypedText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl Deserialize for TypedText {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let mut bytes = vec![0; u16::read_from(reader, ctx)?.into()];
        reader.read_exact(&mut bytes)?;
        Ok(Self(String::from_utf8_lossy(&bytes).into_owned()))
    }
}

/// Reads a request whose texts are [`TypedText`] on the wire and plain strings in the type, so
/// that everybody who builds or uses the request keeps working with strings.
macro_rules! read_typed {
    ($name:ident { $($field:ident: $type:ident),+ }) => {
        const _: () = {
            #[allow(unused_imports)]
            use $crate::typed_text::TypedText;

            impl skrillax_serde::Deserialize for $name {
                fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
                    reader: &mut T,
                    ctx: &skrillax_serde::SerdeContext,
                ) -> Result<Self, skrillax_serde::SerializationError> {
                    $(let $field = <$type as skrillax_serde::Deserialize>::read_from(reader, ctx)?;)+
                    Ok(Self { $($field: $field.into()),+ })
                }
            }
        };
    };
}
pub(crate) use read_typed;

#[cfg(test)]
mod tests {
    use super::*;
    use skrillax_packet::Packet;

    /// `head`, then "Jörg" as Windows-1252 writes it, then `tail`. The whole request is read.
    fn read<T: Deserialize + Packet>(opcode: u16, head: &[u8], tail: &[u8]) -> T {
        assert_eq!(T::ID, opcode);
        let wire = [head, &[4, 0, b'J', 0xF6, b'r', b'g'], tail].concat();
        let mut reader = &wire[..];
        let request = T::read_from(&mut reader, &SerdeContext::default()).unwrap_or_else(|e| panic!("{opcode:04X}: {e}"));
        assert!(reader.is_empty(), "{opcode:04X}");
        request
    }

    const SEEN: &str = "J\u{FFFD}rg";

    #[test]
    fn every_request_with_a_typed_name_is_read_in_any_code_page() {
        use crate::{academy, block_list, character, chat, community, companions, consignment, guild_extras, guild_war};
        use crate::{item_link, local_guild, mail, titles};

        assert_eq!(&*read::<companions::PetRenameRequest>(0x7117, &[1, 0, 0, 0], &[]).name, SEEN);
        assert_eq!(&*read::<local_guild::GuildCreate>(0x70F0, &[1, 0, 0, 0], &[]).name, SEEN);
        assert_eq!(&*read::<local_guild::GuildInvite>(0x70F3, &[], &[]).name, SEEN);
        assert_eq!(&*read::<local_guild::GuildKick>(0x70F4, &[], &[]).name, SEEN);
        assert_eq!(&*read::<guild_extras::TitleRequest>(0x7256, &[1, 0, 0, 0], &[]).title, SEEN);
        assert_eq!(&*read::<community::AddFriend>(0x7302, &[], &[]).name, SEEN);
        assert_eq!(&*read::<block_list::BlockRequest>(0x730D, &[1, 0], &[]).name, SEEN);
        assert_eq!(&*read::<academy::AcademyBan>(0x7473, &[], &[]).name, SEEN);
        assert_eq!(&*read::<academy::AcademyForceGraduate>(0x7476, &[], &[]).name, SEEN);
        assert_eq!(&*read::<character::CharacterJoinRequest>(0x7001, &[], &[]).character_name, SEEN);
        assert_eq!(&*read::<item_link::ItemLinkCreate>(0x7505, &[17, 0, 0, 0], &[]).name, SEEN);
        let search = read::<consignment::ConsignmentSearch>(0x750C, &[1, 0, 0, 0, 0, 0, 0], &[]);
        assert_eq!(&*search.text, SEEN);

        let terms = bytes_of(&guild_war::WarTerms { kind: 0, period: 1, victory: 1, gold: 0 });
        assert_eq!(&*read::<guild_war::WarRequest>(0x7110, &[], &terms).guild, SEEN);

        for (action, tail) in [(3, &[][..]), (4, &[]), (5, &[]), (0x10, &[1])] {
            use character::CharacterListRequestAction::*;
            let request = read::<character::CharacterListRequest>(0x7007, &[action], tail);
            let (Delete { character_name } | CheckName { character_name } | Restore { character_name }
                | AssignJob { character_name, .. }) = request.action else { panic!("{action}") };
            assert_eq!(character_name, SEEN);
        }

        // A private line: the recipient is a typed name, the text is UTF-8.
        let line = read::<chat::ChatMessage>(0x7025, &[2, 1, 0, 0], &[2, 0, 0xC3, 0xB6]);
        assert_eq!((line.recipient.as_deref(), &*line.message), (Some(SEEN), "\u{F6}"));
        let links = read::<item_link::ItemLinkAnnounce>(0x7504, &[2], &[0]);
        assert_eq!(links.recipient.as_deref(), Some(SEEN));
        let titles::TitleRequest::Link { recipient, .. } = read(0x7602, &[2, 2], &[0]) else { panic!() };
        assert_eq!(recipient.as_deref(), Some(SEEN));

        let letter = read::<mail::MailRequest>(0x70DE, &[3, 0, 0, 0, 0, 0, 1], &[]);
        let mail::Command::Send { recipients, .. } = letter.command else { panic!() };
        assert_eq!(&*recipients[0], SEEN);
    }

    fn bytes_of(value: &impl Serialize) -> Vec<u8> {
        let mut out = bytes::BytesMut::new();
        value.write_to(&mut out, &SerdeContext::default()).unwrap();
        out.to_vec()
    }

    #[test]
    fn a_name_that_stops_in_the_middle_is_no_request() {
        assert!(TypedText::read_from(&mut &[4, 0, b'J', 0xF6][..], &SerdeContext::default()).is_err());
    }
}
