use silkroad_protocol::character::CharacterListError;

const MAX_LENGTH: usize = 12;

/// Checks a new character name. Both clients limit names to twelve characters.
///
/// Letters, digits and the underscore are accepted. Anything else could imitate
/// system text or be unreadable for other players. Characters that already have
/// another name keep it, this only applies to new ones.
pub(super) fn check_new_name(name: &str) -> Result<(), CharacterListError> {
    if name.chars().count() > MAX_LENGTH {
        return Err(CharacterListError::NameTooLong);
    }
    if name.is_empty() || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') {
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
        assert!(matches!(check_new_name(name), Err(CharacterListError::InvalidName)), "{name:?}");
    }
    assert!(matches!(check_new_name("QuestRecover1"), Err(CharacterListError::NameTooLong)));
}
