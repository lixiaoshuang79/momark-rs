#!/usr/bin/env python3
"""墨记原生版性能基准：对照预算（budget.json），超标时退出码非 0，供 CI 使用。

用法：python3 -I scripts/bench/momark-bench.py [--bin target/release/momark] [--app dist/墨记.app] [--out results.json]

测量项（每项跑 3 次取中位数）：
- 启动到首屏（startup）
- 预览滚动、实时编辑键入的帧耗时 p95（preview、live-typing）
- 打开后常驻内存（idle 模式下 2 秒后采样 RSS）
- 可执行文件与 .app 体积
样本：仓库 docs 下若干 Markdown 拼成 ~200KB 与 ~1MB 两份中文文档（脚本自动生成，放在临时目录）。
运行时使用隔离的 HOME，不读写用户配置。
"""

from __future__ import annotations

import argparse
import json
import os
import re
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUDGET = json.loads((Path(__file__).with_name("budget.json")).read_text())


def corpus(tmp: Path) -> dict[str, Path]:
    paragraph = (
        "墨记是一款面向写作与原型评审的 Markdown 编辑器。这一段用来模拟真实文档里的中文正文，"
        "包含 **加粗**、*斜体*、`行内代码` 与 [链接](https://example.com)。\n\n"
    )
    block = (
        "## 小节标题\n\n" + paragraph * 6 + "- 列表项一\n- 列表项二\n  - 嵌套项\n\n"
        "| 列 A | 列 B |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn main() { println!(\"hi\"); }\n```\n\n"
    )
    out = {}
    for name, size in (("medium_200kb.md", 200_000), ("large_1mb.md", 1_000_000)):
        text = "# 基准文档\n\n"
        while len(text.encode()) < size:
            text += block
        path = tmp / name
        path.write_text(text)
        out[name] = path
    return out


def run_mode(binary: Path, doc: Path, mode: str, home: Path) -> str:
    env = dict(os.environ, HOME=str(home), MOMARK_BENCH=mode)
    proc = subprocess.run([str(binary), "-n", str(doc)], env=env, capture_output=True, text=True, timeout=120)
    return proc.stdout + proc.stderr


def startup_ms(text: str) -> float:
    entry = float(re.search(r"main_entry_epoch_ms=([\d.]+)", text).group(1))
    first = float(re.search(r"first_present_epoch_ms=([\d.]+)", text).group(1))
    return first - entry


def p95(text: str) -> float:
    return float(re.findall(r"(?:^| )p95_ms=([\d.]+)", text, re.M)[-1])


def idle_rss_mb(binary: Path, doc: Path, home: Path) -> float:
    env = dict(os.environ, HOME=str(home), MOMARK_BENCH="idle")
    proc = subprocess.Popen([str(binary), "-n", str(doc)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(2.5)
        rss_kb = int(subprocess.run(["ps", "-o", "rss=", "-p", str(proc.pid)], capture_output=True, text=True).stdout.strip() or 0)
        return rss_kb / 1024
    finally:
        proc.kill()
        proc.wait()


def du_mb(path: Path) -> float:
    if path.is_file():
        return path.stat().st_size / 1e6
    return sum(p.stat().st_size for p in path.rglob("*") if p.is_file()) / 1e6


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", default=str(ROOT / "target/release/momark"))
    ap.add_argument("--app", default=str(ROOT / "dist/墨记.app"))
    ap.add_argument("--out", default="")
    args = ap.parse_args()
    binary = Path(args.bin)
    results: dict[str, float] = {}
    with tempfile.TemporaryDirectory(prefix="momark-bench-") as t:
        tmp = Path(t)
        home = tmp / "home"
        home.mkdir()
        docs = corpus(tmp)
        for name, doc in docs.items():
            key = name.split("_")[0]
            results[f"startup_ms.{key}"] = statistics.median(startup_ms(run_mode(binary, doc, "startup", home)) for _ in range(3))
            results[f"preview_scroll_p95_ms.{key}"] = statistics.median(p95(run_mode(binary, doc, "preview", home)) for _ in range(3))
            results[f"live_typing_p95_ms.{key}"] = statistics.median(p95(run_mode(binary, doc, "live-typing", home)) for _ in range(3))
            results[f"idle_rss_mb.{key}"] = idle_rss_mb(binary, doc, home)
    results["binary_mb"] = du_mb(binary)
    app = Path(args.app)
    if app.exists():
        results["app_mb"] = du_mb(app)

    failed = []
    print(f"{'指标':<34}{'实测':>10}{'预算':>10}")
    for key, value in results.items():
        budget = BUDGET.get(key)
        mark = ""
        if budget is not None and value > budget:
            failed.append(key)
            mark = "  超标"
        print(f"{key:<34}{value:>10.2f}{(budget if budget is not None else float('nan')):>10.2f}{mark}")
    if args.out:
        Path(args.out).write_text(json.dumps(results, ensure_ascii=False, indent=2))
    if failed:
        print("\n超出预算：" + "、".join(failed))
        return 1
    print("\n全部在预算内")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
