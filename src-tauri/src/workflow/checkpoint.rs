//! Advisory locks distinguish a live queue from an interrupted run. A durable
//! publication intent is written BEFORE no-replace rename. An ambiguous item is
//! excluded from automatic selection even if the final rename never happened.
use super::*;
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    sync::Mutex,
};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub(super) struct Source {
    pub path: PathBuf,
    pub folder: PathBuf,
    pub identity: crate::rename::Identity,
    pub number: usize,
}
impl Source {
    pub fn new(path: PathBuf, folder: PathBuf) -> Result<Self> {
        let identity = crate::rename::identity(&path, false)?;
        Ok(Self {
            path,
            folder,
            identity,
            number: 0,
        })
    }
    pub fn verify(&self) -> Result<()> {
        ensure!(
            self.identity == crate::rename::identity(&self.path, false)?,
            "Input changed. Select it again."
        );
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
struct Manifest {
    plan: Plan,
    sources: Vec<Source>,
    destination: Option<PathBuf>,
    grouped: bool,
}
#[derive(Serialize)]
pub struct Review {
    pub id: String,
    pub plan: Plan,
    pub paths: Vec<PathBuf>,
    pub destination: Option<PathBuf>,
    pub skipped: usize,
}
#[derive(Debug)]
pub(super) struct Journal {
    pub id: String,
    pub plan: Plan,
    manifest: PathBuf,
    log: Mutex<File>,
    remove: AtomicBool,
}
fn root(config: &Path) -> PathBuf {
    config.join("pending-v1")
}
fn open(config: &Path, id: &str) -> Result<(PathBuf, File)> {
    ensure!(
        id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid recovery ID"
    );
    let manifest = root(config).join(id);
    let log = manifest.with_extension("claims");
    ensure!(!log.is_symlink(), "Invalid checkpoint");
    let file = File::options().read(true).write(true).open(log)?;
    file.try_lock().context("This batch is active")?;
    Ok((manifest, file))
}
fn read(path: &Path, log: &mut File) -> Result<(Manifest, usize)> {
    ensure!(
        !path.is_symlink() && path.metadata()?.len() <= 32 * 1024 * 1024,
        "Invalid checkpoint size"
    );
    let mut data: Manifest = serde_json::from_reader(std::io::BufReader::new(File::open(path)?))?;
    let mut bytes = vec![];
    log.take(4 * files::MAX_BATCH as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() % 4 == 0,
        "Incomplete checkpoint. Review outputs manually"
    );
    let claimed: std::collections::HashSet<usize> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| u32::from_le_bytes(*b) as usize)
        .collect();
    let total = data.sources.len();
    if data.grouped && !bytes.is_empty() {
        data.sources.clear()
    } else {
        data.sources.retain(|s| !claimed.contains(&s.number))
    }
    let skipped = total - data.sources.len();
    Ok((data, skipped))
}
pub fn review(config: &Path) -> Result<Vec<Review>> {
    let mut result = vec![];
    if !root(config).exists() {
        return Ok(result);
    }
    for entry in fs::read_dir(root(config))? {
        let id = entry?.file_name().to_string_lossy().into_owned();
        let Ok((path, mut file)) = open(config, &id) else {
            continue;
        };
        let (data, skipped) = read(&path, &mut file)?;
        result.push(Review {
            id,
            plan: data.plan,
            destination: data.destination,
            skipped,
            paths: data.sources.into_iter().map(|s| s.path).collect(),
        });
        if result.len() >= 4 {
            break;
        }
    }
    Ok(result)
}
pub fn discard(config: &Path, id: &str) -> Result<()> {
    let (manifest, _guard) = open(config, id)?;
    fs::remove_file(&manifest)?;
    fs::remove_file(manifest.with_extension("claims"))?;
    Ok(())
}
impl Journal {
    pub fn create(
        config: &Path,
        plan: Plan,
        sources: &mut [Source],
        destination: Option<PathBuf>,
        grouped: bool,
        resume: Option<&str>,
    ) -> Result<Self> {
        if let Some(id) = resume {
            let (manifest, mut log) = open(config, id)?;
            let (data, _) = read(&manifest, &mut log)?;
            ensure!(
                data.destination == destination
                    && data.grouped == grouped
                    && serde_json::to_vec(&data.plan)? == serde_json::to_vec(&plan)?,
                "Restore the original recipe and output folder"
            );
            ensure!(
                sources.len() == data.sources.len(),
                "Reselect all pending files"
            );
            for (s, old) in sources.iter_mut().zip(data.sources) {
                s.number = old.number;
                ensure!(
                    s == &old,
                    "Changed input or folder. Review and start a new batch"
                );
            }
            return Ok(Self {
                id: id.into(),
                plan,
                manifest,
                log: Mutex::new(log),
                remove: false.into(),
            });
        }
        for (i, s) in sources.iter_mut().enumerate() {
            s.number = i + 1
        }
        let dir = root(config);
        fs::create_dir_all(&dir)?;
        let mut random = [0u8; 16];
        getrandom::fill(&mut random)
            .map_err(|_| anyhow::anyhow!("Cannot create checkpoint identifier"))?;
        let id = format!("{:032x}", u128::from_le_bytes(random));
        let manifest = dir.join(&id);
        let mut staged = tempfile::NamedTempFile::new_in(&dir)?;
        {
            let mut writer = std::io::BufWriter::new(&mut staged);
            serde_json::to_writer(
                &mut writer,
                &Manifest {
                    plan: plan.clone(),
                    sources: sources.to_vec(),
                    destination,
                    grouped,
                },
            )?;
            writer.flush()?;
        }
        ensure!(
            staged.as_file().metadata()?.len() <= 32 * 1024 * 1024,
            "Selection paths exceed checkpoint limit"
        );
        staged.as_file().sync_all()?;
        let log = File::options()
            .create_new(true)
            .read(true)
            .write(true)
            .open(manifest.with_extension("claims"))?;
        log.try_lock()?;
        staged.persist_noclobber(&manifest)?;
        Ok(Self {
            id,
            plan,
            manifest,
            log: Mutex::new(log),
            remove: true.into(),
        })
    }
    pub fn claim(&self, number: usize) -> Result<()> {
        let mut log = self.log.lock().unwrap();
        // FlushFileBuffers needs write access on Windows. Seek under the
        // journal lock so a recovered log always retains earlier claims.
        log.seek(SeekFrom::End(0))?;
        log.write_all(&(number as u32).to_le_bytes())?;
        log.sync_data()?;
        Ok(())
    }
    pub fn accepted(&self) {
        self.remove
            .store(true, std::sync::atomic::Ordering::Release)
    }
}
impl Drop for Journal {
    fn drop(&mut self) {
        if self.remove.load(std::sync::atomic::Ordering::Acquire)
            && fs::remove_file(&self.manifest).is_ok()
        {
            let _ = fs::remove_file(self.manifest.with_extension("claims"));
        }
    }
}
