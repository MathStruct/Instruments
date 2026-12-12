use instruments_dsp::mic::{Capsule, ImageSource, MicScene};
use instruments_dsp::room::{LateParams, OctaveImage};
use std::str::{FromStr, SplitWhitespace};

pub struct RoomSetup {
    pub rate: f64,
    pub scene: MicScene,
    pub octave_images: Option<Vec<OctaveImage>>,
    pub late: LateParams,
}

pub fn read<T: FromStr>(tokens: &mut SplitWhitespace<'_>) -> T
where
    T::Err: std::fmt::Debug,
{
    tokens.next().unwrap().parse().unwrap()
}

impl RoomSetup {
    pub fn read(tokens: &mut SplitWhitespace<'_>) -> Self {
        let rate = read(tokens);
        let seed = read(tokens);
        let raw_len: usize = read(tokens);
        assert!(matches!(raw_len, 17 | 18));
        let late = LateParams {
            seed,
            u_w: read(tokens),
            u_0: read(tokens),
            u_decay: std::array::from_fn(|_| read(tokens)),
            v_level: std::array::from_fn(|_| read(tokens)),
            u_f: (raw_len == 18).then(|| read(tokens)),
        };
        let source = std::array::from_fn(|_| read(tokens));
        let capsules = std::array::from_fn(|_| Capsule {
            position: std::array::from_fn(|_| read(tokens)),
            azimuth: 0.0,
            elevation: 0.0,
            directivity: 50.0,
            colour: [[0.0; 3]; 4],
        });
        let kind = tokens.next().unwrap();
        let count = read(tokens);
        let mut scene = MicScene {
            source,
            capsules,
            r0: None,
            images: Vec::new(),
        };
        let octave_images = match kind {
            "octave" => Some(
                (0..count)
                    .map(|_| OctaveImage {
                        position: std::array::from_fn(|_| read(tokens)),
                        reflection: std::array::from_fn(|_| read(tokens)),
                    })
                    .collect(),
            ),
            "broadband" => {
                scene.images = (0..count)
                    .map(|_| ImageSource {
                        position: std::array::from_fn(|_| read(tokens)),
                        reflection: read(tokens),
                    })
                    .collect();
                None
            }
            _ => panic!("unknown room setup mode {kind}"),
        };
        Self {
            rate,
            scene,
            octave_images,
            late,
        }
    }
}
