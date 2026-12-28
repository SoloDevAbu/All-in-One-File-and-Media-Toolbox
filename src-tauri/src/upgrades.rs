//! App updates are separate from the queue's "updates" event buffer.
//! Only public metadata crosses into the WebView. No network on initialization.
use crate::{desktop, Workspace};
use anyhow::{bail, ensure, Result};
use reqwest::{
    blocking::{Client, Response},
    redirect::Policy,
    Url,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Updater, UpdaterExt};
use zeroize::Zeroizing;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const PRODUCT: &str = "com.solodevabu.toolbox";
const TARGET: &str = if cfg!(windows) {
    "windows-x86_64"
} else {
    "darwin-aarch64"
};
const LIMIT: usize = 400 * 1024 * 1024;

#[derive(Default)]
pub struct Session(Mutex<Option<Release>>);

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Release {
    product: String,
    target: String,
    version: String,
    notes: String,
    bytes: usize,
    sha256: String,
    signature: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    url: String,
    expires: u64,
}

struct Distribution {
    base: Url,
    download: Url,
    public_key: String,
}

fn endpoint(value: &str) -> Result<Url> {
    let u = Url::parse(value).map_err(|_| anyhow::anyhow!("Invalid update address"))?;
    ensure!(
        (u.scheme() == "https"
            || (cfg!(test) && u.scheme() == "http" && u.host_str() == Some("127.0.0.1")))
            && u.username().is_empty()
            && u.password().is_none()
            && u.fragment().is_none(),
        "Untrusted update address"
    );
    Ok(u)
}
pub fn install(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    if Distribution::configured().is_some() {
        builder
            .plugin(tauri_plugin_updater::Builder::new().build())
            .manage(Session::default())
    } else {
        builder
    }
}

impl Distribution {
    fn configured() -> Option<Self> {
        if !cfg!(any(
            all(windows, target_arch = "x86_64"),
            all(target_os = "macos", target_arch = "aarch64")
        )) {
            return None;
        }
        let base = endpoint(option_env!("TOOLBOX_UPDATE_BASE")?).ok()?;
        let download =
            endpoint(option_env!("TOOLBOX_DOWNLOAD_ORIGIN").unwrap_or(base.as_str())).ok()?;
        let key = option_env!("TOOLBOX_UPDATE_PUBLIC_KEY")?.trim();
        if key.is_empty()
            || !base.path().ends_with('/')
            || base.query().is_some()
            || download.query().is_some()
        {
            return None;
        }
        Some(Self {
            base,
            download,
            public_key: key.into(),
        })
    }
    fn client(&self) -> Result<Client> {
        Client::builder()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(600))
            .build()
            .map_err(|_| anyhow::anyhow!("Cannot initialize secure updates"))
    }
    fn check(&self, client: &Client) -> Result<Option<Release>> {
        let mut url = self.base.join("latest")?;
        url.query_pairs_mut().extend_pairs([
            ("product", PRODUCT),
            ("target", TARGET),
            ("current", VERSION),
        ]);
        let response = client
            .get(url)
            .timeout(Duration::from_secs(20))
            .send()
            .map_err(|_| anyhow::anyhow!("Cannot reach the update service. Try later."))?;
        if response.status().as_u16() == 204 {
            return Ok(None);
        }
        let r: Release = small(response)?;
        ensure!(
            r.target == TARGET
                && r.product == PRODUCT
                && r.notes.len() <= 16384
                && r.signature.len() <= 2048
                && (1..=LIMIT).contains(&r.bytes)
                && r.sha256.len() == 64
                && r.sha256.bytes().all(|c| c.is_ascii_hexdigit()),
            "Incompatible update"
        );
        let next = semver::Version::parse(&r.version)?;
        ensure!(
            next.pre.is_empty() && next.build.is_empty(),
            "Not a stable release"
        );
        Ok((next > semver::Version::parse(VERSION)?).then_some(r))
    }
    fn download(
        &self,
        client: &Client,
        release: &Release,
        token: &str,
        mut progress: impl FnMut(u8),
    ) -> Result<Vec<u8>> {
        ensure!(
            token.len() <= 2048 && token.bytes().all(|c| c.is_ascii_graphic()),
            "Invalid update pass"
        );
        let mut request=client.post(self.base.join("authorize")?).timeout(Duration::from_secs(20))
            .json(&json!({"product":PRODUCT,"target":TARGET,"version":release.version,"sha256":release.sha256}));
        if !token.is_empty() {
            request = request.bearer_auth(token)
        }
        let grant: Grant = small(
            request
                .send()
                .map_err(|_| anyhow::anyhow!("Authorization unavailable"))?,
        )?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let url = endpoint(&grant.url)?;
        ensure!(
            url.origin() == self.download.origin()
                && grant.expires > now
                && grant.expires <= now + 900,
            "Invalid or expired download grant"
        );
        // Never forward the entitlement token to object storage or redirects.
        let mut response = client
            .get(url)
            .send()
            .map_err(|_| anyhow::anyhow!("Download unavailable"))?;
        ensure!(
            response.status().as_u16() == 200
                && response.content_length() == Some(release.bytes as u64),
            "Unexpected package length or expired grant"
        );
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(release.bytes)
            .map_err(|_| anyhow::anyhow!("Not enough memory for update"))?;
        let mut chunk = [0u8; 65536];
        let mut last = 0;
        loop {
            let n = response
                .read(&mut chunk)
                .map_err(|_| anyhow::anyhow!("Download interrupted. Retry to start again."))?;
            if n == 0 {
                break;
            }
            ensure!(bytes.len() + n <= release.bytes, "Oversized update");
            bytes.extend_from_slice(&chunk[..n]);
            let percent = (bytes.len() * 100 / release.bytes) as u8;
            if percent != last {
                progress(percent);
                last = percent
            }
        }
        ensure!(
            bytes.len() == release.bytes && digest(&bytes) == release.sha256,
            "Incomplete or corrupt package"
        );
        Ok(bytes)
    }
    fn updater<R: tauri::Runtime>(&self, app: &AppHandle<R>) -> Result<Updater> {
        Ok(app
            .updater_builder()
            .endpoints(vec![self.base.clone()])?
            .pubkey(&self.public_key)
            .build()?)
    }
}

fn digest(bytes: &[u8]) -> String {
    use std::fmt::Write;
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut out, b| {
            write!(out, "{b:02x}").unwrap();
            out
        })
}

fn small<T: serde::de::DeserializeOwned>(response: Response) -> Result<T> {
    match response.status().as_u16() {
        200 => (),
        401 | 403 => bail!("Update access denied. Request a new pass from your seller."),
        _ => bail!("Update service unavailable"),
    }
    let mut data = Vec::new();
    response.take(32769).read_to_end(&mut data)?;
    ensure!(data.len() <= 32768, "Oversized update response");
    serde_json::from_slice(&data).map_err(|_| anyhow::anyhow!("Invalid update response"))
}

fn verified(
    updater: &Updater,
    release: &Release,
    base: &Url,
    data: &[u8],
) -> Result<tauri_plugin_updater::Update> {
    // The grant URL is intentionally never restored, cached, or logged.
    let update = updater
        .restore_update(
            json!({"version":release.version,"signature":release.signature,"url":base.as_str()}),
        )?
        .ok_or_else(|| anyhow::anyhow!("Update is no longer newer"))?;
    update
        .verify(data)
        .map_err(|_| anyhow::anyhow!("Package signature or signed version is invalid"))?;
    Ok(update)
}

#[tauri::command]
pub async fn upgrade(
    app: AppHandle,
    action: String,
    version: Option<String>,
    pass: Option<String>,
    progress: tauri::ipc::Channel<u8>,
) -> Result<Value, String> {
    let pass = Zeroizing::new(pass.unwrap_or_default());
    tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
        let settings = Distribution::configured();
        if action == "status" {
            return Ok(
                json!({"current":VERSION,"host":settings.as_ref().and_then(|s|s.base.host_str())}),
            );
        }
        let dist = settings.ok_or_else(|| anyhow::anyhow!("No update provider configured"))?;
        let session = app.state::<Session>();
        let mut offer = session
            .0
            .try_lock()
            .map_err(|_| anyhow::anyhow!("Update already in progress"))?;
        let client = dist.client()?;
        if action == "check" {
            *offer = None;
            *offer = dist.check(&client)?;
            return Ok(offer
                .as_ref()
                .map(|r| json!({"version":r.version,"notes":r.notes,"bytes":r.bytes}))
                .unwrap_or(Value::Null));
        }
        ensure!(action == "install", "Unknown update action");
        let r = offer
            .as_ref()
            .filter(|r| Some(&r.version) == version.as_ref())
            .ok_or_else(|| anyhow::anyhow!("Check for updates again"))?;
        let ws = app.state::<Workspace>();
        let epoch = ws.queue.idle_epoch()?;
        ensure!(
            !desktop::running(&app) && ws.updates.lock().unwrap().len() == 0,
            "Finish pending work before updating"
        );
        let bytes = dist.download(&client, r, &pass, |pct| {
            let _ = progress.send(pct);
        })?;
        drop(pass);
        let update = verified(&dist.updater(&app)?, r, &dist.base, &bytes)?;
        ensure!(!desktop::running(&app), "Wait for processing to finish");
        ws.queue.install_if_idle(epoch, || {
            update.install(bytes).map_err(|_| {
                anyhow::anyhow!(
                    "Installation failed. Check disk space and permissions before retrying."
                )
            })?;
            app.restart()
        })
    })
    .await
    .map_err(|_| "Update task stopped".to_string())?
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
