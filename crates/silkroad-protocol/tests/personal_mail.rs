use silkroad_protocol::mail::*;
use skrillax_serde::*;
#[test]
fn native_mail_fixtures() {
    let ctx = SerdeContext::default();
    for bytes in [
        &[1u8][..],
        &[5],
        &[2, 42, 0, 0, 0, 0, 0, 0, 0],
        &[4, 1, 42, 0, 0, 0, 0, 0, 0, 0],
        &[6, 1, 0, 42, 0, 0, 0, 0, 0, 0, 0],
    ] {
        let mut cursor = bytes;
        let request = MailRequest::read_from(&mut cursor, &ctx).unwrap();
        assert!(cursor.is_empty());
        let mut buf = bytes::BytesMut::new();
        request.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], bytes);
    }
    // Personal text header. Narrow sender, wide subject U+03A9, no attached objects.
    let header = [
        1, 42, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 80, 101, 112, 1, 0, 0xa9, 3, 1, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut raw = vec![1];
    raw.extend(header);
    let mut cursor = &raw[..];
    let post = NewPost::read_from(&mut cursor, &ctx).unwrap();
    assert!(cursor.is_empty());
    assert_eq!(post.header.subject, "\u{3a9}");
    assert_eq!(post.header.sender, "Pep");
    let mut inbox = vec![1, 5, 1, 0, 0, 1];
    inbox.extend(header);
    let mut payload = &inbox[..];
    let reply = MailReply::read_from(&mut payload, &ctx).unwrap();
    assert!(payload.is_empty());
    let mut buf = bytes::BytesMut::new();
    reply.write_to(&mut buf, &ctx).unwrap();
    assert_eq!(&buf[..], &inbox[..]);
    for raw in [
        &[1u8, 1, 2, 1, 0][..],
        &[1, 2, 42, 0, 0, 0, 0, 0, 0, 0, 1, 0, 65, 0, 0],
        &[1, 3, 1, 1, 0],
        &[1, 4, 1, 42, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0],
        &[1, 6, 1, 0, 1, 0, 42, 0, 0, 0, 0, 0, 0, 0, 1],
        &[2, 3, 0x12, 0xdc],
    ] {
        let mut cursor = raw;
        MailReply::read_from(&mut cursor, &ctx).unwrap();
        assert!(cursor.is_empty());
    }
}

#[test]
fn attachment_and_guild_bytes() {
    let ctx = SerdeContext::default();
    let mut buf = bytes::BytesMut::new();
    let request = ClaimMail { ids: vec![42, 43] };
    request.write_to(&mut buf, &ctx).unwrap();
    assert_eq!(&buf[..], &[2, 42, 0, 0, 0, 0, 0, 0, 0, 43, 0, 0, 0, 0, 0, 0, 0]);
    assert!(ClaimMail::read_from(&mut &buf[..16], &ctx).is_err());
    buf.clear();
    ClaimResult::Success {
        messages: vec![ClaimedMail { id: 42, expires: 0 }],
    }
    .write_to(&mut buf, &ctx)
    .unwrap();
    assert_eq!(&buf[..], &[1, 1, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut body = &[1u8, 2, 42, 0, 0, 0, 0, 0, 0, 0, 1, 0, 65, 0, 1, 11, 0, 0, 0, 3, 0][..];
    let msg = MailReply::read_from(&mut body, &ctx).unwrap();
    assert!(body.is_empty());
    assert!(
        matches!(msg.result,Outcome::Ok{data:Data::Message{attachments,..}} if attachments.len()==1 && attachments[0].res_id==11 && attachments[0].expendable_data.as_ref().unwrap().stack_size==3)
    );
    let mut group = &[3u8, 2, 0, 0, 1, 0, 65, 0, 2, 3, 0, 80, 101, 112, 1, 0, 66][..];
    assert!(
        matches!(MailRequest::read_from(&mut group,&ctx).unwrap().command,Command::Send{kind:2,recipients,..} if recipients==["Pep","B"])
    );
    assert!(group.is_empty());
}
