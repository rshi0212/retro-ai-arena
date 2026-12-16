# 第二十轮 · Context 从历史终点学习画面变化

[项目首页](../README.md) · [上轮 Fusion](nineteenth-round.md) · [学习规则](../crates/training/src/beacon/context.rs) · [Studio](../apps/studio/src/beacon/context.rs) · [测试矩阵](../tests/context.rs) · [进程复核](../tests/context_smoke.py)

第十九轮的 Relay 反例能同时骗过图案和按键对照。第二道锁失败时，特意让一盏灯和通关图标亮起来。只有先解开第一道锁，再按下陷阱键，才会出现这个画面。前面的操作和末键都影响内存，Fusion 因而认定这是一条候选路线。

Context 增加一个问题。末步前后的图案数量变化，在以往的地图里出现在哪些终点？例如 Relay 1 号的真实路线在末步前亮着两盏灯。第二道锁的失败画面即使完整复制三灯全亮的最后一帧，前一帧仍没有亮灯。

## 结果

32 个原版 Relay 变体用于学习，另外 224 个用于测试。同一接线的两种分支分布一起划入训练或测试，详见 [固定编号](../tests/context.rs)。每行重复使用相同的 224 个测试编号。两组均按相同顺序搜索空输入和八个单键。没有启用 Stride 或语言模型。

| 画面条件 | Fusion 提前通过 | 加入 Context 后提前通过 | Fusion 试按 | Context 试按 | 全图有多个候选 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 原版 | 224/224 | 224/224 | 13,707 | 13,707 | 0/224 |
| 第二道锁失败时补上亮灯和通关图标 | 134/224 | 224/224 | 9,860 | 13,707 | 0/224 |
| 第二道锁失败时复制全部通关精灵 | 134/224 | 224/224 | 9,860 | 13,707 | 0/224 |
| 最后一道锁失败时复制全部通关精灵 | 169/224 | 169/224 | 12,897 | 12,897 | 224/224 |

**少误停的代价**。第二道锁的两组伪装各有 90 个变体先遇到假终点。Context 跳过它们，继续寻找通关路线。每组多花 3,847 次试按，总逻辑帧从 39,254 增至 60,734。完整搜索每组需要 26,656 次试按，这两组各需 126,560 个逻辑帧。逻辑帧合计搜索、画面检查和两种内存对照，不计训练、独立复核、报告录制和快照节省。Context 复用 Fusion 已取得的画面。

**无法区分的结局**。最后一道锁的成功与失败路线只差最后一键。在伪装卡带上，整段画面都相同，两个终点也都满足内存对照。先遇到失败的 55 个变体仍会误停。运行 `--finish-map` 后，224 个变体均找到两个候选，报告标为 `ambiguous`，不提前提交。歧义提示无法替代独立裁判。

**另外两项诊断**不计入上表。

- 逐条重放第十九轮指定的 128 条失败路线。Fusion 命中 128 条，加入 Context 后命中 0 条。其中 16 个编号的原版参与了训练，其余 112 个编号均留出。这项诊断固定输入路线，和搜索时先遇到哪个终点是两个问题。
- 每个留出变体取一条第二道锁失败路线，前置四帧空输入，凑成与通关路线相同的六帧。逐像素确认最后画面相同、前一帧不同。224 条均通过 Fusion，Context 全部报告证据冲突，未接受。模型输入不含路线长度。

## 如何学习

1. 沿用 [第十八轮](eighteenth-round.md) 的 Weave 模板。Relay 接受组合输入时只回显其中一键。单键模式能在起点识别并排除这个瞬时回显。发现吸收态仅意味着测试过的九种输入都无法离开，不能推广到任意组合键。
2. 对每份训练卡带单独完成单键搜索。只比较至少两帧的终点路线，要求至少两条，且恰有一条通过 Fusion。将唯一命中路线和其他终点分别计数。没有唯一命中或地图不完整时，跳过整份样本。32 份训练地图共试按 3,808 次，另检查画面 1,216 帧、内存对照 512 帧。
3. 使用路线的第一帧作参照，在末步前一帧和抵达帧分别统计完整模板图案的出现次数。抵达帧的变化还要保持两帧。形状和局部颜色关系沿用 Regions，允许同一图案出现多次。此模板的向量依次为图标数和亮灯数。模型只保存计数和模板摘要，不保存游戏编号、内存地址、按键或裁判反馈。
4. 搜索时先过 Fusion。只有相同的前后组合在至少两份历史地图的唯一命中路线上出现，且从未出现在其他终点，Context 才接受。其他情况记录为 `opposed`、`conflict` 或 `unknown`，继续搜索。按顺序查看 `goal.checks[].context` 的 `scene`、`before`、`after` 和 `pair`。后三个字段的计数依次对应唯一命中和其他终点。
5. 这是一种弱监督学习。历史唯一命中也可能错误。训练没有读取真实胜负，模型的适用范围取决于历史地图和共同图案。独立复核在搜索结束后，使用同编号未改动的卡带冷启动，检查完整通关图标。Studio 仍只对已登记指纹给出评分，修改画面的卡带显示 `unscored`。

## 快速运行

从两个仓库的共同上级目录开始，使用 [RAE 82f8dfd](https://github.com/rshi0212/rust-ai-emulator/commit/82f8dfd57dcd6ec47865b10e30e555fa066af817)。这个小示例从两份 Weave 样本学习模板，再从两份 Relay 样本学习历史记录。

```sh
cargo build --release --manifest-path rust-ai-emulator/Cargo.toml --frozen -p rae-host
cd retro-ai-arena
cargo build --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/context.XXXXXX)
for i in 6 8; do
  "$host" --make-rom weave "$i" "$out/weave-$i.nes"
  "$host" --make-rom relay "$i" "$out/relay-$i.nes"
done
"$host" --make-rom relay 37 "$out/test.nes"
"$studio" "$host" --learn-goal "$out/goal.json" "$out/weave-6.nes" "$out/weave-8.nes"
"$studio" "$host" --learn-context "$out/goal.json" "$out/model.json" "$out/relay-6.nes" "$out/relay-8.nes"
"$studio" "$host" --weave-rom "$out/test.nes" --singles --engine snapshot \
  --goal "$out/goal.json" --goal-mode fusion --context "$out/model.json" > "$out/run.json"
"$studio" "$host" --check-goal "$out/test.nes" "$out/goal.json" '[32,32,4,4,64,8]' \
  --context "$out/model.json" > "$out/check.json"
```

Relay 37 在第 66 次试按提交，`goal.verdict` 为 `verified`。诊断命令仅报告候选证据。两条命令都可去掉 `--context FILE` 查看 Fusion 基线。Context 仅配合 Fusion 使用，其他模式及原默认行为保持不变。小示例与完整实验的模板摘要不同，模型必须与训练时的模板配套使用。

- 加上 `--finish-map` 后查看 `goal.context.audit`。完整地图上分别标记 `none`、`unique` 或 `ambiguous`，`nodes` 列出命中节点。预算不足或达到状态上限会标记 `incomplete`，即使已经找到一个候选。
- 支持 `--memory DIR` 和 `--verify-memory`。模板、模型摘要和单键模式参与实验身份校验。不同训练模型和未加载模型的搜索分别使用自己的目录。

## 重建完整实验

在 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 下载 Retro-AI-Arena-Context，打开 Context.html 可离线比较真实画面和全部 224 个编号。Context.json 包含训练编号、逐次检查和两项额外诊断。Context.csv 每行对应一个编号、画面条件和运行模式。Context-demo.json 保存演示画面。使用 Beacon-goal.json 和 Context-model.json 可直接运行搜索。

也可在快速运行后，使用 Python 3.10 以上标准库重建。实验程序在 `target/context-samples` 下生成原创测试卡带。

```sh
cargo fetch --locked
sh tests/paired.sh ../rust-ai-emulator beacon > "$out/beacon.log"
python3 examples/beacon.py "$out/beacon.log" target/beacon-stride.json "$out/beacon"
BEACON_GOAL="$out/beacon/Beacon-goal.json" sh tests/paired.sh ../rust-ai-emulator context > "$out/context.log"
python3 examples/context.py "$out/context.log" "$out/beacon/Beacon-goal.json" "$out/report"
python3 tests/context_smoke.py "$studio" "$host" "$out/report" target/context-samples
python3 examples/context_report.py "$out/report"
printf '%s\n' "$out/report/Context.html"
```
