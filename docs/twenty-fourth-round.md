# 第二十四轮 · Prism 用按键响应区分隐藏状态

[项目首页](../README.md) · [上轮 Pivot](twenty-third-round.md) · [搜索与修正](../crates/training/src/weave/prism.rs) · [卡带实验](../tests/challenge.rs) · [Studio 实测](../tests/prism_smoke.py) · [离线复盘](../examples/prism.html)

在 Relay 的 `alias-1.nes` 中，第五步按下方向键或左方向键都会到达同一幅画面，稳定 RAM 也相同。两条路线都松开一帧，再按 A，只有从下方向键进入的路线能继续。Prism 把这两个入口分开记录。第 155 次试按后，原状态 10 得以保留，左方向键改为通向新状态 14。再做 16 次替换试验，最终提交的是候选 9。

## 先看一次修正和一次撤回

从 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 下载 Retro-AI-Arena-Prism，直接打开 `Prism.html`。在「分叉帧」与「响应帧」间切换，查看真实模拟器画面。选择「原图预测」「试探入口」「最终判断」查看同一次实验的状态图变化。五组演示录像各自来自一次原入口和一次替代入口的冷启动重放。

命令行示例使用 [RAE 82f8dfd](https://github.com/rshi0212/rust-ai-emulator/commit/82f8dfd57dcd6ec47865b10e30e555fa066af817)。将实验包解压至 `retro-ai-arena/target/prism`，从两个仓库的共同上级目录开始。

```sh
cargo build --release --manifest-path rust-ai-emulator/Cargo.toml --frozen -p rae-host
cd retro-ai-arena
cargo build --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/prism.XXXXXX)
data=target/prism
run_prism() {
  "$studio" "$host" --weave-rom "$data/$1.nes" --engine snapshot --singles \
    --goal "$data/Beacon-goal.json" --goal-mode fusion \
    --context "$data/Context-model.json" --challenge prism \
    --memory "$out/$1" --probes "$2" --verify-memory
}
run_prism alias-1 170 > "$out/paused.json"
run_prism alias-1 171 > "$out/resumed.json"
run_prism double-1 163 > "$out/double.json"
```

- `paused.json` 已完成拆分，但还缺最后一次重放。`stop` 为 `budget`，没有提交。
- `resumed.json` 核验已有 170 条观测，只追加 1 次新试按。`goal.challenge.reason` 为 `repaired`，`goal.candidate` 为 9。
- `double.json` 有两个隐藏入口。第 163 次试按时，重放仍与修正图冲突，`reason` 为 `residual`，不提交。

五份测试卡带均为原创 Relay 的改版。Studio 对提交路线做两次冷启动重放，未登记的卡带指纹标注 `unscored`，未提交时为 `not-submitted`。下文的正确性统计来自独立实验，在搜索结束后用未伪装终点的对应卡带重放候选路线。搜索器不接收卡带编号、裁判标签或 ROM 的内部状态表。

## 何时允许修改状态图

`--challenge prism` 需与 `--singles --goal FILE --goal-mode fusion` 配合，可另加 `--context MODEL.json`，与 `--finish-map` 互斥。默认行为与原有模式保持不变。Prism 先完整执行 Pivot。只有两条候选路线中恰有一条符合重复的按键规律、实际替换又推翻了原图预测时，才追加诊断。

1. 从首次预测冲突的输入序列出发，在分叉处找到第一个实际离开原地的按键。若这条边本来就是发现目标状态的路径，或原状态没有可用作对照的离开键，就不做修改。
2. 从替代入口抵达原有 RAM 观测，再确认原入口松开一帧后能用一个单键离开。对替代入口分别测试松开和八个单键，再对九种输入各追加上述离开键。共 20 次试按。若离开步骤晚于分叉，再带上中间的原地输入核对两次。
3. 只有替代入口在这些试探中都保持原观测，而且首次冲突的记录也能由停留解释，才增加一个所有动作都回到自身的状态。它与原状态共享 RAM 观测，只改一条入边。新状态也要接受视觉检查，若多出第三个候选就不提交。
4. 暂时忽略分叉处的可疑按键，要求剩余规律仍唯一支持原候选。重新执行整套 8 或 16 次替换试验，逐条对照修正后的预测、原始 RAM 观测和已记录的试验结果。仍有冲突、可替换的按键集合改变或预算不足时均不提交。

`goal.challenge.format` 为 `prism/1`。`tests` 保留首次替换记录，`refinement.start` 和 `frames` 是进入诊断前的累计试按与帧数。`split` 记录来源 `parent`、按键 `key`、实际离开步骤 `trigger`、原状态 `original`、对照键 `witness` 和新增状态 `added`。`fork` 与 `trigger` 都从 1 开始。`diagnostics` 记录输入与观测。`replay` 的 `expected` 是修正图上的状态编号，`observed` 是原始 RAM 类别，因此预测 14、观测 10 可以一致。`extra_probes` 包含建图之后的首次替换、诊断与重放，已经计入 `trials`。Recall 使用独立版本，不能直接复用 Pivot 目录。

## 结果与成本

沿用同一视觉模板和从 32 个训练变体获得的 Context 模型。每组复用相同的 224 个留出编号，共 3,808 个条件与编号组合。所有组中两种策略的误选均为 0。

| 条件 | 策略 | 复核通过 | 暂缓提交 | 试按次数 | 逻辑帧 |
| --- | --- | ---: | ---: | ---: | ---: |
| 原有 13 组 | Pivot | 2,016 | 896 | 398,982 | 2,012,048 |
| 原有 13 组 | Prism | 2,240 | 672 | 406,622 | 2,067,792 |
| 新增 4 组 | Pivot | 0 | 896 | 123,374 | 630,608 |
| 新增 4 组 | Prism | 224 | 672 | 141,240 | 746,173 |
| 全部 17 组 | Pivot | 2,016 | 1,792 | 522,356 | 2,642,656 |
| 全部 17 组 | Prism | 2,464 | 1,344 | 547,862 | 2,813,965 |

原有 `alias` 组 224 例全部恢复提交，另 12 组选择与试按成本不变。`equal`、`drift`、`shuffle` 仍无法唯一判断。原有 13 组总试按增加 1.91%，全部 17 组增加 4.88%。逻辑帧包括画面和内存对照，不扣除快照复用，不计训练与事后裁判。这里没有测量实际运行耗时。

| 新增条件 | 变化 | 224 个变体的结果 |
| --- | --- | --- |
| early | 分叉提前到第 3 步，隐藏入口换到第三个同类键 | 全部通过，其中 7 例在第 5 步才离开原地 |
| double | 两个按键都指向隐藏状态 | 一次修正后仍有冲突，全部撤回 |
| moving | 隐藏状态收到一个非空按键后回到起点 | 全部在第一轮试探中停止拆分 |
| delayed | 第二个非空按键后才回到起点 | 全部在追加对照键后停止拆分 |

Prism 最多拆分一个入口，图上限仍为 32 个状态。有限次试探无法证明一个状态会永久停留，更长的延迟、多个别名或缺少重复按键规律的游戏仍可能导致误判。实验范围仅限原创 NES 诊断程序。

## 从源码重建

需要 Python 3.10 以上版本，仅使用标准库。执行上方命令至创建 `out` 目录，无需下载实验包。

```sh
cargo fetch --locked
sh tests/paired.sh ../rust-ai-emulator beacon > "$out/beacon.log"
python3 examples/beacon.py "$out/beacon.log" target/beacon-stride.json "$out/beacon"
BEACON_GOAL="$out/beacon/Beacon-goal.json" sh tests/paired.sh ../rust-ai-emulator context > "$out/context.log"
python3 examples/context.py "$out/context.log" "$out/beacon/Beacon-goal.json" "$out/context"
CONTEXT_DIR="$out/context" sh tests/paired.sh ../rust-ai-emulator challenge > "$out/challenge.log"
python3 examples/crosscheck.py "$out/challenge.log" "$out/context" "$out/crosscheck"
python3 examples/horizon.py "$out/challenge.log" "$out/crosscheck" "$out/horizon"
python3 examples/pivot.py "$out/challenge.log" "$out/horizon" "$out/pivot"
python3 examples/prism.py "$out/challenge.log" "$out/pivot" "$out/report"
python3 tests/prism_smoke.py "$studio" "$host" "$out/report" target/challenge-samples
python3 examples/prism_report.py "$out/report"
printf '%s\n' "$out/report/Prism.html"
```

`Prism.json` 保存候选、诊断和重放证据。`Prism.csv` 每行对应一个条件与编号。`Prism-demo.json` 保存五对真实录像，同一画面只存一次。`early-17.nes` 的诊断片段省去两步原地输入，首次冲突序列仍保留这两步。配套文件含 `Beacon-goal.json`、`Context-model.json` 及五份 MIT 许可的演示卡带。
