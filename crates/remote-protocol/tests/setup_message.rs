use instruments_remote_protocol::{ClientMessage, setup::SetupChoice};

#[test]
fn set_setup_round_trip_includes_distinct_base_and_choice() {
    let base = SetupChoice {
        buffer: 128,
        ..Default::default()
    };
    let choice = SetupChoice {
        buffer: 256,
        ..base.clone()
    };
    let message = ClientMessage::SetSetup { base, choice };
    let json = serde_json::to_string(&message).unwrap();
    assert_eq!(
        serde_json::from_str::<ClientMessage>(&json).unwrap(),
        message
    );
}
