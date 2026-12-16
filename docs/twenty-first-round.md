# 第二十一轮 · Crosscheck 主动查找其他终点

[项目首页](../README.md) · [上轮 Context](twentieth-round.md) · [搜索器](../crates/training/src/weave.rs) · [Studio](../apps/studio/src/weave.rs) · [实验代码](../tests/challenge.rs) · [真实进程复核](../tests/crosscheck_smoke.py)

Relay 1 号的一对路线，前五步完全相同。第六步按 A 会失败，按右方向键会通关。在特意修改画面的版本上，两条路线的每一帧都相同，也都通过了 Fusion 和 Context。先遇到的失败路线在第 60 次试按触发候选。回到第五步，继续检查其他按键，第 76 次试按时找到第二个候选。Studio 报告歧义，两条都不提前提交。

## 何时值得多试几次

下表沿用第二十轮最后一道锁伪装成通关的 224 个留出变体。全图模式和回查模式都能标出全部歧义。

| 策略 | 提前复核通过 | 误停 | 因歧义保留判断 | 试按次数 | 逻辑帧 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 首次命中即提交 | 169 | 55 | 0 | 12,897 | 54,219 |
| 回查一步 | 0 | 0 | 224 | 16,191 | 81,375 |
| 全图检查 | 0 | 0 | 224 | 26,656 | 128,352 |

回查一步比首次命中多试 3,294 次，避免了 55 次误停，也放弃了 169 条本可通过复核的路线。相对全图检查，试按减少 **39.26%**，逻辑帧减少 **36.60%**。这项能力只能发现证据不足，仍不能判定两个候选中哪个代表胜利。

原版、第二道锁补齐图案、第二道锁复制末帧三组中，每组 224 个变体回查一步后仍全部提前通过。每组试按从 13,707 增至 16,191。原版逻辑帧从 60,014 增至 77,791。原先容易识别的样本也需要承担额外开销，故保留原有默认行为。

## 分叉位置的影响

各行重复使用同一批 224 个编号。后面三组调整原创测试程序的失败分支，让失败路线更早与真实通关路线分离，再通过模拟进度显示相同画面。每个测试条件都能在完整地图中找到两个不同的候选，其中恰好一个通过独立复核。

| 两条路线首次分叉 | 首个即停的误停数 | 检出全部歧义所需最小回查深度 | 该深度试按 | 全图试按 |
| --- | ---: | ---: | ---: | ---: |
| 倒数第一步 | 55 | 1 | 16,191 | 26,656 |
| 倒数第二步 | 60 | 2 | 20,235 | 28,672 |
| 倒数第三步 | 0 | 3 | 25,686 | 30,688 |
| 倒数第四步 | 56 | 4 | 29,808 | 32,704 |

检查范围还没有覆盖分叉点时，这些样本都没有发现第二个候选，误停数保持不变。倒数第三步分叉组恰好总是先找到真终点，即使误停数为零，也没有排除其他可能。这里的最小深度由实验后比较各组得出，控制器不知道分叉位置。

## 搜索与结果字段

- `--challenge N` 需要 `--goal FILE`。N 为 1 至 31 的整数，与 `--finish-map` 互斥。可与已支持的单键、混合输入、动作先验、Stride 和断点恢复搭配，原有的模式组合限制不变。
- 首次命中前沿用原搜索顺序。将该节点首次发现路线的最后 N 步去掉，短于 N 步时从起点开始。以此为锚点，对已观测的稳定 RAM 状态做广度优先搜索，检查最多 N 次转移可达的状态。每次补边后重新算距离，复用已知边。范围内部补齐全部动作。边界处只要发现一条能离开的边，即可排除该状态是吸收态。
- 同一状态通过多个按键到达只算一个候选。只有已确认全部动作都回到自身的非起点状态，才按其首次发现路线检查画面。这里依赖稳定 RAM 能区分状态的假设。隐含状态、同一状态经不同路径产生不同画面或更早的分叉仍可能导致漏检。
- `goal.challenge.status` 为 `local-only` 时只在当前范围内找到一个候选，按原流程提交复核。`ambiguous` 表示已发现另一个不同候选，立即停止搜索。`incomplete` 表示试按预算或状态上限阻止完成检查。`none` 表示已完成地图且没有命中。后三者的 `goal.candidate` 均为空。未登记或改版卡带仍然不计分。
- `nodes` 是已支持的节点编号。找到首个候选后，`anchor` 和 `first_at` 分别记录锚点编号与首次命中的试按序号。`extra_probes` 已包含在 `trials` 中。`extra_frames`、`extra_visual_frames`、`extra_control_frames` 分别是追加的搜索、图像、内存对照逻辑帧，无需再加到总数。
- `--probes` 限制整个搜索的试按次数。预算恰好用完时，已具备的证据仍可完成判断。回查与普通搜索及不同深度的 `--memory` 目录相互隔离。保持深度并提高预算即可恢复，可选 `--verify-memory` 严格重放。

## 在 Studio 中试用

在两个仓库的共同上级目录构建，使用 [RAE 82f8dfd](https://github.com/rshi0212/rust-ai-emulator/commit/82f8dfd57dcd6ec47865b10e30e555fa066af817)。从 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 下载 Retro-AI-Arena-Crosscheck，把六个文件解压到 `retro-ai-arena/target/crosscheck`。也可按下一节从源码生成。

```sh
cargo build --release --manifest-path rust-ai-emulator/Cargo.toml --frozen -p rae-host
cd retro-ai-arena
cargo build --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/check.XXXXXX)
"$host" --make-rom relay 37 "$out/test.nes"
"$studio" "$host" --weave-rom "$out/test.nes" --engine snapshot --singles \
  --goal target/crosscheck/Beacon-goal.json --goal-mode fusion \
  --context target/crosscheck/Context-model.json --challenge 1 > "$out/run.json"
```

原版 Relay 37 首次命中在第 66 次试按。追加 13 次试按后，`goal.challenge.status` 为 `local-only`，独立复核结果为 `verified`。加上 `--probes 78` 则尚未查完，暂不提交。

## 重建实验与报告

按上一节设置路径并构建后，使用 Python 3.10 以上标准库。这里使用独立目录保存数据。测试卡带在 `target/context-samples` 和 `target/challenge-samples` 生成。

```sh
cargo fetch --locked
sh tests/paired.sh ../rust-ai-emulator beacon > "$out/beacon.log"
python3 examples/beacon.py "$out/beacon.log" target/beacon-stride.json "$out/beacon"
BEACON_GOAL="$out/beacon/Beacon-goal.json" sh tests/paired.sh ../rust-ai-emulator context > "$out/context.log"
python3 examples/context.py "$out/context.log" "$out/beacon/Beacon-goal.json" "$out/context"
CONTEXT_DIR="$out/context" sh tests/paired.sh ../rust-ai-emulator challenge > "$out/challenge.log"
python3 examples/crosscheck.py "$out/challenge.log" "$out/context" "$out/report"
python3 tests/crosscheck_smoke.py "$studio" "$host" "$out/report" target/challenge-samples
python3 examples/crosscheck_report.py "$out/report"
printf '%s\n' "$out/report/Crosscheck.html"
```

沿用 32 个训练变体得到的 Context 模型和原 Weave 模板，使用固定顺序的单键搜索。各策略独立建图，只复用相同卡带、相同输入路线的模拟器观测。搜索结束后，独立裁判在未改动的同编号卡带上重放路线。统计从起点重放的逻辑帧，包括画面与内存对照，不扣快照复用，不计训练和事后复核。实际用时需另外测量。

打开 Crosscheck.html 可逐帧查看真实重放、切换七组条件和六种策略。预算滑块根据实测停止点截断，不插值估算未完成的逻辑帧。Crosscheck.json 保留逐次命中路线和成本，Crosscheck.csv 有 9,408 条策略记录。Crosscheck-demo.json 包含四种分叉的演示帧。Beacon-goal.json 与 Context-model.json 需要配套使用。
