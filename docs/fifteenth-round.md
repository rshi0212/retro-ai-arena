# 第十五轮 · Recall 断点续跑

[首页](../README.md) · [存储模块](../crates/storage/src/journal.rs) · [探索与复查](../apps/studio/src/recall.rs) · [实测脚本](../examples/recall.py) · [中断测试](../tests/recall_smoke.py) · [首次测量](https://github.com/rshi0212/retro-ai-arena/actions/runs/49722294833)

上次只试了一半，退出后还能接着探索吗？现在运行 Weave 时可指定一个私有的本地目录。Studio 按顺序读取已经完成的试按及末帧 RAM，重建状态图，继续尝试尚未探索的按键。裁判在整张图冻结后，仍从初始状态独立重放每条候选路线两次。

## 复现一次中断与恢复

在两个仓库共同的上级目录运行。使用 Rust 工具链、Python 3.10 以上的标准库和第十四轮锁定的 [RAE 82f8dfd](https://github.com/rshi0212/rust-ai-emulator/commit/82f8dfd57dcd6ec47865b10e30e555fa066af817)。宿主请传入实际可执行文件路径。

```sh
cargo build --release --manifest-path rust-ai-emulator/Cargo.toml --frozen -p rae-host
cd retro-ai-arena
cargo build --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/recall.XXXXXX)
printf 'Working directory %s\n' "$out"
"$host" --make-rom weave 37 "$out/input.nes"
run_weave() {
  "$studio" "$host" --weave-rom "$out/input.nes" --engine snapshot --memory "$out/local" "$@"
}
run_weave --probes 64 > "$out/first.json"
run_weave --probes 160 > "$out/second.json"
run_weave > "$out/complete.json"
run_weave --save-prior "$out/actions.json" > "$out/reopened.json"
run_weave --verify-memory > "$out/verified.json"
python3 - "$out" <<'PY'
import json, pathlib, sys
for name in ["first", "second", "complete", "reopened", "verified"]:
    row = json.loads((pathlib.Path(sys.argv[1]) / (name + ".json")).read_text())
    m = row["memory"]
    print(name, row["stop"], m["restored"], m["fresh"], m["verified"], row["replays"])
PY
```

预算指本次允许达到的累计试按数。保留相同目录即可在新进程续跑。37 号实测如下。

| 阶段 | 累计进度 | 恢复 | 新增 | 复查 | 实际试按 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 首次退出 | 64 | 0 | 64 | 0 | 64 |
| 继续探索 | 160 | 64 | 96 | 3 | 99 |
| 完成探索 | 352 | 160 | 192 | 3 | 195 |
| 完成后重开 | 352 | 352 | 0 | 3 | 3 |
| 全量复核 | 352 | 352 | 0 | 352 | 352 |

导出的动作文件只含分段手柄输入。用于其他样本时，给新样本单独的记录目录。用这份恢复后导出的经验，101 号首次到达从第 127 次试按提前到第 47 次，47 号仍为第 102 次。202 号保留失败和成功两个终点，拒绝导出动作。

```sh
"$host" --make-rom weave 101 "$out/101.nes"
"$studio" "$host" --weave-rom "$out/101.nes" --engine snapshot \
  --prior "$out/actions.json" --memory "$out/local-101" > "$out/transfer.json"
python3 examples/recall.py "$studio" "$host" "$out/report"
python3 examples/recall_report.py "$out/report"
python3 tests/recall_smoke.py "$studio" "$host"
printf '%s\n' "$out/report/Recall.html"
```

## 对照结果

七组沿用[第十四轮](fourteenth-round.md)的样本和输入顺序。六组各运行到 64 次、160 次和完整覆盖。仅单键的对照组第 11 次就完成，只运行一段。两个条件都启用 snapshot。每一阶段都对照相同预算下从空记录开始的结果，包括逐次手柄和未经筛选的 RAM 摘要、节点、边、回退、动作、候选路线及独立复核 PNG。

| 七组总计 | 探索试按 | 探索推进帧 |
| --- | ---: | ---: |
| 每组一次跑完，作为参考 | 2,263 | 2,335 |
| 分段启动，每次从头跑 | 3,607 | 3,795 |
| 分段启动，读取本地记录 | 2,299 | 2,928 |
| 完成后另行重开，抽查 | 21 | 76 |
| 完成后另行重开，逐条核对，使用 session | 2,263 | 12,819 |

与同样分段、每次从头跑相比，续跑少执行 1,308 次试按（36.3%）和 867 帧（22.8%）。其中 2,299 次包含 2,263 次新增与 36 次历史复查。若能一次跑完，单进程快照成本仍更低。保存每批记录都要封存当前宿主，下批重新积累前缀快照。以上数据没有测量耗时或计算模型推理成本。

- 开启记录后，`trials` 和 `frames` 为累计逻辑量。`replays` 为本次新增和复查的合计。`execution.prefix_lengths` 仅列本次实际执行的试按。逻辑帧等于直接读取跳过的帧、快照复用帧与实际推进帧之和。
- `execution.checked` 为副本校验帧，独立终点复核次数见 `reviews` 中每条路线的 `replays`。以上两项均另计。没有指定 `--memory` 时沿用上轮行为。
- 在成功的 [Actions 构建](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 中选择 Retro-AI-Arena-Recall。解压打开 Recall.html。Recall.json 和 Recall.csv 含 33 次分阶段记录。Weave.json 含完整对照图及复核画面。

## 记录与信任边界

1. 只用自己可信的本地目录。版本、ROM 指纹、宿主二进制指纹、单键设置与传入的有序短动作共同确定实验身份。更换实验请另建目录。预算可增加，执行引擎可以切换。宿主重新构建后若字节发生变化，原目录会被拒绝。
2. 每 32 次新增或正常结束时封存一批。文件写入临时路径，刷盘后通过同目录硬链接发布，拒绝覆盖。需使用支持硬链接的文件系统。意外退出后从最后完整批继续，未发布的临时文件会被忽略。中间缺批、校验错误、身份不同或预算低于记录进度时停止。尾部整批丢失只能退到最后仍存在的完整批。建议单写入者，保留独立备份。
3. 每条记录含按钮序列和完整的 2,048 字节 RAM，文件存放在 `recall-v1/`，七组完整记录合计 4,657,180 字节。请勿公开。链式 SHA-256 检查意外损坏，不提供来源认证。每次重建都核对全部请求路线，默认额外执行首条、中间一条和末条，逐条复查请加 `--verify-memory`。严格模式用当前引擎复放全部历史。如需关闭前缀复用，选择 `--engine session`。
4. 这是确定性研究搜索的本地经验。未保存模拟器整机状态、模型权重、裁判结论或外部凭据。进程内快照仍由宿主管理。仅对所列原创 NES 样本做过续跑实测，不能用缓存直接提交竞赛成绩。
