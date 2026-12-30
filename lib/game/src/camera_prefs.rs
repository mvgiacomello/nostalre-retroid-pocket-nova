//! The camera as the player set it (Settings, Gameplay, Camera; `camera` in config.json).
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(from = "String")]
pub enum CameraView {
    /// kRO's, from above
    #[default]
    Classic,
    /// Low behind the character
    ThirdPerson,
}

/// A view this build does not know must not take the whole config with it
impl From<String> for CameraView {
    fn from(name: String) -> Self {
        match name.as_str() {
            "Classic" => Self::Classic,
            "ThirdPerson" => Self::ThirdPerson,
            _ => {
                tracing::warn!("camera: no view {name}, using the classic one");
                Self::Classic
            }
        }
    }
}

impl CameraView {
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::ThirdPerson => "Third person",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Classic => Self::ThirdPerson,
            Self::ThirdPerson => Self::Classic,
        }
    }
}

/// The right stick's speeds, in percent
pub const STICK_SPEEDS: [u16; 6] = [50, 75, 100, 125, 150, 200];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraPrefs {
    pub view: CameraView,
    /// How fast the right stick turns the camera: one of `STICK_SPEEDS`
    #[serde(deserialize_with = "stick_speed")]
    pub stick_speed: u16,
    /// Pushing the right stick up looks down
    pub invert_y: bool,
    /// The third-person view turns with the walk
    pub follow: bool,
}

impl Default for CameraPrefs {
    fn default() -> Self {
        Self {
            view: CameraView::default(),
            stick_speed: 100,
            invert_y: false,
            follow: true,
        }
    }
}

impl CameraPrefs {
    /// Where the speed is in `STICK_SPEEDS`; one written by hand counts as the nearest
    pub fn speed_index(&self) -> usize {
        let off = |i: &usize| STICK_SPEEDS[*i].abs_diff(self.stick_speed);
        (0..STICK_SPEEDS.len()).min_by_key(off).unwrap_or(0)
    }
}

fn stick_speed<'de, D: Deserializer<'de>>(from: D) -> Result<u16, D::Error> {
    let prefs = CameraPrefs {
        stick_speed: u16::deserialize(from)?,
        ..CameraPrefs::default()
    };
    Ok(STICK_SPEEDS[prefs.speed_index()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_view_is_the_classic_one_and_keeps_the_rest() {
        let read = |json: &str| serde_json::from_str::<CameraPrefs>(json).unwrap();
        assert_eq!(read("{}"), CameraPrefs::default());
        let odd = read(r#"{"view": "FirstPerson", "stick_speed": 140, "follow": false}"#);
        assert_eq!(odd.view, CameraView::Classic);
        assert_eq!((odd.stick_speed, odd.follow), (150, false));
        let set = CameraPrefs {
            view: CameraView::ThirdPerson,
            stick_speed: 75,
            invert_y: true,
            follow: false,
        };
        assert_eq!(read(&serde_json::to_string(&set).unwrap()), set);
    }
}
