use super::*;

#[test]
fn round_trips() {
    for payload in [&b"payload"[..], &[]] {
        let bytes = wrap("piano", payload).unwrap();
        assert_eq!(&bytes[..11], b"INST\x01\x05piano");
        assert_eq!(unwrap(&bytes), Ok(State::Wrapped("piano", payload)));
    }
    let id = "a".repeat(255);
    let bytes = wrap(&id, b"x").unwrap();
    assert_eq!(unwrap(&bytes), Ok(State::Wrapped(&id, b"x")));
}

#[test]
fn older_states_and_short_inputs_are_bare() {
    for version in 1..=4 {
        let bytes = [version, 0, 0, 0, 0];
        assert_eq!(unwrap(&bytes), Ok(State::Bare(&bytes)));
    }
    for n in 0..4 {
        let bytes = &b"INST"[..n];
        assert_eq!(unwrap(bytes), Ok(State::Bare(bytes)));
    }
}

#[test]
fn rejects_bad_headers() {
    for end in 4..11 {
        assert_eq!(unwrap(&b"INST\x01\x05piano"[..end]), Err(Error::Truncated));
    }
    assert_eq!(unwrap(b"INST\x02\x01a"), Err(Error::Version(2)));
    assert_eq!(unwrap(b"INST\x01\x00"), Err(Error::IdLength));
    assert_eq!(unwrap(b"INST\x01\x01\xff"), Err(Error::IdEncoding));
    assert_eq!(wrap("", b""), Err(Error::IdLength));
    assert_eq!(wrap(&"a".repeat(256), b""), Err(Error::IdLength));
}
