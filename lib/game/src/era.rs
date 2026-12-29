//! Which of rAthena's two games the server is (compiled into it: `RENEWAL`). The packets are the same; what a
//! character can become and learn is not.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "String", rename_all = "lowercase")]
pub enum Era {
    #[default]
    Renewal,
    /// Before 2010: level 99 and the transcendent jobs, no 3rd or 4th ones, no trait stats
    Classic,
}

impl From<String> for Era {
    fn from(name: String) -> Self {
        match name.as_str() {
            "classic" => Self::Classic,
            "renewal" => Self::Renewal,
            _ => {
                tracing::warn!("era {name:?} is neither renewal nor classic, using renewal");
                Self::Renewal
            }
        }
    }
}

impl Era {
    /// POW to CRT, trait points and AP: the server has them, for whatever job
    pub fn has_traits(self) -> bool {
        self == Self::Renewal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_era_is_the_default_one() {
        assert_eq!(Era::from("classic".to_string()), Era::Classic);
        assert_eq!(Era::from("renewal".to_string()), Era::Renewal);
        assert_eq!(Era::from("Pre-RE".to_string()), Era::default());
    }
}
