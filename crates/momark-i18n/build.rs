//! 显式跟踪随程序嵌入的语言文件，供开发版增量构建使用。

fn main() {
    println!("cargo:rerun-if-changed=locales");
}
