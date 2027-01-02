//! Choices that belong to the app, not to any piano. A small file next to the database.

use muzykant_core::KeyRange;
use serde::{Deserialize, Serialize};
use std::{io, path::Path};

const FILE: &str = "settings.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Keyboard shown before a piano is chosen.
    pub keyboard: KeyRange,
    /// The waterfall takes the place of the staff.
    pub staff_hidden: bool,
    /// Signals while tuning.
    pub sounds: bool,
    /// Only the order and the needle while tuning, large enough to read from the piano.
    pub far: bool,
    /// For daylight.
    pub light: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            keyboard: KeyRange::default(),
            staff_hidden: false,
            sounds: true,
            far: false,
            light: false,
        }
    }
}

impl Settings {
    /// Missing or damaged settings are not worth stopping for.
    pub fn load(folder: &Path) -> Self {
        let text = std::fs::read_to_string(folder.join(FILE)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self, folder: &Path) -> io::Result<()> {
        // Written aside and renamed, so a crash cannot leave half a file.
        let new = folder.join("settings.new");
        std::fs::write(&new, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(new, folder.join(FILE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use muzykant_core::StringMap;

    #[test]
    fn settings_survive_and_damage_is_harmless() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(dir.path()), Settings::default());
        let s = Settings {
            keyboard: KeyRange::COMMON[1],
            staff_hidden: true,
            sounds: false,
            far: true,
            light: true,
        };
        s.save(dir.path()).unwrap();
        assert_eq!(Settings::load(dir.path()), s);
        // Written before there was anything else to choose.
        std::fs::write(dir.path().join(FILE), r#"{"keyboard":[16,76]}"#).unwrap();
        let old = Settings::load(dir.path());
        assert!(old.keyboard != KeyRange::default() && !old.staff_hidden && old.sounds);
        std::fs::write(dir.path().join(FILE), r#"{"keyboard":[40,41]}"#).unwrap();
        assert_eq!(Settings::load(dir.path()), Settings::default());
    }

    #[test]
    fn map_saved_before_keyboards_could_differ_has_88_keys() {
        let mut old = serde_json::to_value(StringMap::default()).unwrap();
        old.as_object_mut().unwrap().remove("keys").unwrap();
        assert_eq!(serde_json::from_value::<StringMap>(old).unwrap(), StringMap::default());
    }
}
