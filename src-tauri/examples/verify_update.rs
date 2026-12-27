//! Offline verifier for the exact candidate bytes. Only the hosted macOS test may swap an isolated app.
use anyhow::{ensure, Result};
use std::{env, fs};
use tauri::test::{mock_builder, mock_context, noop_assets};
use tauri_plugin_updater::UpdaterExt;

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    ensure!(
        args.len() == 3 || (cfg!(target_os = "macos") && args.len() == 4),
        "Expected package, detached signature and public key"
    );
    let data = fs::read(&args[0])?;
    ensure!(
        !data.is_empty() && data.len() <= 400 * 1024 * 1024,
        "Invalid package size"
    );
    let signature = fs::read_to_string(&args[1])?;
    let key = fs::read_to_string(&args[2])?;
    let mut context = mock_context(noop_assets());
    context.package_info_mut().version = "0.0.0".parse()?;
    context.config_mut().plugins.0.insert(
        "updater".into(),
        serde_json::json!({"pubkey":key.trim(),"requireSignedVersion":true}),
    );
    let app = mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context)?;
    let builder = app.updater_builder();
    #[cfg(target_os = "macos")]
    let builder = if let Some(path) = args.get(3) {
        use std::path::PathBuf;
        let fixture = PathBuf::from(env::var("RUNNER_TEMP")?)
            .join("compatibility/File and Media Toolbox.app/Contents/MacOS/media-toolbox");
        ensure!(
            env::var("RUNNER_ENVIRONMENT")? == "github-hosted"
                && fixture.as_os_str() == path
                && fixture
                    .canonicalize()?
                    .starts_with(PathBuf::from(env::var("RUNNER_TEMP")?).canonicalize()?),
            "Invalid test destination"
        );
        builder.executable_path(fixture)
    } else {
        builder
    };
    let updater = builder
        .endpoints(vec!["https://example.invalid/".parse()?])?
        .build()?;
    let update=updater.restore_update(serde_json::json!({"version":env!("CARGO_PKG_VERSION"),"signature":signature.trim(),"url":"https://example.invalid/"}))?.ok_or_else(||anyhow::anyhow!("Invalid version"))?;
    update.verify(&data)?;
    ensure!(
        update.verify(&data[..data.len() - 1]).is_err(),
        "Truncation accepted"
    );
    #[cfg(target_os = "macos")]
    if args.len() == 4 {
        update.install(data)?;
    }
    println!(
        "Verified Tauri signature and bound version {}",
        update.version
    );
    Ok(())
}
