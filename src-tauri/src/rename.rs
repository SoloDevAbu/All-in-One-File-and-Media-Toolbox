//! Durable, no-replace two-pass renaming. The renderer can request rules, never target paths.
use crate::{
    files::{validate, MAX_BATCH},
    portable::{key, move_new, valid},
    processing::{JobContext, Processor},
};
use anyhow::{bail, ensure, Context, Result};
use regex_lite::Regex;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};
use tempfile::NamedTempFile;

#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Rule {
    pub kind: String,
    pub text: String,
    pub replacement: String,
    pub start: i64,
    pub step: i64,
    pub pad: usize,
}
fn title(s: &str) -> String {
    let mut it = s.chars();
    it.next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default()
        + &it.as_str().to_lowercase()
}
fn number(r: &Rule, i: usize) -> Result<String> {
    let n = r
        .step
        .checked_mul(i as i64)
        .and_then(|v| v.checked_add(r.start))
        .context("Number too large")?;
    Ok(format!("{n:0width$}", width = r.pad))
}
struct Compiled<'a> {
    r: &'a Rule,
    regex: Option<Regex>,
}
impl<'a> Compiled<'a> {
    fn new(r: &'a Rule) -> Result<Self> {
        ensure!(
            r.pad <= 18 && r.text.len() <= 256 && r.replacement.len() <= 256,
            "Rule is too long"
        );
        let regex = if r.kind == "regex" {
            ensure!(!r.text.is_empty(), "Enter a pattern");
            Some(
                regex_lite::RegexBuilder::new(&r.text)
                    .size_limit(128 << 10)
                    .build()?,
            )
        } else {
            None
        };
        Ok(Self { r, regex })
    }
}
fn propose(name: &str, i: usize, modified: SystemTime, rules: &[Compiled]) -> Result<String> {
    let (stem, ext) = name
        .rsplit_once('.')
        .filter(|(s, _)| !s.is_empty())
        .unwrap_or((name, ""));
    let mut s = stem.to_owned();
    let mut ext = ext.to_owned();
    for c in rules {
        let r = c.r;
        let a = r.text.as_str();
        let words = || {
            s.split(|ch: char| !ch.is_alphanumeric())
                .filter(|w| !w.is_empty())
        };
        s = match r.kind.as_str() {
            "prefix" => format!("{a}{s}"),
            "suffix" => format!("{s}{a}"),
            "replace" | "remove" => {
                ensure!(!a.is_empty(), "Enter text to find");
                s.replace(
                    a,
                    if r.kind == "remove" {
                        ""
                    } else {
                        &r.replacement
                    },
                )
            }
            "characters" => s.chars().filter(|v| !a.contains(*v)).collect(),
            "regex" => c
                .regex
                .as_ref()
                .unwrap()
                .replace_all(&s, r.replacement.as_str())
                .into_owned(),
            "number" => format!("{s}{a}{}", number(r, i)?),
            "upper" => s.to_uppercase(),
            "lower" => s.to_lowercase(),
            "title" => s
                .split_whitespace()
                .map(title)
                .collect::<Vec<_>>()
                .join(" "),
            "sentence" => title(&s),
            "snake" | "kebab" => words()
                .map(str::to_lowercase)
                .collect::<Vec<_>>()
                .join(if r.kind == "snake" { "_" } else { "-" }),
            "camel" => words()
                .enumerate()
                .map(|(j, w)| if j == 0 { w.to_lowercase() } else { title(w) })
                .collect(),
            "extension" => {
                ext = a.trim_start_matches('.').to_owned();
                s
            }
            "template" | "date" | "timestamp" => {
                let dt = time::OffsetDateTime::from(modified);
                let date = dt.date().to_string();
                let timestamp = format!(
                    "{date}_{:02}{:02}{:02}",
                    dt.hour(),
                    dt.minute(),
                    dt.second()
                );
                match r.kind.as_str() {
                    "date" => format!("{s}_{date}"),
                    "timestamp" => format!("{s}_{timestamp}"),
                    _ => {
                        // One pass. Never interpret inserted filenames as expressions.
                        let mut out = String::new();
                        let mut rest = a;
                        while let Some((before, after)) = rest.split_once('{') {
                            out += before;
                            let (field, next) =
                                after.split_once('}').context("Unclosed template field")?;
                            let num = number(r, i)?;
                            out += match field {
                                "name" => &s,
                                "original" => stem,
                                "date" => &date,
                                "time" => &timestamp,
                                "n" => &num,
                                _ => bail!("Unknown template field"),
                            };
                            rest = next;
                        }
                        out + rest
                    }
                }
            }
            _ => bail!("Unknown rule"),
        };
        ensure!(s.len() <= 255, "Name is too long");
    }
    ensure!(!s.is_empty(), "Empty filename");
    if !ext.is_empty() {
        s.push('.');
        s += &ext;
    }
    valid(&s)?;
    Ok(s)
}
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub(crate) struct Identity {
    volume: u64,
    id: u64,
    pub(crate) bytes: u64,
    modified: SystemTime,
}
fn identify(p: &Path) -> Result<Identity> {
    identity(p, true)
}
pub(crate) fn identity(p: &Path, rename: bool) -> Result<Identity> {
    validate(p, false)?;
    let f = File::open(p)?;
    let m = f.metadata()?;
    ensure!(!rename || !m.permissions().readonly(), "Read-only file");
    #[cfg(unix)]
    let (volume, id, links) = {
        use std::os::unix::fs::MetadataExt;
        (m.dev(), m.ino(), m.nlink())
    };
    #[cfg(windows)]
    let (volume, id, links) = {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: f owns a live handle and info is valid writable storage.
        if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        (
            info.dwVolumeSerialNumber as u64,
            ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64,
            info.nNumberOfLinks,
        )
    };
    ensure!(!rename || links == 1, "Multiple hard links are unsupported");
    Ok(Identity {
        volume,
        id,
        bytes: m.len(),
        modified: m.modified()?,
    })
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Change {
    from: PathBuf,
    to: PathBuf,
    temp: PathBuf,
    identity: Identity,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Journal {
    pub id: String,
    pub complete: bool,
    moves: Vec<Change>,
}
#[derive(Serialize, Clone, Debug)]
pub struct Row {
    pub path: PathBuf,
    pub before: String,
    pub after: String,
    pub error: String,
}
pub struct Preview {
    pub rows: Vec<Row>,
    pub journal: Journal,
    pub conflicts: usize,
}
fn token() -> Result<String> {
    let mut b = [0; 16];
    getrandom::fill(&mut b).map_err(|_| anyhow::anyhow!("Cannot reserve temporary names"))?;
    Ok(format!("{:032x}", u128::from_le_bytes(b)))
}
fn leaf(p: &Path) -> Result<&str> {
    p.file_name()
        .and_then(|n| n.to_str())
        .context("Invalid filename")
}
fn folded(p: &Path) -> Result<PathBuf> {
    Ok(p.with_file_name(key(leaf(p)?)))
}
// Scoped to one open preview. Only carry forward file identities on rule edits.
// Destination conflicts are always rescanned and execution reopens every source.
#[derive(Default)]
pub struct PreviewCache(HashMap<PathBuf, Identity>);
pub fn preview(
    paths: Vec<PathBuf>,
    rules: &[Rule],
    sort: &str,
    ctx: &JobContext,
) -> Result<Preview> {
    preview_incremental(paths, rules, sort, ctx, &mut PreviewCache::default())
}
pub fn preview_incremental(
    mut paths: Vec<PathBuf>,
    rules: &[Rule],
    sort: &str,
    ctx: &JobContext,
    cache: &mut PreviewCache,
) -> Result<Preview> {
    ensure!(
        !paths.is_empty() && paths.len() <= MAX_BATCH && !rules.is_empty() && rules.len() <= 32,
        "Select files and up to 32 rules"
    );
    let compiled = rules
        .iter()
        .map(Compiled::new)
        .collect::<Result<Vec<_>>>()?;
    paths.sort();
    ensure!(!paths.windows(2).any(|w| w[0] == w[1]), "Duplicate source");
    match sort {
        "name" | "reverse" => {
            paths.sort_by_cached_key(|p| {
                key(p
                    .file_name()
                    .unwrap_or_default()
                    .to_str()
                    .unwrap_or_default())
            });
            if sort == "reverse" {
                paths.reverse();
            }
        }
        "path" => (),
        _ => bail!("Unknown sort order"),
    }
    let sources: HashSet<_> = paths.iter().cloned().collect();
    cache.0.retain(|path, _| sources.contains(path));
    let mut rows = Vec::new();
    let mut journal = Journal {
        id: token()?,
        ..Default::default()
    };
    let mut destinations = HashMap::<PathBuf, usize>::new();
    for (i, p) in paths.into_iter().enumerate() {
        ctx.step(1)?;
        let mut row = Row {
            before: leaf(&p)?.into(),
            after: String::new(),
            path: p.clone(),
            error: String::new(),
        };
        let result = (|| -> Result<()> {
            let identity = if let Some(cached) = cache.0.get(&p) {
                cached.clone()
            } else {
                let fresh = identify(&p)?;
                cache.0.insert(p.clone(), fresh.clone());
                fresh
            };
            row.after = propose(&row.before, i, identity.modified, &compiled)?;
            let to = p.with_file_name(&row.after);
            if let Some(other) = destinations.insert(folded(&to)?, i) {
                let prev: &mut Row = &mut rows[other];
                prev.error = "Duplicate destination".into();
                bail!("Duplicate destination")
            }
            if p != to {
                let temp = p.with_file_name(format!(".toolbox-{}-{i}", journal.id));
                journal.moves.push(Change {
                    from: p.clone(),
                    to,
                    temp,
                    identity,
                });
            }
            Ok(())
        })();
        if let Err(e) = result {
            row.error = e.to_string();
        }
        rows.push(row);
    }
    for dir in sources
        .iter()
        .filter_map(|p| p.parent())
        .collect::<HashSet<_>>()
    {
        for child in fs::read_dir(dir)? {
            ctx.step(1)?;
            let path = child?.path();
            if !sources.contains(&path) {
                if let Ok(k) = folded(&path) {
                    if let Some(i) = destinations.get(&k) {
                        rows[*i].error = "Name already in use".into();
                    }
                }
            }
        }
    }
    let conflicts = rows.iter().filter(|r| !r.error.is_empty()).count();
    Ok(Preview {
        rows,
        journal,
        conflicts,
    })
}

impl Journal {
    pub fn count(&self) -> usize {
        self.moves.len()
    }
    pub fn first(&self) -> Option<&Path> {
        self.moves.first().map(|m| m.from.as_path())
    }
    pub fn load(path: &Path) -> Result<Option<Self>> {
        if !path.try_exists()? {
            return Ok(None);
        }
        ensure!(
            path.symlink_metadata()?.is_file() && path.metadata()?.len() < 128 << 20,
            "Invalid recovery file"
        );
        let j: Self = serde_json::from_reader(std::io::BufReader::new(File::open(path)?))?;
        ensure!(
            j.id.len() == 32
                && j.id.bytes().all(|c| c.is_ascii_hexdigit())
                && (1..=MAX_BATCH).contains(&j.count()),
            "Invalid recovery data"
        );
        for c in &j.moves {
            ensure!(
                c.from.parent() == c.to.parent()
                    && c.to.parent() == c.temp.parent()
                    && leaf(&c.temp)?.starts_with(&format!(".toolbox-{}-", j.id)),
                "Invalid recovery path"
            );
            valid(leaf(&c.to)?)?;
        }
        Ok(Some(j))
    }
    fn save(&self, path: &Path) -> Result<()> {
        let mut temp = NamedTempFile::new_in(path.parent().context("Missing journal directory")?)?;
        {
            let mut w = std::io::BufWriter::new(&mut temp);
            serde_json::to_writer(&mut w, self)?;
            std::io::Write::flush(&mut w)?;
        }
        temp.as_file().sync_all()?;
        temp.persist(path)?;
        #[cfg(unix)]
        File::open(path.parent().unwrap())?.sync_all()?;
        Ok(())
    }
    fn restore(&self, path: &Path) -> Result<()> {
        // Reconstruct progress by identity. Preflight the entire recovery before moving anything.
        let mut found = Vec::new();
        for c in &self.moves {
            let candidates = if self.complete {
                vec![&c.to]
            } else {
                vec![&c.temp, &c.to, &c.from]
            };
            let actual = candidates
                .into_iter()
                .find(|p| identify(p).is_ok_and(|id| id == c.identity))
                .context("File changed or missing. No automatic recovery")?;
            found.push(actual.clone());
        }
        let occupied = found.iter().cloned().collect::<HashSet<_>>();
        for c in &self.moves {
            for p in [&c.from, &c.temp] {
                ensure!(
                    occupied.contains(p)
                        || !p.try_exists()?
                        || occupied
                            .iter()
                            .any(|q| same_file::is_same_file(q, p).unwrap_or(false)),
                    "Recovery blocked by {}",
                    p.display()
                );
            }
        }
        let mut pending = self.clone();
        pending.complete = false;
        pending.save(path)?;
        for (p, c) in found.iter().zip(&self.moves) {
            if p != &c.temp && p != &c.from {
                relocate(p, &c.temp, &c.identity)?;
            }
        }
        for (p, c) in found.iter().zip(&self.moves) {
            if p != &c.from {
                relocate(&c.temp, &c.from, &c.identity)?;
            }
        }
        fs::remove_file(path)?;
        Ok(())
    }
    fn apply(&self, path: &Path, ctx: &JobContext) -> Result<()> {
        let n = self.count();
        ensure!(n > 0, "Nothing would change");
        ensure!(
            Self::load(path)?.is_none_or(|v| v.complete),
            "Recover the interrupted operation first"
        );
        let sources: HashSet<_> = self.moves.iter().map(|c| &c.from).collect();
        for c in &self.moves {
            ctx.step(1)?;
            ensure!(
                identify(&c.from)? == c.identity && !c.temp.try_exists()?,
                "Source changed since preview"
            );
            if !sources.contains(&c.to) && c.to.try_exists()? {
                ensure!(
                    same_file::is_same_file(&c.from, &c.to)?,
                    "Destination appeared after preview"
                );
            }
        }
        // A destination may have appeared with a different case or normalization.
        let targets = self
            .moves
            .iter()
            .map(|c| folded(&c.to))
            .collect::<Result<HashSet<_>>>()?;
        let reserved = [folded(path)?, folded(&path.with_extension("lock"))?];
        ensure!(
            targets.is_disjoint(&reserved.into_iter().collect()),
            "Name reserved for recovery"
        );
        for parent in self
            .moves
            .iter()
            .filter_map(|c| c.from.parent())
            .collect::<HashSet<_>>()
        {
            for item in fs::read_dir(parent)? {
                ctx.step(1)?;
                let p = item?.path();
                if !sources.contains(&p) && folded(&p).is_ok_and(|k| targets.contains(&k)) {
                    bail!("Destination changed after preview");
                }
            }
        }
        self.save(path)?;
        let execute = (|| -> Result<()> {
            for (pass, percent) in [(false, 2), (true, 49)] {
                for (i, c) in self.moves.iter().enumerate() {
                    ctx.step(percent + (i * 47 / n) as u8)?;
                    let (a, b) = if pass {
                        (&c.temp, &c.to)
                    } else {
                        (&c.from, &c.temp)
                    };
                    relocate(a, b, &c.identity)?;
                }
            }
            let mut done = self.clone();
            done.complete = true;
            done.save(path)
        })();
        if let Err(e) = execute {
            match self.restore(path) {
                Ok(()) => bail!("{e}. Rolled back"),
                Err(err) => bail!("Recovery required. {e}. {err}"),
            }
        }
        Ok(())
    }
}
fn relocate(a: &Path, b: &Path, id: &Identity) -> Result<()> {
    ensure!(&identify(a)? == id, "Source changed");
    move_new(a, b).with_context(|| format!("Cannot rename {}", a.display()))
}
#[derive(Clone, Default, Debug)]
pub struct Transaction {
    pub journal: Arc<Journal>,
    pub path: PathBuf,
    pub undo: bool,
}
impl Processor for Transaction {
    fn run(&self, _: &Path, ctx: &JobContext, _: Option<&mut NamedTempFile>) -> Result<String> {
        let _lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.path.with_extension("lock"))?;
        fs2::FileExt::try_lock_exclusive(&_lock).context("Another rename is active")?;
        if self.undo {
            let actual = Journal::load(&self.path)?.context("No rename to undo")?;
            ensure!(self.journal.id == actual.id, "Recovery journal changed");
            actual.restore(&self.path)?;
        } else {
            self.journal.apply(&self.path, ctx)?;
        }
        Ok(format!(
            "{} filenames {}",
            self.journal.count(),
            if self.undo { "restored" } else { "updated" }
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    fn fixture() -> Result<(tempfile::TempDir, Vec<PathBuf>, PathBuf)> {
        let folder = tempfile::tempdir()?;
        let root = folder.path().canonicalize()?;
        let paths = vec![root.join("1.txt"), root.join("2.txt")];
        fs::write(&paths[0], "first")?;
        fs::write(&paths[1], "second")?;
        Ok((folder, paths, root.join("journal.json")))
    }
    fn rule(kind: &str, text: &str) -> Rule {
        Rule {
            kind: kind.into(),
            text: text.into(),
            start: 1,
            step: 1,
            ..Default::default()
        }
    }
    fn ctx() -> JobContext<'static> {
        static CANCEL: AtomicBool = AtomicBool::new(false);
        JobContext {
            cancel: &CANCEL,
            progress: &|_| {},
        }
    }
    #[test]
    fn swap_undo_and_external_edits() -> Result<()> {
        let (_dir, p, j) = fixture()?;
        let plan = preview(p.clone(), &[rule("template", "{n}")], "reverse", &ctx())?;
        assert_eq!(plan.conflicts, 0);
        plan.journal.apply(&j, &ctx())?;
        assert_eq!(fs::read(&p[0])?, b"second");
        Journal::load(&j)?.unwrap().restore(&j)?;
        assert_eq!(fs::read(&p[0])?, b"first");
        plan.journal.apply(&j, &ctx())?;
        fs::write(&p[1], "external edits")?;
        assert!(Journal::load(&j)?.unwrap().restore(&j).is_err());
        assert_eq!(fs::read(&p[1])?, b"external edits");
        Ok(())
    }
    #[test]
    fn collisions_names_and_rule_order() -> Result<()> {
        let (_dir, p, _) = fixture()?;
        for text in ["CON", "../outside", "trailing.", "duplicate", "a:b"] {
            let plan = preview(
                p.clone(),
                &[rule("template", text), rule("extension", "")],
                "path",
                &ctx(),
            )?;
            assert_eq!(plan.conflicts, 2, "{text}");
        }
        fs::write(p[0].with_file_name("É1.txt"), "occupied")?;
        assert_eq!(
            preview(p.clone(), &[rule("prefix", "e\u{301}")], "name", &ctx())?.conflicts,
            1
        );
        let mut re = rule("regex", "([0-9])");
        re.replacement = "v$1".into();
        let mut num = rule("number", "-");
        num.pad = 3;
        num.step = 2;
        let plan = preview(p, &[re, rule("upper", ""), num], "name", &ctx())?;
        assert_eq!(plan.rows[1].after, "V2-003.txt");
        Ok(())
    }
    #[test]
    fn interrupted_staging_and_cancellation() -> Result<()> {
        let (_dir, p, j) = fixture()?;
        let plan = preview(p.clone(), &[rule("prefix", "test-")], "name", &ctx())?.journal;
        plan.save(&j)?;
        let c = &plan.moves[0];
        move_new(&c.from, &c.temp)?;
        Journal::load(&j)?.unwrap().restore(&j)?;
        assert_eq!(fs::read(&p[0])?, b"first");
        let stop = AtomicBool::new(false);
        let result = plan.apply(
            &j,
            &JobContext {
                cancel: &stop,
                progress: &|v| {
                    if v >= 49 {
                        stop.store(true, Ordering::Release);
                    }
                },
            },
        );
        assert!(result.is_err() && !j.exists() && p.iter().all(|f| f.exists()));
        fs::write(&c.to, "newcomer")?;
        assert!(plan.apply(&j, &ctx()).is_err());
        assert_eq!(fs::read(&c.to)?, b"newcomer");
        Ok(())
    }
    #[test]
    fn permission_conflict() -> Result<()> {
        let (_dir, p, _) = fixture()?;
        let orig = p[0].metadata()?.permissions();
        let mut readonly = orig.clone();
        readonly.set_readonly(true);
        fs::set_permissions(&p[0], readonly)?;
        let result = preview(p.clone(), &[rule("prefix", "x")], "path", &ctx());
        fs::set_permissions(&p[0], orig)?;
        assert_eq!(result?.conflicts, 1);
        Ok(())
    }
    #[cfg(windows)]
    #[test]
    fn locked_after_preview() -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let (_dir, p, j) = fixture()?;
        let plan = preview(p.clone(), &[rule("prefix", "x")], "path", &ctx())?.journal;
        let _lock = File::options().read(true).share_mode(0).open(&p[0])?;
        assert!(plan.apply(&j, &ctx()).is_err());
        Ok(())
    }
}
