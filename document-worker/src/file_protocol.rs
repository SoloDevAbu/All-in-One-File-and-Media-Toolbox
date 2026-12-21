//! Shared request schema. Only the dedicated, in-memory pipe carries credentials and grants.
use crate::portable;
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize, Serializer};
use std::path::PathBuf;
use zeroize::Zeroize;
#[derive(Default, Clone, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);
impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[redacted]")
    }
}
impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub action: String,
    pub format: String,
    pub level: u32,
    pub max_mib: u64,
    pub max_entries: usize,
    pub selected: Vec<String>,
    #[serde(skip_serializing, default)]
    pub password: Secret,
    // Filled from native selection grants, never from a renderer-supplied path.
    #[serde(skip)]
    pub members: Vec<(PathBuf, PathBuf)>,
}
#[derive(Deserialize, Serialize, Clone)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub packed: Option<u64>,
    pub folder: bool,
}

pub(crate) fn safe(name: &str) -> Result<()> {
    ensure!(
        name.len() <= 1024 && name.split('/').count() <= 64,
        "Entry path too deep or long"
    );
    for segment in name.split('/') {
        portable::valid(segment)?;
    }
    Ok(())
}
impl Edit {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            matches!(self.action.as_str(), "create" | "extract" | "test")
                && matches!(self.format.as_str(), "zip" | "tar" | "tar.gz" | "gz" | "7z")
                && (1..=9).contains(&self.level)
                && (1..=1_048_576).contains(&self.max_mib)
                && (1..=100_000).contains(&self.max_entries)
                && self.selected.len() <= self.max_entries,
            "Invalid archive options"
        );
        ensure!(
            self.password.0.len() <= 256
                && (self.password.0.is_empty() || matches!(self.format.as_str(), "zip" | "7z")),
            "Passwords require ZIP or 7z"
        );
        for s in &self.selected {
            safe(s)?;
        }
        Ok(())
    }
}

fn pipe_secret<S: Serializer>(secret: &Secret, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&secret.0)
}

#[derive(Serialize, Deserialize)]
pub enum Request {
    Archive {
        edit: Box<Edit>,
        #[serde(serialize_with = "pipe_secret")]
        password: Secret,
        members: Vec<(PathBuf, PathBuf)>,
        browse: bool,
    },
    Office {
        ext: String,
        properties: Option<String>,
        clean: bool,
    },
}

#[derive(Serialize, Deserialize)]
pub struct Call {
    pub source: PathBuf,
    pub destination: Option<PathBuf>,
    pub request: Request,
}

#[derive(Serialize, Deserialize, Default)]
pub struct ResultData {
    pub entries: Vec<Entry>,
    pub bytes: u64,
    pub count: usize,
    pub protected: bool,
    pub properties: Vec<(String, String)>,
}

#[derive(Serialize, Deserialize)]
pub enum Message {
    Progress(u8),
    Done(ResultData),
    Error(String),
}
