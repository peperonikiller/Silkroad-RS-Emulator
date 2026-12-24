//! Checks a packet against the exact bytes that the client writes or reads.
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, SerdeContext, Serialize};

pub(crate) fn exact<T: Serialize + Deserialize + ByteSize + Packet>(opcode: u16, value: T, expected: &[u8]) {
    let ctx = SerdeContext::default();
    let mut bytes = bytes::BytesMut::new();
    assert_eq!(T::ID, opcode);
    value.write_to(&mut bytes, &ctx).unwrap();
    assert_eq!(&bytes[..], expected);
    assert_eq!(value.byte_size(), expected.len());
    let mut input = expected;
    let decoded = T::read_from(&mut input, &ctx).unwrap();
    assert!(input.is_empty());
    bytes.clear();
    decoded.write_to(&mut bytes, &ctx).unwrap();
    assert_eq!(&bytes[..], expected);
    if !expected.is_empty() {
        assert!(T::read_from(&mut &expected[..expected.len() - 1], &ctx).is_err());
    }
}
