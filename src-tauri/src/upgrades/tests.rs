use super::*;
use std::{fs, io::Write, net::TcpListener, process::Command, thread};
use tauri::test::{mock_builder, mock_context, noop_assets};

fn app() -> tauri::App<tauri::test::MockRuntime> {
    let mut c = mock_context(noop_assets());
    c.config_mut().plugins.0.insert(
        "updater".into(),
        json!({"pubkey":"","requireSignedVersion":true}),
    );
    mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(c)
        .unwrap()
}

fn signer(args: &[&str]) {
    let result = Command::new("node")
        .arg("../node_modules/@tauri-apps/cli/tauri.js")
        .arg("signer")
        .args(args)
        .env_remove("TAURI_SIGNING_PRIVATE_KEY")
        .env_remove("TAURI_SIGNING_PRIVATE_KEY_PATH")
        .env("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", "")
        .output()
        .unwrap();
    assert!(result.status.success(), "Tauri test signer failed");
}

#[test]
fn loopback_authorization_interruption_signature_and_install() {
    let dir = tempfile::tempdir().unwrap();
    let key = dir.path().join("test.key");
    let file = dir.path().join("tool");
    #[cfg(target_os = "linux")]
    let payload = fs::read("/usr/bin/true").unwrap();
    #[cfg(not(target_os = "linux"))]
    let payload = b"signed test payload".to_vec();
    fs::write(&file, &payload).unwrap();
    signer(&["generate", "--ci", "-w", key.to_str().unwrap()]);
    signer(&[
        "sign",
        "-f",
        key.to_str().unwrap(),
        "--app-version",
        "1.2.3",
        file.to_str().unwrap(),
    ]);
    let key = fs::read_to_string(dir.path().join("test.key.pub")).unwrap();
    let signature = fs::read_to_string(dir.path().join("tool.sig")).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    let dist = Distribution {
        base: base.clone(),
        download: base.clone(),
        public_key: key.trim().into(),
    };
    let metadata = json!({"version":"1.2.3","signature":signature.trim(),"product":PRODUCT,"target":TARGET,
        "bytes":payload.len(),"sha256":digest(&payload),"notes":"Local test"});
    let mut old = metadata.clone();
    old["version"] = json!("0.0.1");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let grant =
        |ttl| json!({"url":base.join("file").unwrap().as_str(),"expires":now+ttl}).to_string();
    let replies = [
        (200, old.to_string()),
        (200, metadata.to_string()),
        (403, String::new()),
        (200, grant(0)),
        (200, grant(120)),
        (200, "short".into()),
        (200, grant(120)),
        (200, String::new()),
    ];
    #[cfg(target_os = "linux")]
    let expected = payload.clone();
    let server = thread::spawn(move || {
        for (i, (status, body)) in replies.into_iter().enumerate() {
            let (mut stream, _) = listener.accept().unwrap();
            let mut data = [0; 4096];
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut n = 0;
            while !data[..n].windows(4).any(|b| b == b"\r\n\r\n") {
                let read = stream.read(&mut data[n..]).unwrap();
                assert_ne!(read, 0);
                n += read;
            }
            let header = String::from_utf8_lossy(&data[..n]).to_lowercase();
            assert_eq!(
                header.contains("authorization: bearer session"),
                matches!(i, 3 | 4 | 6)
            );
            let body = if i == 7 {
                &payload[..]
            } else {
                body.as_bytes()
            };
            let size = if i == 5 { payload.len() } else { body.len() };
            write!(
                stream,
                "HTTP/1.1 {status} Test\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            stream.write_all(body).unwrap();
        }
    });
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    assert!(dist.check(&client).unwrap().is_none());
    let mut r = dist.check(&client).unwrap().unwrap();
    for pass in ["", "session", "session"] {
        assert!(dist.download(&client, &r, pass, |_| {}).is_err())
    }
    let mut pct = 0;
    let bytes = dist.download(&client, &r, "session", |p| pct = p).unwrap();
    assert_eq!(pct, 100);
    server.join().unwrap();
    let app = app();
    let installed = dir.path().join("isolated.AppImage");
    fs::write(&installed, b"previous").unwrap();
    let https = Url::parse("https://example.invalid/").unwrap();
    let updater = app
        .updater_builder()
        .executable_path(&installed)
        .endpoints(vec![https.clone()])
        .unwrap()
        .pubkey(dist.public_key)
        .build()
        .unwrap();
    assert!(verified(&updater, &r, &https, b"corrupt").is_err());
    r.version = "1.2.4".into();
    assert!(verified(&updater, &r, &https, &bytes).is_err());
    r.version = "1.2.3".into();
    let update = verified(&updater, &r, &https, &bytes).unwrap();
    r.signature = "invalid".into();
    assert!(verified(&updater, &r, &https, &bytes).is_err());
    assert_eq!(fs::read(&installed).unwrap(), b"previous");
    #[cfg(target_os = "linux")]
    {
        update.install(bytes).unwrap();
        assert_eq!(fs::read(installed).unwrap(), expected);
    }
    #[cfg(not(target_os = "linux"))]
    drop(update);
}

#[test]
fn reject_unsafe_endpoints() {
    for s in [
        "http://example.org",
        "https://token@example.org",
        "file:///etc",
        "https://example.org/#x",
    ] {
        assert!(endpoint(s).is_err());
    }
}
