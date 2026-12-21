# 墨记 Wasm 插件开发模板（`example.hello-wasm`）

本目录是一个最小可运行的墨记 L1 WebAssembly 插件工程，展示：

- `momark-plugin.toml` 清单与最小权限声明；
- `command.run`（文档只读统计 + 写编辑插入 YAML 属性头 + 私有存储计数）；
- `fence.render`（`badge` 围栏代码块渲染为随主题变色的 SVG 卡片）；
- 宿主机 `cargo test` 单元测试与 `wasm32-unknown-unknown` 构建。

## 快速上手

1. 安装 `wasm32` 编译目标（仅需一次）：

   ```bash
   rustup target add wasm32-unknown-unknown
   ```

2. 运行本机单元测试：

   ```bash
   cargo test
   ```

3. 编译 `.wasm` 并复制到插件包根目录（注意插件目录名需与 `momark-plugin.toml` 的 `id` 一致，如 `example.hello-wasm/`）：

   ```bash
   cargo build --release --target wasm32-unknown-unknown
   cp target/wasm32-unknown-unknown/release/momark_plugin_template.wasm plugin.wasm
   ```

4. 以开发模式安装到墨记并授权（修改重编 `plugin.wasm` 后自动热重载）：

   ```bash
   momark plugin dev /path/to/example.hello-wasm
   momark plugin grant example.hello-wasm
   momark plugin run example.hello-wasm command.run '{"command_id":"word-stats","text":"你好，墨记"}'
   ```

5. 打包分发：

   ```bash
   momark plugin pack /path/to/example.hello-wasm example.hello-wasm.mmplugin
   ```

完整协议、权限与发布流程见仓库根目录 [`docs/plugin-development.md`](../../docs/plugin-development.md)。
