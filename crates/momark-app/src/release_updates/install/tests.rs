use super::*;
use serde_json::json;

#[test]
fn only_exact_official_assets() {
    let version = "2.0.6-Alpha";
    let name = format!("MoMark-{version}-arm64.zip");
    let data = json!([{"draft":false,"prerelease":true,"tag_name":"v2.0.6-Alpha","assets":[{
        "name":name,"size":123,"state":"uploaded","digest":format!("sha256:{}","a".repeat(64)),
        "browser_download_url":format!("https://github.com/{REPOSITORY}/releases/download/v{version}/{name}")
    }]}]);
    let valid = |v: &Value| asset(&v.to_string(), version, "2.0.5 Alpha").is_some();
    assert!(valid(&data));
    let mut stable = data.clone();
    stable[0]["prerelease"] = json!(false);
    let stable = stable.to_string().replace("-Alpha", "");
    assert!(asset(&stable, "2.0.6", "2.0.6 Alpha").is_some());
    assert!(asset(&stable, "2.0.6", "2.0.6").is_none());
    assert!(asset(&data.to_string(), version, "2.0.6 Alpha").is_none());
    for (field, bad) in [
        ("size", json!(0)),
        ("size", json!(MAX + 1)),
        ("digest", Value::Null),
        ("digest", json!("sha256:123")),
        ("name", json!("MoMark-2.0.6-Alpha-x64.zip")),
        (
            "browser_download_url",
            json!("https://github.com/other/file.zip"),
        ),
        ("state", json!("new")),
    ] {
        let mut v = data.clone();
        v[0]["assets"][0][field] = bad;
        assert!(!valid(&v));
    }
    for (field, bad) in [
        ("tag_name", json!("v2.0.6-Alpha/../")),
        ("draft", json!(true)),
        ("prerelease", json!(false)),
    ] {
        let mut v = data.clone();
        v[0][field] = bad;
        assert!(!valid(&v));
    }
}

#[test]
fn digest_and_length_must_both_match() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("file");
    fs::write(&zip, "abc").unwrap();
    let a = Asset {
        url: String::new(),
        size: 3,
        digest: format!("{:x}", Sha256::digest(b"abc")),
    };
    verify_zip(&a, &zip).unwrap();
    for bad in ["abd", "abcd"] {
        fs::write(&zip, bad).unwrap();
        assert!(verify_zip(&a, &zip).is_err());
    }
}

#[test]
fn refuses_zip_links_and_outside_entries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join(APP)).unwrap();
    std::os::unix::fs::symlink("/tmp", root.join(APP).join("link")).unwrap();
    fs::write(root.join("outside"), "data").unwrap();
    for entry in [APP, "outside"] {
        let zip = root.join(format!("{entry}.zip"));
        assert!(
            Command::new("/usr/bin/zip")
                .current_dir(root)
                .args(["-qry"])
                .arg(&zip)
                .arg(entry)
                .status()
                .unwrap()
                .success()
        );
        let target = tempfile::tempdir().unwrap();
        assert!(extract(&zip, target.path()).is_err());
        assert!(target.path().read_dir().unwrap().next().is_none());
    }
}

#[test]
#[ignore = "local release fixture, no launch"]
fn check_previous_release() {
    let zip = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/MoMark-2.0.4-Alpha-arm64.zip");
    let dir = tempfile::tempdir().unwrap();
    extract(&zip, dir.path()).unwrap();
    let app = dir.path().join(APP);
    verify(&app, "2.0.4 Alpha").unwrap();
    assert!(verify(&app, "2.0.5 Alpha").is_err());
    fs::write(app.join("Contents/Resources/LICENSE"), "tampered").unwrap();
    assert!(verify(&app, "2.0.4 Alpha").is_err());
}

#[test]
fn replacement_waits_and_rolls_back_failed_launch() {
    for success in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let app = root.path().join(APP);
        let work = root.path().join(".momark-update-test");
        for (path, text) in [(&app, "old"), (&work.join(APP), "new")] {
            fs::create_dir_all(path).unwrap();
            fs::write(path.join("value"), text).unwrap();
        }
        let script = include_str!("../replace.sh")
            .replace("/usr/bin/codesign --verify --deep --strict", "test -d")
            .replace(
                "/usr/bin/codesign -dv --verbose=4 \"$1\"",
                "echo CDHash=$(cat \"$1/value\")",
            )
            .replace(
                "/usr/bin/open -g -n -W \"$app\"",
                if success { "/bin/sleep 2" } else { "false" },
            )
            .replace("/usr/bin/open -g -n \"$app\"", "touch \"$app/reopened\"")
            .replace("/bin/sleep 5", "/bin/sleep 0.2");
        assert!(!script.contains("/usr/bin/open"));
        let mut parent = Command::new("/bin/sleep").arg("5").spawn().unwrap();
        let mut child = Command::new("/bin/sh")
            .args(["-c", &script, "test", &parent.id().to_string()])
            .arg(&app)
            .arg(&work)
            .args(["old", "new"])
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(fs::read(app.join("value")).unwrap(), b"old");
        parent.kill().unwrap();
        parent.wait().unwrap();
        assert_eq!(child.wait().unwrap().success(), success);
        assert_eq!(
            fs::read_to_string(app.join("value")).unwrap(),
            if success { "new" } else { "old" }
        );
        assert_eq!(app.join("reopened").exists(), !success);
    }
}

#[test]
fn disabled_discards_staging_and_busy_defers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_owned();
    let mut ready = Some(Pending {
        dir,
        app: PathBuf::new(),
        old: String::new(),
        new: String::new(),
    });
    assert!(take_ready(&mut ready, true, || false).is_none());
    assert!(path.exists() && ready.is_some());
    assert!(take_ready(&mut ready, false, || panic!()).is_none());
    assert!(!path.exists() && ready.is_none());
}
