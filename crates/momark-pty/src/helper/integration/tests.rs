//! `integration` 的测试：写入脚本时统一换行符。

use super::*;

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "momark-pty-integration-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn scripts_are_written_with_lf_line_endings() {
    let dir = scratch("lf");
    write_scripts(&dir, &[("a/b.sh", "one\r\ntwo\n")]).unwrap();
    assert_eq!(fs::read(dir.join("a/b.sh")).unwrap(), b"one\ntwo\n");
    let _ = fs::remove_dir_all(&dir);
}
