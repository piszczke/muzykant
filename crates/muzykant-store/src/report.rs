//! A reading that looks wrong, kept for whoever is going to fix it: the sound and what the
//! app made of it. Nothing leaves the computer.

use crate::{StoreError, wav};
use muzykant_core::{DSP_VERSION, KeyIndex, Measurement, Rejection};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const FOLDER: &str = "zgloszenia";

/// Everything needed to measure the same sound again.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub app_version: String,
    pub device: String,
    pub key: KeyIndex,
    pub sounding: u8,
    pub target_hz: f64,
    pub sample_rate: u32,
    pub measurement: Option<Measurement>,
    pub rejection: Option<Rejection>,
}

impl Report {
    /// Returns where the recording is; the description lies next to it.
    pub fn save(&self, folder: &Path, audio: &[f32]) -> Result<PathBuf, StoreError> {
        #[derive(Serialize)]
        struct Described<'a> {
            dsp_version: u32,
            #[serde(flatten)]
            report: &'a Report,
        }
        let folder = folder.join(FOLDER);
        std::fs::create_dir_all(&folder)?;
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let name = |n: u32| format!("{at}-klawisz-{:02}-{n}", self.key.get());
        let free = (1..).map(|n| folder.join(name(n) + ".wav")).find(|p| !p.exists());
        let path = free.unwrap_or_else(|| folder.join("zgloszenie.wav"));
        wav::write(&path, self.sample_rate, audio)?;
        let described = Described { dsp_version: DSP_VERSION, report: self };
        std::fs::write(path.with_extension("json"), serde_json::to_vec_pretty(&described)?)?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_reports_in_one_second_are_both_kept_with_their_sound() {
        let dir = tempfile::tempdir().unwrap();
        let report = Report {
            app_version: "1".into(),
            device: "test".into(),
            key: KeyIndex::A4,
            sounding: 1,
            target_hz: 440.0,
            sample_rate: 48_000,
            measurement: None,
            rejection: Some(Rejection::NoTone),
        };
        let a = report.save(dir.path(), &[0.25; 50]).unwrap();
        let b = report.save(dir.path(), &[0.5; 50]).unwrap();
        assert_ne!(a, b);
        assert_eq!(wav::read(&a).unwrap().samples[0], 0.25);
        let text = std::fs::read_to_string(b.with_extension("json")).unwrap();
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!((&json["key"], &json["target_hz"]), (&49.into(), &440.0.into()));
        assert_eq!(json["dsp_version"], DSP_VERSION);
        assert!(!json["rejection"].is_null());
    }
}
