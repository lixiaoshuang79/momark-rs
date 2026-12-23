# 墨记原生版与 Electron 版的同机测量

2026-12-23，Apple M4、16 GiB 内存、macOS 27.3。对照对象为本机 arm64 发行构建：Electron 1.9.3 与 Rust 2.0.0-alpha.1。两版功能覆盖有差异，结果反映这两份应用在本次场景下的表现。

## 启动与内存

采用[基准脚本](../scripts/bench/momark-bench.py)的 `corpus` 生成 `medium_200kb.md`（200,620 字节，中文段落、列表、表格、链接与代码块）。预跑后，按下表顺序逐个启动，每个样本使用独立的临时 HOME 和 CFFIXED_USER_HOME。Electron 指定 `--user-data-dir`，原生版指定 `-n`。通过文件访问时间核对样本读取，十次均有访问记录。

从创建进程前开始计时，约每 10 ms 查询一次 macOS 的 `CGWindowListCopyWindowInfo`。首次发现属于主进程、图层为 0、宽大于 600 且高大于 400 的屏幕可见窗口时停止。这里测量窗口出现时间，不代表排版完成、可输入时间或清空系统缓存后的冷启动。

窗口出现 5 秒后，用 `psutil` 读取主进程及当时递归子进程的 RSS，按进程求和。每轮 Electron 计入 4 个进程，Rust 计入 1 个。共享页可能重复计入，独立系统服务可能未计入；该指标与系统显示的物理内存占用不同。

| 轮次 | 先启动 | Electron 窗口 ms | Rust 窗口 ms | Electron RSS MiB | Rust RSS MiB |
| --- | --- | ---: | ---: | ---: | ---: |
| 1 | Electron | 1317 | 672 | 612.64 | 118.83 |
| 2 | Rust | 1392 | 231 | 727.38 | 125.06 |
| 3 | Electron | 976 | 429 | 694.47 | 124.91 |
| 4 | Rust | 1098 | 429 | 707.22 | 125.22 |
| 5 | Electron | 866 | 529 | 707.10 | 125.28 |
| 中位数 | | 1098 | 429 | 707.10 | 125.06 |

## 文件体积

`.app` 逐个累加常规文件的字节数，跳过符号链接。ZIP 直接取文件长度。1 MiB = 1,048,576 字节。减少比例按 `1 − Rust 数值 / Electron 数值` 计算，计算后再舍入。

| 字节 | Electron | Rust |
| --- | ---: | ---: |
| .app | 408224640 | 16317118 |
| ZIP | 160741092 | 9421816 |

## Measurement notes

Both arm64 builds opened the same 200,620-byte Chinese Markdown sample on an Apple M4 with 16 GiB of memory. Each trial used a fresh profile. The table shows five runs after preliminary testing, alternating the launch order. Time ends when macOS lists a visible, normal-layer window larger than 600 × 400 for the main process. This measures window appearance, not editing readiness. RSS sums the main process and descendants five seconds later. Shared pages may be counted more than once. The two builds differ in feature coverage.
