//! `version` 的测试：预发布版本与旧格式版本号的排序稳定。

use super::*;

#[test]
fn prereleases_and_legacy_versions_have_stable_order() {
    let ordered = [
        "1.0.0-alpha",
        "1.0.0-alpha.1",
        "1.0.0-alpha.beta",
        "1.0.0-beta",
        "1.0.0-beta.2",
        "1.0.0-beta.11",
        "1.0.0-rc.1",
        "1.0.0",
        "1.0.0.1",
    ];
    for pair in ordered.windows(2) {
        assert_eq!(
            compare_versions(pair[0], pair[1]),
            Ordering::Less,
            "{pair:?}"
        );
        assert_eq!(compare_versions(pair[1], pair[0]), Ordering::Greater);
    }
    assert_eq!(
        compare_versions("1.0.0+build.1", "1.0.0+build.2"),
        Ordering::Equal
    );
    assert_eq!(compare_versions("1.0", "1.0.0"), Ordering::Equal);
    assert_eq!(compare_versions("0.1.368.1", "0.1.368"), Ordering::Greater);
    // `x.x.x Alpha` 与等价的 `-Alpha` 语义相同，并高于旧版 `2.0.0-alpha.8`。
    assert_eq!(
        compare_versions("2.0.1 Alpha", "2.0.1-Alpha"),
        Ordering::Equal
    );
    assert_eq!(
        compare_versions("2.0.1 Alpha", "2.0.0-alpha.8"),
        Ordering::Greater
    );
    assert_eq!(
        compare_versions("2.0.1 Alpha", "2.0.1"),
        Ordering::Less
    );
}
