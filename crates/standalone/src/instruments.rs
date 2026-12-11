use instruments_instrument::{Instrument, InstrumentInfo};
use instruments_piano::Piano;

#[derive(Clone, Copy)]
pub enum InstrumentChoice {
    Piano,
}

impl InstrumentChoice {
    pub const DEFAULT: Self = Self::Piano;
    const KNOWN: &[Self] = &[Self::Piano];

    pub fn from_id(id: &str) -> Result<Self, String> {
        Self::KNOWN
            .iter()
            .copied()
            .find(|choice| choice.info().id == id)
            .ok_or_else(|| {
                let known = Self::KNOWN
                    .iter()
                    .map(|choice| choice.info().id)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("Unknown instrument {id:?}. Known instruments: {known}")
            })
    }

    pub const fn info(self) -> InstrumentInfo {
        match self {
            Self::Piano => Piano::INFO,
        }
    }
}
