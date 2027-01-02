//! Asks GitHub for the number of the newest release, only when the user wants to (ADR 0014).
//! Nothing is downloaded, and nothing from the answer is shown except that number.

use crate::i18n;
use std::sync::mpsc::{Receiver, channel};

/// Where a person goes for a new version. Written here, so an answer cannot change it.
pub const PAGE: &str = "https://github.com/piszczke/muzykant/releases/latest";
#[cfg(windows)]
const ADDRESS: &str = "https://api.github.com/repos/piszczke/muzykant/releases/latest";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    /// `v1.2.3`, `1.2.3` or `1.2.3+build`.
    pub fn parse(text: &str) -> Option<Self> {
        let number = text.strip_prefix('v').unwrap_or(text).split('+').next()?;
        let mut parts = number.split('.').map(|p| p.parse::<u32>().ok());
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Update {
    #[default]
    Unknown,
    Looking,
    Latest,
    Newer(Version),
    Failed(String),
}

fn judge(running: &str, answer: &str) -> Update {
    let answer: Option<serde_json::Value> = serde_json::from_str(answer).ok();
    let tag = answer.as_ref().and_then(|a| a["tag_name"].as_str()).and_then(Version::parse);
    match (Version::parse(running), tag) {
        (Some(running), Some(newest)) if newest > running => Update::Newer(newest),
        (Some(_), Some(_)) => Update::Latest,
        _ => Update::Failed(i18n::UPDATE_ODD_ANSWER.into()),
    }
}

/// Asks in the background. The answer comes once.
pub fn look(running: String, wake: impl Fn() + Send + 'static) -> Receiver<Update> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let update = match fetch() {
            Ok(answer) => judge(&running, &answer),
            Err(problem) => Update::Failed(problem),
        };
        // Nobody waits any more when the window is closing.
        let _ = tx.send(update);
        wake();
    });
    rx
}

#[cfg(windows)]
fn fetch() -> Result<String, String> {
    use std::time::Duration;
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    // Encryption and certificates are those of Windows.
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(10)))
        .user_agent("muzykant")
        .build()
        .into();
    let mut answer = agent.get(ADDRESS).call().map_err(|e| e.to_string())?;
    answer.body_mut().with_config().limit(1_000_000).read_to_string().map_err(|e| e.to_string())
}

/// There are no releases for other systems.
#[cfg(not(windows))]
fn fetch() -> Result<String, String> {
    Err(i18n::UPDATE_ONLY_WINDOWS.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        let v = |s| Version::parse(s);
        assert!(v("v0.10.0") > v("0.9.9+local") && v("1.0.0") > v("0.99.0"));
        assert_eq!(v("0.2.0+abc1234"), v("v0.2.0"));
        for bad in ["", "v1", "1.2", "1.2.3.4", "1.2.x", "1.2.3-rc1", "99999999999.0.0"] {
            assert_eq!(v(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_a_newer_number_counts_and_nonsense_is_reported() {
        let says = |tag: &str| judge("0.2.0", &format!(r#"{{"tag_name":"{tag}"}}"#));
        assert_eq!(says("v0.3.0"), Update::Newer(Version(0, 3, 0)));
        assert_eq!((says("v0.2.0"), says("v0.1.9")), (Update::Latest, Update::Latest));
        for odd in ["", "<html>", "{}", r#"{"tag_name":7}"#, r#"{"tag_name":"click here"}"#] {
            assert!(matches!(judge("0.2.0", odd), Update::Failed(_)), "{odd}");
        }
    }

    /// Run by CI on Windows. Many share its address, so a refusal is fine: it still came
    /// through an encrypted connection.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs the network"]
    fn github_answers() {
        match fetch() {
            Ok(answer) => assert!(!matches!(judge("0.0.1", &answer), Update::Failed(_))),
            Err(e) => assert!(e.contains("403") || e.contains("429"), "{e}"),
        }
    }
}
