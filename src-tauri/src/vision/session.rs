use super::models::Pack;
use crate::{media::runner::runtime, processing::JobContext};
use anyhow::{ensure, Context, Result};
use std::{
    io::{Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};

#[cfg(windows)]
const ORT: &str = "onnxruntime.dll";
#[cfg(target_os = "macos")]
const ORT: &str = "libonnxruntime.1.23.2.dylib";
#[cfg(target_os = "linux")]
const ORT: &str = "libonnxruntime.so.1.23.2";

// Only one reservation covers decode, inference and export, including preview.
// Keep the process for consecutive frames from this batch only. A competing
// batch evicts it. The last task reference tears it down even on cancellation.
static SLOT: Mutex<Option<Worker>> = Mutex::new(None);
#[derive(Default, Debug)]
pub struct Batch(AtomicBool);
impl Drop for Batch {
    fn drop(&mut self) {
        if self.0.load(Ordering::Acquire) {
            let mut slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
            if slot.as_ref().is_some_and(|w| w.owner == self.key()) {
                slot.take();
            }
        }
    }
}
impl Batch {
    fn key(&self) -> usize {
        std::ptr::from_ref(self) as usize
    }
    pub(super) fn reserve<T>(
        &self,
        model: &str,
        ctx: &JobContext,
        action: impl FnOnce(&mut Option<Worker>) -> Result<T>,
    ) -> Result<T> {
        let mut slot = loop {
            ctx.step(1)?;
            match SLOT.try_lock() {
                Ok(s) => break s,
                Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
                Err(_) => thread::sleep(Duration::from_millis(40)),
            }
        };
        if slot
            .as_ref()
            .is_some_and(|w| w.owner != self.key() || w.frames >= 32)
        {
            slot.take();
        }
        let mut system = sysinfo::System::new();
        system.refresh_memory();
        let mib: u64 = if model == "full" { 1536 } else { 1024 };
        ensure!(
            system.available_memory() >= mib * 1024 * 1024,
            "At least {mib} MiB of free memory is needed for vision processing"
        );
        self.0.store(true, Ordering::Release);
        let result = action(&mut slot);
        if result.is_err() {
            slot.take();
        }
        result
    }
}
pub(super) struct Worker {
    child: Child,
    owner: usize,
    frames: usize,
    model: &'static str,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Worker {
    fn start(pack: &Pack, owner: usize, dir: &Path, ctx: &JobContext) -> Result<Self> {
        let root = runtime();
        let path = root.join(format!("toolbox-vision{}", std::env::consts::EXE_SUFFIX));
        super::models::verify_engine(&path, env!("VISION_WORKER"))?;
        let mut cmd = Command::new(path);
        cmd.current_dir(&root)
            .arg(pack.language.unwrap_or("cutout"));
        if pack.language.is_none() {
            super::models::verify_engine(&root.join(ORT), env!("VISION_ORT"))?;
            cmd.arg(root.join(ORT));
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let data = pack.load(dir)?;
        let child = cmd
            .env_remove("TESSDATA_PREFIX")
            .env_remove("ORT_LOAD_CONFIG_FROM_MODEL")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("Reinstall the bundled vision worker")?;
        let mut worker = Self {
            child,
            owner,
            frames: 0,
            model: pack.id,
        };
        worker.exchange(ctx, &[data.len() as u32], &data, true)?;
        Ok(worker)
    }
    // The controller can kill a child even if the pipe writer or reader is blocked.
    fn exchange(
        &mut self,
        ctx: &JobContext,
        header: &[u32],
        bytes: &[u8],
        init: bool,
    ) -> Result<Vec<u8>> {
        let mut input = self.child.stdin.take().context("Worker closed")?;
        let mut output = self.child.stdout.take().context("Worker closed")?;
        let result = thread::scope(|scope| {
            let io = scope.spawn(|| -> Result<Vec<u8>> {
                for n in header {
                    input.write_all(&n.to_le_bytes())?;
                }
                input.write_all(bytes)?;
                input.flush()?;
                if init {
                    let mut ok = [0];
                    output.read_exact(&mut ok)?;
                    ensure!(ok == *b"V", "Worker protocol mismatch");
                    return Ok(vec![]);
                }
                let mut len = [0; 4];
                output.read_exact(&mut len)?;
                let n = u32::from_le_bytes(len);
                ensure!(n <= 2_000_000, "Worker response too large");
                let mut reply = vec![0; n as usize];
                output.read_exact(&mut reply)?;
                Ok(reply)
            });
            let start = Instant::now();
            while !io.is_finished() {
                if ctx.cancel.load(Ordering::Acquire) || start.elapsed().as_secs() > 120 {
                    let _ = self.child.kill();
                    anyhow::bail!("Vision processing cancelled or timed out")
                }
                thread::sleep(Duration::from_millis(10));
            }
            io.join()
                .map_err(|_| anyhow::anyhow!("Worker communication failed"))?
        })?;
        self.child.stdin = Some(input);
        self.child.stdout = Some(output);
        Ok(result)
    }
}
pub(super) fn infer(
    edit: &super::Edit,
    slot: &mut Option<Worker>,
    frame: image::RgbImage,
    ctx: &JobContext,
) -> Result<Vec<u8>> {
    let pack = super::models::pack(&edit.model)?;
    if slot
        .as_ref()
        .is_none_or(|w| w.model != pack.id || w.frames >= 32)
    {
        slot.take();
        *slot = Some(Worker::start(pack, edit.batch.key(), &edit.dir, ctx)?);
    }
    let worker = slot.as_mut().unwrap();
    worker.frames += 1;
    worker.exchange(
        ctx,
        &[frame.width(), frame.height(), edit.flags.into()],
        frame.as_raw(),
        false,
    )
}
