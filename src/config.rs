use std::{env, fs, path::PathBuf};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub start_hour: u16,
    pub end_hour: u16,
    pub slot_minutes: u16,
    pub editor: Option<String>,
    pub timezone: String,
    pub show_completed: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            start_hour: 7,
            end_hour: 22,
            slot_minutes: 15,
            editor: None,
            show_completed: false,
            timezone: env::var("TZ")
                .ok()
                .filter(|zone| zone.parse::<chrono_tz::Tz>().is_ok())
                .or_else(|| iana_time_zone::get_timezone().ok())
                .unwrap_or_else(|| "UTC".into()),
        }
    }
}

impl Config {
    pub fn load(path: &std::path::Path) -> Result<Self> {
        let config = match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(error) => return Err(error.into()),
        };
        Self::validate(&config)?;
        Ok(config)
    }

    pub fn parse(text: &str) -> Result<Self> {
        let config: Self = serde_yaml_ng::from_str(text).context("Invalid config.yaml")?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        self.timezone.parse::<chrono_tz::Tz>().map_err(|_| {
            anyhow::anyhow!("config timezone must be an IANA name, such as America/Vancouver")
        })?;
        ensure!(
            self.start_hour < self.end_hour && self.end_hour <= 24,
            "Visible hours must satisfy 0 <= start_hour < end_hour <= 24"
        );
        ensure!(
            [15, 30, 60].contains(&self.slot_minutes),
            "slot_minutes must be 15, 30, or 60"
        );
        Ok(())
    }

    pub fn editor_command(&self) -> String {
        self.editor
            .clone()
            .or_else(|| env::var("VISUAL").ok())
            .or_else(|| env::var("EDITOR").ok())
            .unwrap_or_else(|| "nvim".into())
    }

    pub fn set_editor(&mut self, editor: &str) -> Result<()> {
        let parts = shlex::split(editor).context("Editor command has invalid quoting")?;
        ensure!(
            parts.first().is_some_and(|part| !part.is_empty()),
            "Enter an editor command, such as nvim or code --wait"
        );
        self.editor = Some(editor.to_owned());
        Ok(())
    }
}

pub fn default_data_dir() -> Result<PathBuf> {
    if let Some(path) = env::var_os("XDG_DATA_HOME").filter(|p| !p.is_empty()) {
        let path = PathBuf::from(path);
        ensure!(path.is_absolute(), "XDG_DATA_HOME must be an absolute path");
        return Ok(path.join("callen"));
    }
    let home = env::var_os("HOME").context("Set HOME or pass --data-dir")?;
    Ok(PathBuf::from(home).join(".local/share/callen"))
}
