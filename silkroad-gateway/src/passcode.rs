use blowfish::cipher::{Block, BlockDecrypt, KeyInit};
use blowfish::BlowfishLE;
use once_cell::sync::Lazy;

static INSTANCE: Lazy<PasscodeDecoder> = Lazy::new(PasscodeDecoder::default);

type BlockLE = Block<BlowfishLE>;

/// Decode/Decrypt the password input received by a server from a client when they are logging in. This is a
/// convenience wrapper around [BlowfishCompat] which automatically uses the correct key. One can use the instance
/// provided through [get()][PasscodeDecoder::get()] as there's no state to be kept. Use [decode_passcode][Self::decode_passcode()]
/// to decrypt passcodes.
///
/// ```
/// # use silkroad_security::passcode::PasscodeDecoder;
/// let input = [113, 42, 1, 64, 127, 104, 60, 94];
/// let decoder = PasscodeDecoder::get();
/// let decoded = decoder.decode_passcode(4, &input);
/// assert_eq!(decoded.as_deref(), Some("1234"));
/// ```
pub struct PasscodeDecoder {
    blowfish: BlowfishLE,
}

impl PasscodeDecoder {
    /// Decodes/Decrypts a passed in passcode.
    ///
    /// Decrypts a given passcode, which is always one block, and returns it as a string.
    /// Returns a string that is `passcode_length` characters long containing the passcode.
    ///
    /// Returns `None` if the length does not fit in the block or the input could not be decoded into a string. The
    /// latter can happen if the input was not an encrypted block, it was altered, or encrypted using a different key.
    pub fn decode_passcode(&self, passcode_length: u16, encrypted: &[u8; 8]) -> Option<String> {
        let mut data = *encrypted;
        self.blowfish.decrypt_block(BlockLE::from_mut_slice(&mut data));
        let passcode = data.get(..usize::from(passcode_length))?;
        String::from_utf8(passcode.to_vec()).ok()
    }

    /// Returns a globally shared instance.
    pub fn get() -> &'static Self {
        &INSTANCE
    }
}

impl Default for PasscodeDecoder {
    fn default() -> Self {
        let blowfish_key: [u8; 8] = [0x0f, 0x07, 0x3d, 0x20, 0x56, 0x62, 0xc9, 0xeb];
        let blowfish = BlowfishLE::new_from_slice(&blowfish_key).expect("Could not create blowfish key");
        PasscodeDecoder { blowfish }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENCRYPTED: [u8; 8] = [113, 42, 1, 64, 127, 104, 60, 94];

    #[test]
    fn decodes_a_passcode() {
        let decoded = PasscodeDecoder::get().decode_passcode(4, &ENCRYPTED);
        assert_eq!(decoded.as_deref(), Some("1234"));
    }

    #[test]
    fn a_length_beyond_the_block_is_refused() {
        for length in [9, u16::MAX] {
            assert_eq!(PasscodeDecoder::get().decode_passcode(length, &ENCRYPTED), None);
        }
    }
}
