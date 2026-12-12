use instruments_dsp::room::RoomSetup;
use std::str::{FromStr, Lines, SplitWhitespace};

pub fn read<T: FromStr>(tokens: &mut SplitWhitespace<'_>) -> T
where
    T::Err: std::fmt::Debug,
{
    tokens.next().unwrap().parse().unwrap()
}

// The golden file embeds the Julia writer's setup, followed by impulse-response rows.
pub fn read_embedded_setup(lines: &mut Lines<'_>) -> RoomSetup {
    let mut text: Vec<_> = lines.by_ref().take(5).collect();
    let count = text[4].split_whitespace().nth(1).unwrap().parse().unwrap();
    text.extend(lines.take(count));
    RoomSetup::parse(&text.join("\n")).unwrap()
}
