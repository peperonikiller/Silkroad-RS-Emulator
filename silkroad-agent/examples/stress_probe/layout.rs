//! What the 1.696 client reads, written down apart from the server's own types.
//! The source of each line is the client address in docs/systems.
//!
//! `1 2 4 8` numbers, `s` text, `w` wide text, `=XX` this very byte, `#NN` that
//! many bytes, `[..]` a u8 count and rows, `*` the rest, `|` another form.
//! Capital letters stand for the blocks below.
const BLOCKS: [(&str, &str); 9] = [
    // Party member 00DB5E50, mask FF. `P` is read by hand.
    ("M", "=ff 4 s 4 1 1 P s 1 4 4"),
    ("U", "=02 4 4 1 [ M ]"),
    // Guild member 00721230.
    ("R", "4 s 1 1 4 4 4 4 4 s 4 1 2 4 4 1"),
    // War 006F8280 with the name of the other guild.
    ("W", "4 4 1 4 4 4 4 4 s"),
    // Head of a letter 00708D80.
    ("H", "1 8 1 s w 4 4 [ 4 ]"),
    // Academy place, member and list 007119D0.
    ("Q", "4 2 2 2 2"),
    ("A", "4 4 4 s 1 1 #16 1 1 4 1 Q s"),
    ("S", "4 #16 1 w w [ A ]"),
    // Alliance row 007116F0.
    ("G", "4 s 1 s 4 1"),
];
const ACK: &str = "=01 | =02 2";
const NUMBER: &str = "=01 4 | =02 2";

pub const LAYOUTS: &[(u16, &str)] = &[
    (0x3065, "=03 4 4 1 [ M ]"),
    (0x3864, "=01 2 | =02 M | =03 4 1 | =06 4 =26 1 1 P | =09 4 | =1f 4 2 | =20 U | =21 4 4 M | =22 4 4 2 | =23 4 4 4 2 | =25 4 4 \
              | =27 4 4 4 =22 1 P | =28 4 4 4"),
    (0x359C, "=03 4 4 1 [ U ]"),
    (0x3068, "4 4 1 | 4 4 2 | 4 4 4"),
    (0x3080, "=01 4 | =02 4 1 | =03 4 1 | =05 4 s s | =06 4 | =09 4 s | =0a 4 s 1 4 1 4 | =0c 4 1 | =0d 4 1"),
    (0xB060, NUMBER), (0xB062, ACK), (0xB067, NUMBER), (0xB597, ACK), (0xB598, ACK), (0xB59A, ACK),
    (0xB081, NUMBER), (0xB082, ACK), (0xB083, ACK), (0xB084, ACK),
    (0x3085, "4"), (0x3086, ""), (0x3087, ""), (0x3088, "2"), (0x3089, "=01 * | =02 8"),
    (0xB0F0, "=01 4 s 1 4 w w 4 1 [ R ] [ 4 1 4 ] | =02 2"),
    (0xB0F1, ACK), (0xB0F2, ACK), (0xB0F3, ACK), (0xB0F4, ACK), (0xB103, ACK), (0xB104, ACK), (0xB0F9, ACK), (0xB0FA, ACK),
    (0xB0FB, ACK), (0xB0FC, ACK), (0xB0FD, ACK), (0xB105, ACK), (0xB107, ACK), (0xB110, ACK), (0xB112, ACK), (0xB113, ACK),
    (0xB031, ACK), (0xB251, ACK), (0xB114, NUMBER), (0xB258, NUMBER),
    (0x34B3, ""), (0x34B4, ""),
    (0x3101, "4 s 1 4 w w 4 1 [ R ] [ 4 1 4 ]"),
    (0x3102, "4 4 4 [ G ]"),
    (0x3109, "[ W ]"),
    (0x38F5, "=01 | =03 4 1 | =05 =04 1 | =05 =08 4 | =05 =0c 1 4 | =05 =10 w w | =06 4 =01 1 1 | =06 4 =02 1 | =06 4 =08 4 \
              | =06 4 =80 2 | =19 W | =1a 4 | =1c 4 4 | =1d 1 4 4 4 s | =1f 4 4 | =23 4 s | =32 1 s"),
    (0xB256, "=01 4 4 s | =02 2"), (0x3256, "4 s s"),
    (0xB250, "=01 | =02 =48 =4c s | =02 2"), (0xB252, "=02 2"), (0x3253, "8"), (0x3254, ""),
    (0x30FF, "4 4 s s 4 4 4 1 1"), (0x3100, "4"),
    (0xB501, "=01 [ 8 s 4 1 ] | =02 2"),
    (0xB106, "=01 4 4 [ 4 1 ] | =02 2"),
    (0x3908, "=01 4 =00 4 | =03 4 =01 4 | =03 4 =02 | =04 4 1 1 1 | =05 4 4"),
    (0x7030, "4 4 4"),
    (0xB0FF, "=01 4 4 1 | =02 2"), (0x3103, "4 s 1"),
    (0x3257, "=01 4 s 4 | =02 4 [ s ] 4"), (0xB66C, "=01 1 4 #256 s"),
    (0xB0DE, "=01 =01 1 2 | =01 =02 8 w * | =01 =03 1 1 [ s 2 ] | =01 =04 [ 8 2 ] [ H ] | =01 =05 2 1 [ H ] | =02 1 2"),
    (0x38DD, "1 H"),
    (0xB470, "=01 S | =02 =1c =68 4 | =02 2"), (0xB471, "=01 | =02 =1d =68 4 | =02 2"),
    (0xB472, ACK), (0xB473, ACK), (0xB474, ACK), (0xB475, ACK), (0xB476, ACK), (0xB477, ACK),
    (0xB478, "=01 [ 4 1 s 1 1 4 s ] | =02 2"),
    (0x3C81, "S"),
    (0x3C80, "=01 | =02 A | =03 4 1 | =04 4 1 | =05 4 =01 1 | =05 4 =02 1 | =05 4 =03 4 | =05 4 =05 s | =05 4 =06 1 | =05 4 =07 4 \
              | =07 w w | =0a =01 S | =0a =02 2 | =0c 1 | =0d 4 s Q"),
    (0x3C82, "=01 4 4 | =05 | =07 4 4"),
    (0xB483, "=00 [ 4 4 4 ] | =01 [ 4 4 4 ] | =02 | =05 [ 4 4 4 ]"),
];

fn take<'a>(data: &mut &'a [u8], length: usize) -> Option<&'a [u8]> {
    let (head, rest) = data.split_at_checked(length)?;
    *data = rest;
    Some(head)
}

fn number(data: &mut &[u8]) -> Option<usize> {
    Some(u16::from_le_bytes(take(data, 2)?.try_into().ok()?).into())
}

fn read(tokens: &[&str], data: &mut &[u8]) -> Option<()> {
    let mut at = 0;
    while at < tokens.len() {
        match tokens[at] {
            "s" => {
                let length = number(data)?;
                take(data, length)?;
            },
            "w" => {
                let length = number(data)?;
                take(data, length * 2)?;
            },
            "*" => *data = &[],
            "P" => {
                let dungeon = number(data)? & 0x8000 != 0;
                take(data, if dungeon { 16 } else { 10 })?;
            },
            "[" => {
                let mut depth = 0;
                let end = at + tokens[at..].iter().position(|token| {
                    depth += (*token == "[") as i32 - (*token == "]") as i32;
                    depth == 0
                })?;
                for _ in 0..take(data, 1)?[0] {
                    read(&tokens[at + 1..end], data)?;
                }
                at = end;
            },
            token if token.starts_with('=') => {
                (take(data, 1)?[0] == u8::from_str_radix(&token[1..], 16).ok()?).then_some(())?;
            },
            token if token.starts_with('#') => {
                take(data, token[1..].parse().ok()?)?;
            },
            token => {
                if let Some((_, block)) = BLOCKS.iter().find(|(name, _)| *name == token) {
                    read(&block.split_whitespace().collect::<Vec<_>>(), data)?;
                } else {
                    take(data, token.parse().ok()?)?;
                }
            },
        }
        at += 1;
    }
    Some(())
}

/// Whether the client would read this body to its last byte. `None` for a
/// message that is not in the list.
pub fn fits(opcode: u16, body: &[u8]) -> Option<bool> {
    let (_, forms) = LAYOUTS.iter().find(|(known, _)| *known == opcode)?;
    Some(forms.split('|').any(|form| {
        let mut data = body;
        read(&form.split_whitespace().collect::<Vec<_>>(), &mut data).is_some() && data.is_empty()
    }))
}
