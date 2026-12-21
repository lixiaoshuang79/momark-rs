//! 本机 shell 集成脚本的内容（zsh、bash、fish 与 Python 环境激活）。

use std::borrow::Cow;

/// zsh 的启动脚本：`.zshenv` 把 `ZDOTDIR` 恢复成用户原来的值，`momark.zsh` 安装钩子。
pub const ZSH: &[(&str, &str)] = &[
    ("zsh/.zshenv", include_str!("../shell/zshenv.zsh")),
    ("zsh/momark.zsh", include_str!("../shell/momark.zsh")),
];
/// bash 的启动脚本，由 `--rcfile` 读入。
pub const BASH: &[(&str, &str)] = &[("bash/momark.bash", include_str!("../shell/momark.bash"))];
/// fish 的启动脚本，放在 `vendor_conf.d` 里由 fish 自动读入。
pub const FISH: &[(&str, &str)] = &[(
    "fish/fish/vendor_conf.d/momark.fish",
    include_str!("../shell/momark.fish"),
)];
/// Python 环境的加载脚本：在用户配置读完后调整环境，并提供 `deactivate`。
pub const PYTHON: &[(&str, &str)] = &[
    ("python.sh", include_str!("../shell/python.sh")),
    ("python.fish", include_str!("../shell/python.fish")),
];

/// 返回脚本 `content` 写出去的内容：换行符统一为 LF，本来就是 LF 时不复制。
pub fn unix_lines(content: &str) -> Cow<'_, str> {
    match content.contains('\r') {
        true => Cow::Owned(content.replace("\r\n", "\n")),
        false => Cow::Borrowed(content),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_are_written_with_unix_endings() {
        let crlf = "case ${shell##*/} in\r\nzsh)\r\n";
        assert_eq!(unix_lines(crlf), "case ${shell##*/} in\nzsh)\n");
        assert!(matches!(unix_lines("a\nb\n"), Cow::Borrowed(_)));
    }
}
