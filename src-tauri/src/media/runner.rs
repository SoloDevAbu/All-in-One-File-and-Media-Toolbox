use crate::processing::JobContext;
use anyhow::{bail, ensure, Context, Result};
use std::{
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

/// Never resolve executables through PATH, the current directory or the webview.
pub fn runtime() -> PathBuf {
    let exe = std::env::current_exe().expect("Executable path");
    let parent = exe.parent().unwrap();
    if cfg!(debug_assertions)
        || cfg!(feature = "native-smoke")
        || parent.ends_with("examples")
        || parent.ends_with("deps")
    {
        return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("runtime");
    }
    if cfg!(target_os = "macos") {
        parent.join("../Resources/runtime")
    } else {
        parent.join("runtime")
    }
}
pub fn command(probe: bool) -> Command {
    let dir = runtime();
    let name = if probe { "ffprobe" } else { "ffmpeg" };
    let mut cmd = Command::new(dir.join(format!("{}{}", name, std::env::consts::EXE_SUFFIX)));
    cmd.env_remove("FFREPORT").current_dir(&dir);
    #[cfg(target_os = "linux")]
    cmd.env("LD_LIBRARY_PATH", &dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.args(["-hide_banner", "-v", "error", "-max_alloc", "536870912"]);
    if !probe {
        cmd.args([
            "-nostdin",
            "-y",
            "-filter_threads",
            "1",
            "-filter_complex_threads",
            "1",
            "-progress",
            "pipe:1",
            "-nostats",
        ]);
    }
    cmd
}
pub fn input(cmd: &mut Command, path: &Path, threads: u8) {
    cmd.args([
        "-protocol_whitelist",
        "file",
        "-threads",
        &threads.to_string(),
        "-max_pixels",
        "36000000",
        "-i",
    ])
    .arg(path);
}
fn bounded(mut reader: impl Read, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .by_ref()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    std::io::copy(&mut reader, &mut std::io::sink())?;
    Ok(bytes)
}
pub fn check_space(available: u64, requested: u64) -> Result<()> {
    ensure!(
        available > requested.saturating_add(8 * 1024 * 1024),
        "Insufficient disk space for this export"
    );
    Ok(())
}
#[test]
fn reserves_disk_headroom() {
    assert!(check_space(8 * 1024 * 1024, 0).is_err());
    assert!(check_space(10 * 1024 * 1024, 3 * 1024 * 1024).is_err());
    assert!(check_space(10 * 1024 * 1024, 1024).is_ok());
}
pub fn run(cmd: Command, ctx: &JobContext, duration: f64, limit: u64) -> Result<Vec<u8>> {
    run_guarded(cmd, ctx, duration, limit, None)
}
pub fn run_guarded(
    mut cmd: Command,
    ctx: &JobContext,
    duration: f64,
    limit: u64,
    destination: Option<&Path>,
) -> Result<Vec<u8>> {
    ctx.step(2)?;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Cannot start the bundled media engine")?;
    let stderr = child.stderr.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let time = Arc::new(AtomicU64::new(0));
    let update = time.clone();
    let err = thread::spawn(move || bounded(stderr, 4096));
    let out = thread::spawn(move || {
        if duration == 0. {
            return bounded(stdout, 512 * 1024);
        }
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(value) = line
                .strip_prefix("out_time_us=")
                .and_then(|v| v.parse().ok())
            {
                update.store(value, Ordering::Relaxed);
            }
        }
        Ok(vec![])
    });
    let started = Instant::now();
    let mut progress = 2;
    // Fast probes often finish within a few milliseconds. Back off for long jobs.
    let mut interval = Duration::from_millis(4);
    let mut checked = Instant::now();
    let status = loop {
        if let Some(dir) = destination {
            if checked.elapsed() >= Duration::from_millis(500) {
                if let Err(e) = fs2::available_space(dir)
                    .map_err(anyhow::Error::from)
                    .and_then(|n| check_space(n, 0))
                {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out.join();
                    let _ = err.join();
                    return Err(e);
                }
                checked = Instant::now();
            }
        }
        if ctx.cancel.load(Ordering::Acquire) || started.elapsed().as_secs() > limit {
            let _ = child.kill();
            let _ = child.wait();
            let _ = out.join();
            let _ = err.join();
            if ctx.cancel.load(Ordering::Acquire) {
                bail!("Cancelled")
            }
            bail!("Media operation exceeded its time limit")
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.into());
            }
        }
        if duration > 0. {
            let next =
                3 + ((time.load(Ordering::Relaxed) as f64 / 1e6 / duration * 90.).min(90.) as u8);
            if next > progress {
                progress = next;
                (ctx.progress)(next);
            }
        }
        thread::sleep(interval);
        interval = (interval * 2).min(Duration::from_millis(25));
    };
    let errors = err
        .join()
        .map_err(|_| anyhow::anyhow!("Media diagnostic read failed"))??;
    let output = out
        .join()
        .map_err(|_| anyhow::anyhow!("Media output read failed"))??;
    ensure!(
        status.success(),
        "Media engine failed ({status}) {}",
        String::from_utf8_lossy(&errors).trim()
    );
    ensure!(output.len() <= 512 * 1024, "Too many streams");
    Ok(output)
}
