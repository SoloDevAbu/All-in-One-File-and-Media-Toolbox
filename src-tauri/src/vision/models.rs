// The compiled manifest is the trust root. Local packs are data, never
// executable plugins, user-authored manifests, URLs or sidecar search paths.
use crate::media::runner::runtime;
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(Serialize)]
pub struct Pack {
    pub id: &'static str,
    pub capability: &'static str,
    pub version: &'static str,
    pub bytes: u64,
    pub optional: bool,
    pub file: &'static str,
    pub sha256: &'static str,
    pub language: Option<&'static str>,
}
const PACKS: [Pack; 4] = [
    Pack {
        id: "fast",
        capability: "ocr",
        language: Some("eng"),
        version: "English fast · LSTM 4",
        file: "eng.traineddata",
        optional: false,
        bytes: 4113088,
        sha256: "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2",
    },
    Pack {
        id: "best",
        capability: "ocr",
        language: Some("eng"),
        version: "English best · LSTM 4",
        file: "eng-best.traineddata",
        optional: true,
        bytes: 15400601,
        sha256: "8280aed0782fe27257a68ea10fe7ef324ca0f8d85bd2fd145d1c2b560bcb66ba",
    },
    Pack {
        id: "compact",
        capability: "cutout",
        language: None,
        version: "U²-Net P · ONNX v0.0.0",
        file: "u2netp.onnx",
        optional: false,
        bytes: 4574861,
        sha256: "309c8469258dda742793dce0ebea8e6dd393174f89934733ecc8b14c76f4ddd8",
    },
    Pack {
        id: "full",
        capability: "cutout",
        language: None,
        version: "U²-Net · ONNX v0.0.0",
        file: "u2net.onnx",
        optional: true,
        bytes: 175997641,
        sha256: "8d10d2f3bb75ae3b6d527c77944fc5e7dcd94b29809d47a739a7a728a912b491",
    },
];
pub fn pack(id: &str) -> Result<&'static Pack> {
    PACKS.iter().find(|p| p.id == id).context("Unknown model")
}
impl Pack {
    fn path(&self, dir: &Path) -> PathBuf {
        if self.optional {
            dir.to_owned()
        } else {
            runtime()
        }
        .join(self.file)
    }
    fn verified(&self, path: &Path) -> Result<Vec<u8>> {
        let meta = fs::symlink_metadata(path)
            .context("Model absent. Restore the installation or select Standard.")?;
        ensure!(
            meta.is_file() && meta.len() == self.bytes,
            "Incompatible model file"
        );
        let mut data = Vec::with_capacity(self.bytes as usize);
        fs::File::open(path)?
            .take(self.bytes + 1)
            .read_to_end(&mut data)?;
        ensure!(
            hex(Sha256::digest(&data).as_slice()) == self.sha256,
            "Model failed integrity check"
        );
        Ok(data)
    }
    pub(super) fn load(&self, dir: &Path) -> Result<Vec<u8>> {
        self.verified(&self.path(dir))
    }
    pub fn change(&self, dir: &Path, src: Option<&Path>) -> Result<()> {
        ensure!(self.optional, "Bundled packs cannot be changed");
        let dest = self.path(dir);
        if let Some(path) = src {
            let bytes = self.verified(path)?;
            fs::create_dir_all(dir)?;
            ensure!(
                fs::symlink_metadata(dir)?.is_dir(),
                "Invalid model directory"
            );
            let mut stage = tempfile::NamedTempFile::new_in(dir)?;
            stage.write_all(&bytes)?;
            stage.as_file().sync_all()?;
            stage.persist(dest)?;
        } else {
            ensure!(
                fs::symlink_metadata(dir)?.is_dir(),
                "Invalid model directory"
            );
            fs::remove_file(dest)?;
        }
        Ok(())
    }
}
pub fn list(dir: &Path) -> serde_json::Value {
    serde_json::Value::Array(
        PACKS
            .iter()
            .map(|p| {
                let present = p
                    .path(dir)
                    .symlink_metadata()
                    .is_ok_and(|m| m.is_file() && m.len() == p.bytes);
                serde_json::json!({"pack":p,"present":present,"schema":1,"architecture":std::env::consts::ARCH,"memoryMiB":if p.id=="full"{1536}else{1024}})
            })
            .collect(),
    )
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

pub(super) fn verify_engine(path: &Path, expected: &str) -> Result<()> {
    let meta = path
        .symlink_metadata()
        .context("Bundled vision engine missing. Reinstall the application.")?;
    ensure!(
        meta.is_file() && (1..=64 * 1024 * 1024).contains(&meta.len()),
        "Invalid engine file"
    );
    let mut hash = Sha256::new();
    let mut input = fs::File::open(path)?.take(meta.len() + 1);
    let mut block = [0; 65536];
    loop {
        let n = input.read(&mut block)?;
        if n == 0 {
            break;
        }
        hash.update(&block[..n]);
    }
    ensure!(
        hex(hash.finalize().as_slice()) == expected,
        "Engine failed integrity check. Restore the bundled version."
    );
    Ok(())
}
