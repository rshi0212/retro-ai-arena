# 第十三轮 · Weave 混合按键与 Tempo 位置对照

[首页](../README.md) · [搜索器](../crates/training/src/weave.rs) · [Studio](../apps/studio/src/weave.rs) · [卡带与生成器](https://github.com/rshi0212/rust-ai-emulator/blob/7cdf1a996ed8b5e694d347861323407a1c973cef/docs/thirteenth-round.md) · [原始 CPU 记录](../tests/fixtures/rotation.json)

第十三轮把两个问题分开实验。Weave 由 Rust 控制器从 RAM 中识别动作段，测试动作能否跨卡带重新组合。Tempo 用两个语言模型选择接键，让每个候选轮流占据菜单中的每个位置。

## 看回放

在成功的 [Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 推送记录下下载 `Retro-AI-Arena-Weave`，解压打开 `Weave.html`。不需要网络或模型。选择卡带后，点帧格或按左右方向键查看当帧输入。间隔对应从转移中推断出的回退点，S 和 T 分别表示 Select 和 Start，0 表示全松开。下拉框可查同一状态下其他按键的实测去向。202 号可切换两个终点。模型对照页可以复核每次轮换的候选位置与还原后的票数。

- `Weave.json` 保存完整状态图、首次出现次序、回退点、候选路线及独立回放的逐帧 PNG。`Weave.csv` 保存每场汇总。
- `rotation.json` 保存 252 条模型输入摘要和原始选择。`votes.json` 保存每轮候选位置、投票、补试记录和模型权重摘要。
- 样本来自同一原创 NES 生成器。结论限于这组有结构的输入任务，不代表实时游戏能力。

## 动作换序后可以复用吗？

| 卡带 | 策略 | 观测状态 | 吸收态 | 首次到达通关状态的试验序号 | 完整试验数 | 通关帧 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 37 | 无经验 | 10 | 1 | 113 | 352 | 9 |
| 37 | 仅单键和松键 | 1 | 0 | — | 11 | — |
| 101 | 无经验 | 10 | 1 | 127 | 352 | 9 |
| 101 | 复用 37 的动作段 | 10 | 1 | **47** | 352 | 9 |
| 47 | 无经验 | 11 | 1 | 102 | 387 | 10 |
| 47 | 复用 37 的动作段 | 11 | 1 | 102 | 387 | 10 |
| 202 | 无经验 | 12 | 2 | 105 | 422 | 10 |

37 号学到的三段动作按数值排序后保存。101 号打乱顺序，重新组合后首次到达提前了 80 次，减少 63.0%。47 号改变了有效动作，未见收益。**两个对照的完整搜索量均未下降**。这里的首次到达由裁判事后定位，控制器当时不知道该状态是否通关。试验序号不代表时间，未包括在 37 号上学习的成本。

### 探索与裁判怎样分开？

1. 探索器只接收合法输入、匿名 RAM 和可选的动作片段。默认有松键、8 个单键和 26 个双键，同时排除相反方向。第一轮固定扫描起点，加上两次额外的连续等待，过滤等待时变化的字节与逐键回显。将一帧松键作为初始状态参照，假设起点可以等待。
2. 每个已发现状态保存首次到达它的按键前缀。优先展开最新发现的状态。每次从冷启动执行前缀再加一帧，宿主的 SEAL 命令从初始状态重放并逐帧核对 RAM 及最终机器状态。完整搜索每个代表前缀的全部输入一次。两个前缀即使 RAM 相同也可能含有不同隐藏状态，本轮没有证明它们在任意游戏中等价。
3. 若一个非终点状态超过半数的输入会返回某个祖先或自身，就把它当作回退目标。沿唯一路线在回退点切段，去重排序。旧经验只调整下一键的试验顺序。完整段可以任意拼接，失配时回到默认菜单。保留所有其他候选，禁止将地址、关卡名和成绩写入经验。
4. 只有完整展开后才报告非初始且所有输入都回到自身的状态。202 号有两个，一个在第 1 帧进入失败，另一个在第 10 帧通关。搜索器保留两者且拒绝导出经验。裁判在搜索结束后才依据已登记的 SHA-256 和完整图标复核，每条候选路线单独冷启动两次，核对逐帧 RAM 和图像。未登记卡带不计分。
5. [参数矩阵](../tests/paired.rs) 使用同一搜索器，在进程内缓存 NES 前缀以节省测试时间。256 组均找到可由冷启动复现的通关路线，其中 128 组还保留另一个吸收态。矩阵检查生成器约定的像素与长度，表中完整裁判仅适用四个登记样本。

## 调换菜单后模型还会选相同按键吗？

[原始 CPU 实验](https://github.com/rshi0212/retro-ai-arena/actions/runs/49709599611)使用第十二轮三张 Tempo 卡带，正反两种菜单，每场三段。每段轮换七次，共 2 × 3 × 2 × 3 × 7 = 252 次推理。先将位置换算为原始按键，再按唯一最高票选择。并列时回退到原菜单第一项。选错后仍按原顺序补试。候选行动前的观察与[上一轮](twelfth-round.md)逐轮匹配。

| 策略 | 选择第二项 | 并列回退 | 首次命中 | 六场试验总数 | CPU 前向合计 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 固定第一项 | — | — | 2 / 18 | 378 | — |
| 固定第二项 | — | — | 4 / 18 | 376 | — |
| SmolLM2 135M INT8 轮换 | 124 / 126 | 18 / 18 | 2 / 18 | 378 | 22.58 秒 |
| SmolLM2 360M INT8 轮换 | 118 / 126 | 12 / 18 | 2 / 18 | 375 | 45.97 秒 |

360M 仅比固定第二项少一次试验，首试命中还少两段。不能据此推断有稳定优势。原始耗时只统计 CPU 前向计算。常规 CI 用本地回环重放记录，核对 252 个输入摘要、原始菜单、最大分值和票数，无需下载权重。手动工作流的 `cpu_trial` 可重新执行推理。`--balanced` 只适用于 `--timing-rom` 的模型模式，调用次数变为每段七次，云端使用会相应增加请求。

## 复现

在两个仓库的共同上级目录执行。模拟器使用 [7cdf1a9](https://github.com/rshi0212/rust-ai-emulator/commit/7cdf1a996ed8b5e694d347861323407a1c973cef)。以下命令只需 Rust 工具链、Python 3.10+ 标准库和已锁定的 Cargo 依赖。

```sh
cargo build --manifest-path rust-ai-emulator/Cargo.toml --release --frozen -p rae-host
cd retro-ai-arena
cargo build --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/weave.XXXXXX)
python3 examples/weave.py "$studio" "$host" "$out/report"
python3 examples/rotation.py "$studio" "$host" "$out/rotation"
cp "$out/rotation/"*.json "$out/report/"
python3 examples/weave_report.py "$out/report"
printf '%s\n' "$out/report/Weave.html"
```

单独测试一次动作迁移，使用上面的变量。

```sh
"$host" --make-rom weave 37 "$out/a.nes"
"$host" --make-rom weave 101 "$out/b.nes"
"$studio" "$host" --weave-rom "$out/a.nes" --save-prior "$out/moves.json"
"$studio" "$host" --weave-rom "$out/b.nes" --prior "$out/moves.json"
```

`--probes` 设试验预算，默认最多 1122 次、32 个状态，双键模式下限 37 次，`--singles` 下限 11 次。预算或状态数耗尽时不报告终点。`--singles` 与 `--prior` 互斥。`--save-prior` 只新建文件，遇到歧义或证据不足会返回错误。仅对自行编写或有权使用的卡带测试。
