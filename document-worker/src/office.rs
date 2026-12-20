//! An optional standard LibreOffice installation supplies high-fidelity filters.
//! Always use our own temporary profile, a fixed input name and a fixed filter.
use super::*;
use std::process::{Command, Stdio};

const PROFILE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry">
<item oor:path="/org.openoffice.Office.Common/Security/Scripting">
<prop oor:name="DisableMacrosExecution" oor:op="fuse"><value>true</value></prop>
<prop oor:name="MacroSecurityLevel" oor:op="fuse"><value>3</value></prop>
<prop oor:name="BlockUntrustedRefererLinks" oor:op="fuse"><value>true</value></prop>
</item>
<item oor:path="/org.openoffice.Office.Writer/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>2</value></prop></item>
<item oor:path="/org.openoffice.Office.Calc/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>2</value></prop></item>
<item oor:path="/org.openoffice.Inet/Settings">
<prop oor:name="ooInetProxyType" oor:op="fuse"><value>2</value></prop>
<prop oor:name="ooInetNoProxy" oor:op="fuse"><value/></prop>
<prop oor:name="ooInetHTTPProxyName" oor:op="fuse"><value>127.0.0.1</value></prop>
<prop oor:name="ooInetHTTPProxyPort" oor:op="fuse"><value>1</value></prop>
<prop oor:name="ooInetHTTPSProxyName" oor:op="fuse"><value>127.0.0.1</value></prop>
<prop oor:name="ooInetHTTPSProxyPort" oor:op="fuse"><value>1</value></prop>
</item>
<item oor:path="/org.openoffice.Office.Jobs/Jobs/org.openoffice.Office.Jobs:Job['UpdateCheck']/Arguments"><prop oor:name="AutoCheckEnabled" oor:op="fuse"><value>false</value></prop></item>
</oor:items>"#;

fn profile_url(path: &Path) -> String {
    let mut out = String::from("file://");
    let name = path.to_string_lossy();
    let name = name.trim_start_matches(r"\\?\").replace('\\', "/");
    if !name.starts_with('/') {
        out.push('/');
    }
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"/:-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn convert(req: &Request, src: &Path, ext: &str, dest: &Path, format: &str) -> Result<()> {
    let bin = req
        .office
        .as_ref()
        .context("Install the optional LibreOffice component to use this conversion")?;
    let filter = match format {
        "docx" => "docx:Office Open XML Text",
        "pptx" => "pptx:Impress MS PowerPoint 2007 XML",
        "pdf" => match ext {
            "ppt" | "pptx" | "odp" => "pdf:impress_pdf_Export",
            _ => "pdf:writer_pdf_Export",
        },
        _ => bail!("Unsupported layout filter"),
    };
    let mut filter = filter.to_owned();
    if format == "pdf" && !req.edit.ranges.trim().is_empty() {
        let ranges = req.edit.ranges.replace(' ', "");
        ensure!(
            ranges.split(',').all(|v| {
                let parts = v.split('-').collect::<Vec<_>>();
                parts.len() <= 2
                    && parts
                        .iter()
                        .all(|p| p.parse::<u32>().is_ok_and(|n| (1..=10000).contains(&n)))
            }),
            "Invalid page range"
        );
        filter.push(':');
        filter.push_str(&json!({"PageRange":{"type":"string","value":ranges}}).to_string());
    }
    let work = std::env::current_dir()?;
    let profile = work.join("profile");
    fs::create_dir_all(profile.join("user"))?;
    let settings = profile.join("user/registrymodifications.xcu");
    fs::write(&settings, PROFILE)?;
    let input = work.join(format!("input.{ext}"));
    fs::copy(src, &input)?;
    let mut cmd = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    #[cfg(target_os = "linux")]
    cmd.env("SAL_USE_VCLPLUGIN", "svp");
    // Do not inherit a system proxy or a bypass list. Backstop the input
    // guards with loopback-only HTTP(S) routing in this temporary profile.
    for var in [
        "http_proxy",
        "HTTP_PROXY",
        "https_proxy",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "all_proxy",
    ] {
        cmd.env(var, "http://127.0.0.1:1");
    }
    cmd.env_remove("NO_PROXY").env_remove("no_proxy");
    cmd.arg(format!("-env:UserInstallation={}", profile_url(&profile)))
        .args([
            "--headless",
            "--norestore",
            "--nodefault",
            "--nologo",
            "--nolockcheck",
            "--nofirststartwizard",
            "--convert-to",
            &filter,
            "--outdir",
            ".",
        ])
        .arg(format!("input.{ext}"))
        .env("MAX_CONCURRENCY", "2")
        .env("SAL_DISABLE_OPENCL", "1")
        .env("TMPDIR", &work)
        .env("TEMP", &work)
        .env("TMP", &work)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let status = cmd
        .status()
        .context("Cannot start the optional office engine")?;
    let created = work.join(format!("input.{format}"));
    ensure!(status.success() && created.is_file() && created.metadata()?.len()>0 && created.metadata()?.len()<=256*MIB,
        "Office conversion failed. Check for a password, missing filter, damaged content or oversized output.");
    fs::rename(created, dest)?;
    Ok(())
}
