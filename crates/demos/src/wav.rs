//! Stereo WAV in PCM or IEEE float format.

/// Encodes `left`/`right` times `gain` as a 24-bit stereo WAV file. Samples are rounded to the
/// nearest step and clipped at full scale; no dither, so the bytes are deterministic.
pub fn wav24(sample_rate: u32, left: &[f32], right: &[f32], gain: f32) -> Vec<u8> {
    assert_eq!(left.len(), right.len());
    let mut out = header(sample_rate, left.len(), 3, 1);
    const FULL: f32 = 8_388_607.0;
    for (l, r) in left.iter().zip(right) {
        for x in [l, r] {
            let v = (x * gain * FULL).round().clamp(-FULL, FULL) as i32;
            out.extend_from_slice(&v.to_le_bytes()[..3]);
        }
    }
    out
}

/// Encodes stereo IEEE float WAV, preserving every input sample.
pub fn wav32f(sample_rate: u32, left: &[f32], right: &[f32]) -> Vec<u8> {
    assert_eq!(left.len(), right.len());
    let mut out = header(sample_rate, left.len(), 4, 3);
    for (l, r) in left.iter().zip(right) {
        out.extend_from_slice(&l.to_le_bytes());
        out.extend_from_slice(&r.to_le_bytes());
    }
    out
}

fn header(sample_rate: u32, frames: usize, bytes: u16, tag: u16) -> Vec<u8> {
    const CHANNELS: u16 = 2;

    let data_len: u32 = (frames * usize::from(CHANNELS * bytes))
        .try_into()
        .expect("WAV data exceeds RIFF size");
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(
        &data_len
            .checked_add(36)
            .expect("WAV exceeds RIFF size")
            .to_le_bytes(),
    );
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(&CHANNELS.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * u32::from(CHANNELS * bytes)).to_le_bytes());
    out.extend_from_slice(&(CHANNELS * bytes).to_le_bytes());
    out.extend_from_slice(&(bytes * 8).to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out
}
