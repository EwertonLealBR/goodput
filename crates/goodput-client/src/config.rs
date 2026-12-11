//! Profiles, credentials and the precedence rules that pick the API key and
//! base URL for a request.
//!
//! The config file lives at `~/.config/goodput/config.toml` (or
//! `$XDG_CONFIG_HOME/goodput/config.toml`; `%APPDATA%\goodput\config.toml`
//! on Windows). `GOODPUT_CONFIG` points at another file.
//!
//! ```toml
//! default_profile = "default"
//!
//! [profiles.default]
//! api_key = "gp_live_…"
//!
//! [profiles.staging]
//! api_key = "gp_test_…"
//! base_url = "https://api.staging.goodput.dev"
//! ```
//!
//! Precedence, strongest first:
//!
//! * **API key:** `GOODPUT_API_KEY`, then the selected profile's `api_key`.
//! * **Base URL:** `--base-url`, then `GOODPUT_BASE_URL`, then the profile's
//!   `base_url`, then [`DEFAULT_BASE_URL`](crate::DEFAULT_BASE_URL).
//! * **Profile:** `--profile`, then `GOODPUT_PROFILE`, then `default_profile`
//!   in the file, then `default`.

use crate::{DEFAULT_BASE_URL, Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

/// Environment variable holding the API key.
pub const ENV_API_KEY: &str = "GOODPUT_API_KEY";
/// Environment variable overriding the base URL.
pub const ENV_BASE_URL: &str = "GOODPUT_BASE_URL";
/// Environment variable selecting the profile.
pub const ENV_PROFILE: &str = "GOODPUT_PROFILE";
/// Environment variable pointing at a different config file.
pub const ENV_CONFIG: &str = "GOODPUT_CONFIG";
/// The profile used when nothing selects one.
pub const DEFAULT_PROFILE: &str = "default";

/// The parsed config file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Config {
    /// The profile used when neither `--profile` nor `GOODPUT_PROFILE` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_profile: Option<String>,
    /// Named profiles.
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
    #[serde(skip)]
    path: Option<PathBuf>,
}

/// One named set of credentials and endpoint.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}

/// Values from flags and the environment that take precedence over the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overrides {
    /// `--profile` or `GOODPUT_PROFILE`.
    pub profile: Option<String>,
    /// `--base-url` or `GOODPUT_BASE_URL`.
    pub base_url: Option<String>,
    /// `GOODPUT_API_KEY`.
    pub api_key: Option<String>,
}

impl Overrides {
    /// Read `GOODPUT_PROFILE`, `GOODPUT_BASE_URL` and `GOODPUT_API_KEY`.
    pub fn from_env() -> Self {
        Self {
            profile: env_nonempty(ENV_PROFILE),
            base_url: env_nonempty(ENV_BASE_URL),
            api_key: env_nonempty(ENV_API_KEY),
        }
    }
}

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Where a resolved value came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A command-line flag or environment variable.
    Override,
    /// The named profile in the config file.
    Profile(String),
    /// Built in.
    Default,
    /// Not set anywhere.
    Unset,
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Source::Override => f.write_str("flag/environment"),
            Source::Profile(p) => write!(f, "profile \"{p}\""),
            Source::Default => f.write_str("default"),
            Source::Unset => f.write_str("not set"),
        }
    }
}

/// The effective settings for one invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub profile: String,
    pub base_url: String,
    pub base_url_source: Source,
    pub api_key: Option<String>,
    pub api_key_source: Source,
}

impl Config {
    /// The config file path: `GOODPUT_CONFIG`, else the platform default.
    pub fn default_path() -> Option<PathBuf> {
        if let Some(p) = env_nonempty(ENV_CONFIG) {
            return Some(PathBuf::from(p));
        }
        config_dir().map(|d| d.join("goodput").join("config.toml"))
    }

    /// Load from [`Config::default_path`]. A missing file is an empty config.
    pub fn load_default() -> Result<Self> {
        let path = Self::default_path()
            .ok_or_else(|| Error::Config("could not find a home directory".into()))?;
        Self::load(path)
    }

    /// Load from `path`. A missing file is an empty config.
    pub fn load(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let mut cfg = match std::fs::read_to_string(&path) {
            Ok(s) => toml::from_str::<Config>(&s)
                .map_err(|e| Error::Config(format!("{}: {e}", path.display())))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
            Err(e) => return Err(Error::Config(format!("{}: {e}", path.display()))),
        };
        cfg.path = Some(path);
        Ok(cfg)
    }

    /// The file this config was loaded from, if any.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Set the file [`Config::save`] writes to.
    pub fn set_path(&mut self, path: impl Into<PathBuf>) {
        self.path = Some(path.into());
    }

    /// Write the config back, creating the directory. The file is
    /// readable by the owner only on Unix, since it holds API keys.
    pub fn save(&self) -> Result<()> {
        let path = self
            .path
            .as_ref()
            .ok_or_else(|| Error::Config("no config path set".into()))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| Error::Config(format!("{}: {e}", dir.display())))?;
        }
        let body = toml::to_string_pretty(self).map_err(|e| Error::Config(e.to_string()))?;
        write_private(path, body.as_bytes())
            .map_err(|e| Error::Config(format!("{}: {e}", path.display())))
    }

    /// The profile name selected by `overrides`, the file, or the default.
    pub fn profile_name(&self, overrides: &Overrides) -> String {
        overrides
            .profile
            .clone()
            .or_else(|| self.default_profile.clone())
            .unwrap_or_else(|| DEFAULT_PROFILE.to_string())
    }

    /// The named profile, created empty if missing.
    pub fn profile_mut(&mut self, name: &str) -> &mut Profile {
        self.profiles.entry(name.to_string()).or_default()
    }

    /// Apply the precedence rules.
    pub fn resolve(&self, overrides: &Overrides) -> Settings {
        let profile = self.profile_name(overrides);
        let p = self.profiles.get(&profile);

        let (api_key, api_key_source) =
            match (&overrides.api_key, p.and_then(|p| nonempty(&p.api_key))) {
                (Some(k), _) => (Some(k.clone()), Source::Override),
                (None, Some(k)) => (Some(k), Source::Profile(profile.clone())),
                (None, None) => (None, Source::Unset),
            };
        let (base_url, base_url_source) =
            match (&overrides.base_url, p.and_then(|p| nonempty(&p.base_url))) {
                (Some(u), _) => (u.clone(), Source::Override),
                (None, Some(u)) => (u, Source::Profile(profile.clone())),
                (None, None) => (DEFAULT_BASE_URL.to_string(), Source::Default),
            };
        Settings {
            profile,
            base_url,
            base_url_source,
            api_key,
            api_key_source,
        }
    }
}

fn nonempty(v: &Option<String>) -> Option<String> {
    v.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn config_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        return dirs::config_dir();
    }
    // Follow XDG on every Unix, macOS included: CLIs live in ~/.config.
    if let Some(x) = env_nonempty("XDG_CONFIG_HOME") {
        return Some(PathBuf::from(x));
    }
    dirs::home_dir().map(|h| h.join(".config"))
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    // Tighten a file that existed before with looser permissions.
    f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    f.write_all(bytes)
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

/// Show the first characters and the last four of a key: `gp_live_4f…9c2d`.
pub fn mask_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 12 {
        return "•".repeat(chars.len().max(4));
    }
    let head: String = chars[..8].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        toml::from_str(
            r#"
            default_profile = "work"

            [profiles.default]
            api_key = "gp_default_key_0000"

            [profiles.work]
            api_key = "gp_work_key_11111111"
            base_url = "https://api.staging.goodput.dev"

            [profiles.blank]
            api_key = "  "
            "#,
        )
        .unwrap()
    }

    #[test]
    fn empty_config_uses_defaults() {
        let s = Config::default().resolve(&Overrides::default());
        assert_eq!(s.profile, "default");
        assert_eq!(s.base_url, DEFAULT_BASE_URL);
        assert_eq!(s.base_url_source, Source::Default);
        assert_eq!(s.api_key, None);
        assert_eq!(s.api_key_source, Source::Unset);
    }

    #[test]
    fn default_profile_from_file() {
        let s = cfg().resolve(&Overrides::default());
        assert_eq!(s.profile, "work");
        assert_eq!(s.api_key.as_deref(), Some("gp_work_key_11111111"));
        assert_eq!(s.api_key_source, Source::Profile("work".into()));
        assert_eq!(s.base_url, "https://api.staging.goodput.dev");
    }

    #[test]
    fn profile_override_wins_over_file_default() {
        let o = Overrides {
            profile: Some("default".into()),
            ..Default::default()
        };
        let s = cfg().resolve(&o);
        assert_eq!(s.profile, "default");
        assert_eq!(s.api_key.as_deref(), Some("gp_default_key_0000"));
        assert_eq!(s.base_url, DEFAULT_BASE_URL);
    }

    #[test]
    fn env_key_beats_profile_key() {
        let o = Overrides {
            api_key: Some("gp_from_env".into()),
            ..Default::default()
        };
        let s = cfg().resolve(&o);
        assert_eq!(s.api_key.as_deref(), Some("gp_from_env"));
        assert_eq!(s.api_key_source, Source::Override);
        // The profile still supplies the base URL.
        assert_eq!(s.base_url, "https://api.staging.goodput.dev");
    }

    #[test]
    fn base_url_override_beats_profile() {
        let o = Overrides {
            base_url: Some("http://localhost:8080".into()),
            ..Default::default()
        };
        let s = cfg().resolve(&o);
        assert_eq!(s.base_url, "http://localhost:8080");
        assert_eq!(s.base_url_source, Source::Override);
    }

    #[test]
    fn blank_and_unknown_profiles_have_no_key() {
        for name in ["blank", "nope"] {
            let o = Overrides {
                profile: Some(name.into()),
                ..Default::default()
            };
            let s = cfg().resolve(&o);
            assert_eq!(s.api_key, None, "{name}");
            assert_eq!(s.profile, name);
        }
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("config.toml");
        let mut c = Config::load(&path).unwrap();
        assert_eq!(c.profiles.len(), 0);
        c.profile_mut("default").api_key = Some("gp_saved".into());
        c.save().unwrap();
        let back = Config::load(&path).unwrap();
        assert_eq!(
            back.profiles["default"].api_key.as_deref(),
            Some("gp_saved")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn bad_toml_is_a_config_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "profiles = 3").unwrap();
        assert!(matches!(Config::load(&path), Err(Error::Config(_))));
    }

    #[test]
    fn masking() {
        assert_eq!(mask_key("gp_live_4f2a9c2d1e0b9c2d"), "gp_live_…9c2d");
        assert_eq!(mask_key("short"), "•••••");
    }
}
