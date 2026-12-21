//! Pipe-only job protocol. The parent can interrupt even a decoder stalled inside a header.
#[path = "../../document-worker/src/file_protocol.rs"]
mod protocol;
use crate::processing::JobContext;
use anyhow::{bail, ensure, Context, Result};
pub use protocol::*;
use std::{
    io::{BufReader, BufWriter, Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::{atomic::Ordering, mpsc},
    time::{Duration, Instant},
};

pub fn call(
    source: &Path,
    destination: Option<&Path>,
    request: Request,
    ctx: &JobContext,
) -> Result<ResultData> {
    ctx.step(1)?;
    let input = Call {
        source: source.into(),
        destination: destination.map(Path::to_owned),
        request,
    };
    let bin = crate::media::runner::runtime()
        .join(format!("toolbox-documents{}", std::env::consts::EXE_SUFFIX));
    let mut cmd = Command::new(&bin);
    cmd.arg("--file-job")
        .current_dir(bin.parent().context("Invalid runtime")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd.spawn().context("Cannot start bundled file worker")?;
    let result = (|| -> Result<_> {
        #[cfg(windows)]
        let _group = crate::documents::job::attach(&child)?;
        let stdin = child.stdin.take().context("Missing input pipe")?;
        let stdout = child.stdout.take().context("Missing output pipe")?;
        let (send, recv) = mpsc::channel();
        let pipe = std::thread::Builder::new().spawn(move || -> Result<()> {
            {
                let mut out = BufWriter::new(stdin);
                serde_json::to_writer(&mut out, &input)?;
                out.flush()?;
            }
            let stream = BufReader::new(stdout).take(160 << 20);
            for m in serde_json::Deserializer::from_reader(stream).into_iter::<Message>() {
                if send.send(m?).is_err() {
                    break;
                }
            }
            Ok(())
        })?;
        let start = Instant::now();
        let answer = (|| -> Result<ResultData> {
            let mut result = None;
            loop {
                ensure!(!ctx.cancel.load(Ordering::Acquire), "Cancelled");
                ensure!(
                    start.elapsed() < Duration::from_secs(86400),
                    "File operation timed out"
                );
                match recv.recv_timeout(Duration::from_millis(35)) {
                    Ok(Message::Progress(percent)) => ctx.step(percent)?,
                    Ok(Message::Done(data)) => result = Some(data),
                    Ok(Message::Error(e)) => bail!("{e}"),
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            result.context("File worker failed. Check the format and resource limits")
        })();
        if answer.is_err() {
            let _ = child.kill();
        }
        let transfer = pipe
            .join()
            .map_err(|_| anyhow::anyhow!("Worker pipe failed"))?;
        let data = answer?;
        transfer?;
        ensure!(child.wait()?.success(), "File worker stopped unexpectedly");
        Ok(data)
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}
