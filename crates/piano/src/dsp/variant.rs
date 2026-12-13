//! Construction-time variants of the physical piano and their text form for render tools.

use std::{fmt, str::FromStr, sync::Arc};

use super::{ModelError, attack::AttackModel};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Board {
    #[default]
    Fitted,
    Modal,
    FeedForward,
    Convolution,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum AttackChoice {
    #[default]
    Fitted,
    Off,
    Table(Arc<AttackModel>),
    /// The text selector's unresolved reference to the built-in measured attack.
    T063,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EngineVariant {
    pub board: Board,
    pub attack: AttackChoice,
    pub phantom: bool,
}

impl Default for EngineVariant {
    fn default() -> Self {
        Self {
            board: Board::Fitted,
            attack: AttackChoice::Fitted,
            phantom: true,
        }
    }
}

impl FromStr for EngineVariant {
    type Err = VariantError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut variant = Self::default();
        if text == "fitted" {
            return Ok(variant);
        }
        for name in text.split('+') {
            match name {
                "board-ff" if variant.board == Board::Fitted => variant.board = Board::FeedForward,
                "board-conv" if variant.board == Board::Fitted => {
                    variant.board = Board::Convolution
                }
                "no-attack" if variant.attack == AttackChoice::Fitted => {
                    variant.attack = AttackChoice::Off
                }
                "attack-t063" if variant.attack == AttackChoice::Fitted => {
                    variant.attack = AttackChoice::T063
                }
                "no-phantom" if variant.phantom => variant.phantom = false,
                "board-ff" | "board-conv" | "no-attack" | "attack-t063" | "no-phantom"
                | "fitted" => {
                    return Err(VariantError::ConflictingName(name.into()));
                }
                _ => return Err(VariantError::UnknownName(name.into())),
            }
        }
        Ok(variant)
    }
}

// An explicit table uses the attack-t063 label. The text form cannot encode table data.
impl fmt::Display for EngineVariant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let board = match self.board {
            Board::Fitted | Board::Modal => None,
            Board::FeedForward => Some("board-ff"),
            Board::Convolution => Some("board-conv"),
        };
        let attack = match self.attack {
            AttackChoice::Fitted => None,
            AttackChoice::Off => Some("no-attack"),
            AttackChoice::Table(_) | AttackChoice::T063 => Some("attack-t063"),
        };
        let mut names = [board, attack, (!self.phantom).then_some("no-phantom")]
            .into_iter()
            .flatten();
        f.write_str(names.next().unwrap_or("fitted"))?;
        for name in names {
            write!(f, "+{name}")?;
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum VariantError {
    UnknownName(String),
    ConflictingName(String),
    MeasuredModal,
    MissingBoardResponse,
    AttackBoardMismatch,
    UnresolvedAttack,
    InvalidAttackTable,
    MissingAttackGrid,
    AttackVelocityKnots,
    AttackChannels { model: usize, table: usize },
    Model(ModelError),
}

impl fmt::Display for VariantError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownName(name) => write!(f, "unknown variant name {name:?}"),
            Self::ConflictingName(name) => {
                write!(f, "repeated or conflicting variant name {name:?}")
            }
            Self::MeasuredModal => f.write_str("measured-modal supports only the fitted variant"),
            Self::AttackBoardMismatch => {
                f.write_str("model attack was fitted for a different board")
            }
            Self::MissingBoardResponse => f.write_str("model has no board response"),
            Self::UnresolvedAttack => f.write_str("resolve attack-t063 to an attack table first"),
            Self::InvalidAttackTable => f.write_str("invalid attack table grid or power data"),
            Self::MissingAttackGrid => f.write_str("physical model has no attack velocity grid"),
            Self::AttackVelocityKnots => {
                f.write_str("attack table velocity knots do not match the physical model's grid")
            }
            Self::AttackChannels { model, table } => {
                write!(f, "attack table has {table} channels, model has {model}")
            }
            Self::Model(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for VariantError {}

impl From<ModelError> for VariantError {
    fn from(error: ModelError) -> Self {
        Self::Model(error)
    }
}

/// Parses the tools' selector and loads the built-in measured attack when requested.
pub fn resolve_tool_variant(text: &str) -> Result<EngineVariant, String> {
    let mut variant: EngineVariant = text.parse::<EngineVariant>().map_err(|e| e.to_string())?;
    if variant.attack == AttackChoice::T063 {
        let model = crate::model::model()?;
        let attack = AttackModel::from_model(model).ok_or("built-in model has no attack table")?;
        variant.attack = AttackChoice::Table(Arc::new(attack));
    }
    Ok(variant)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_text_round_trips_in_board_attack_phantom_order() {
        for canonical in [
            "fitted",
            "board-ff",
            "board-conv",
            "no-attack",
            "attack-t063",
            "no-phantom",
            "board-ff+attack-t063+no-phantom",
            "board-conv+no-attack",
            "no-attack+no-phantom",
        ] {
            let variant: EngineVariant = canonical.parse().unwrap();
            assert_eq!(variant.to_string(), canonical);
            assert_eq!(
                variant.to_string().parse::<EngineVariant>().unwrap(),
                variant
            );
        }
        let variant: EngineVariant = "no-phantom+attack-t063+board-ff".parse().unwrap();
        assert_eq!(
            variant,
            EngineVariant {
                board: Board::FeedForward,
                attack: AttackChoice::T063,
                phantom: false
            }
        );
        assert_eq!(
            "fitted".parse::<EngineVariant>().unwrap(),
            EngineVariant::default()
        );
    }

    #[test]
    fn variant_text_rejects_empty_unknown_repeated_and_conflicting_names() {
        for text in [
            "",
            "unknown",
            "board-ff+",
            "+no-attack",
            "board-ff++no-attack",
        ] {
            assert!(matches!(
                text.parse::<EngineVariant>(),
                Err(VariantError::UnknownName(_))
            ));
        }
        for text in [
            "fitted+no-attack",
            "no-attack+fitted",
            "board-ff+board-ff",
            "board-conv+board-conv",
            "no-attack+no-attack",
            "attack-t063+attack-t063",
            "no-phantom+no-phantom",
            "no-attack+attack-t063",
            "attack-t063+no-attack",
            "board-ff+board-conv",
            "board-conv+board-ff",
        ] {
            assert!(matches!(
                text.parse::<EngineVariant>(),
                Err(VariantError::ConflictingName(_))
            ));
        }
    }
}
