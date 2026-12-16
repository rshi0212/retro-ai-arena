# 第二十三轮 · Pivot 通过替换按键区分候选

[项目首页](../README.md) · [上轮 Horizon](twenty-second-round.md) · [搜索与判别](../crates/training/src/weave/pivot.rs) · [卡带实验](../tests/challenge.rs) · [真实进程验证](../tests/pivot_smoke.py) · [离线复盘](../examples/pivot.html)

Relay 1 号的最后一步，按 A 或右方向键，接下来看到的每一帧都一样。第 60 次试按发现按 A 的路线，第 76 次试按发现按右方向键的路线。上一轮 Horizon 在这里暂停提交。Pivot 查完 119 次建图试按，再做 8 次按键替换，选择右方向键。独立裁判在原版上重放，确认这条路线通关。

## 先试两种结果

从 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 下载 Retro-AI-Arena-Pivot。直接打开包内的 `Pivot.html` 就可以离线对照两条路径。默认展示隐藏状态样本。点击「分叉帧」后前进一步，可看到两幅原本相同的画面出现差别。

运行命令时，把包解压到 `retro-ai-arena/target/pivot`，在两个仓库的共同上级目录开始，使用 [RAE 82f8dfd](https://github.com/rshi0212/rust-ai-emulator/commit/82f8dfd57dcd6ec47865b10e30e555fa066af817)。

```sh
cargo build --release --manifest-path rust-ai-emulator/Cargo.toml --frozen -p rae-host
cd retro-ai-arena
cargo build --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/pivot.XXXXXX)
data=target/pivot
run_pivot() {
  "$studio" "$host" --weave-rom "$data/$1.nes" --engine snapshot --singles \
    --goal "$data/Beacon-goal.json" --goal-mode fusion \
    --context "$data/Context-model.json" --challenge pivot \
    --memory "$out/$1" --probes "$2" --verify-memory
}
run_pivot twin-1 126 > "$out/paused.json"
run_pivot twin-1 127 > "$out/resumed.json"
run_pivot alias-1 144 > "$out/alias.json"
```

- `twin-1.nes` 在第 126 次试按暂停，此时尚欠最后一次替换。提高预算至 127 后，严格检查已有记录，追加一次试按，`goal.challenge.status` 变为 `resolved`。
- `alias-1.nes` 中，第五步按下方向键或左方向键会产生相同的画面和稳定 RAM。之后同按右方向键，一条路线走到了状态 11，另一条仍在状态 10。第 135 次试按发现预测与观测不符，`reason` 为 `diverged`，不提交。
- 两份样本均为测试专用的改版卡带。Studio 可给出选择并冷启动核对路线，未登记的指纹仍然标记为 `unscored`。未提交时为 `not-submitted`。实验的独立裁判在搜索结束后用未伪装终点画面的对应卡带复核。

## 选择依据

`--challenge pivot` 是可选的单键实验，配合 `--singles --goal FILE --goal-mode fusion` 使用，支持 `--context MODEL.json`。与 `--finish-map` 互斥。原有默认策略、固定回查和自动回查保持不变。只用稳定 RAM、按键与视觉判断，不读取游戏编号、ROM 内容、地址含义或裁判结果来选路。

1. 先对每个状态试完空输入和八个单键。只检查所有动作都回到自身的非起点状态。先完成全图，排除第三个匹配。只有一个匹配时直接提交，超过两个时保留判断。
2. 两条路线等长、没有空输入且至少各有三步时，比较每一步的按键作用。按 A、B、Select、Start、上、下、左、右排列。`+` 表示到达该步目标，`.` 表示停在原处，`x` 表示其他去向。单纯统计各类按键的数量容易误判。因此要求同一路线各行都有推进和岔路，整行只需循环平移就能重合。仅当恰好一条路线符合这个假设时才产生初选。
3. 找到首次分叉点，把这一步依次替换为八个单键。分别保留两条路线的后续操作，末尾追加两帧松键。相同的试验只执行一次，共需 8 或 16 次。把实测的最终稳定 RAM 与图上逐步推算的状态对照。任何不符都立即撤回选择。即使预测一致，若其他按键绕路后也到达同一终点，使实际可替换的按键集合发生变化，也保留判断。
4. `--probes` 同时限制建图和替换试验。预算或状态上限阻止完成时不提交。Pivot 使用独立的 Recall 目录标识。提高预算后沿原顺序恢复，不更换已经执行的动作。

`goal.challenge` 的格式为 `pivot/1`。`nodes`、`profiles` 按发现顺序记录候选编号和逐步按键作用。`fork` 从 1 开始计数。`counts` 为仅看数量的对照选择，`proposal` 为按相对位置得到的初选，只有 `goal.candidate` 才表示最终提交。`tests` 逐次保存 `keys`、`expected` 和 `observed`，未知的观测状态记为 `null`。`map_trials` 和 `map_frames` 记录建图成本，`planned` 表示计划做的替换次数。`extra_probes` 和 `extra_frames` 已包含在总成本里。

## 实测效果与代价

沿用原来的视觉模板和 32 个训练变体学到的 Context 模型。每个条件复用相同的 224 个留出编号。下表前三行基于同一批实测记录比较不同选择规则，最后一行包含完整替换试验。

| 十三组共 2,912 例 | 复核通过 | 误停 | 保留判断 |
| --- | ---: | ---: | ---: |
| 首个候选即停 | 2,216 | 696 | 0 |
| 只看按键数量 | 2,464 | 224 | 224 |
| 检查按键相对位置 | 2,240 | 0 | 672 |
| Pivot 加入替换重放 | 2,016 | 0 | 896 |

**原有九组**中，三组只有一个候选的 672 例保持通过。六种分叉位置共 1,344 例，Horizon 都保留判断，Pivot 全部选对。总试按从 241,085 次增至 289,216 次，增加 19.96%。其中完整建图 270,144 次，替换试验 19,072 次。逻辑帧从 1,199,015 增至 1,475,296，增加 23.04%。

**新增四组**各有 224 例，Pivot 全部暂缓提交。

| 条件 | 改动 | 观测结果 |
| --- | --- | --- |
| equal | 末步两个出口各对应两个按键 | 只看数量也无法唯一选择 |
| drift | 末步推进和失败的按键数量反转，保持两类的先后顺序 | 只看数量误停 224 次，检查相对位置后全部保留判断 |
| shuffle | 将一个推进键与一个停留键交换 | 只看数量可选对，按键顺序变化导致 Pivot 放弃这 224 次提交 |
| alias | 分叉时有一个替换键进入隐藏状态，画面与稳定 RAM 暂时相同 | 仅凭相对位置选出的路线都可通过，但实际替换暴露预测偏差，撤回全部 224 次选择 |

因此，在这些样本上，实际替换的收益是发现状态模型的错误。它没有进一步降低相对位置规则的误停率，并减少了 224 次可通过的提交。所有条件共使用 398,982 次试按，含 20,198 次替换。逻辑帧总数 2,012,048，包括画面和内存对照，不扣除快照复用，不计训练与事后裁判。没有测量实际运行耗时。

该方法依赖重复的按键规律和稳定 RAM 对状态的区分能力。若真实胜负与这种规律相反，而按键替换仍然符合预测，仍可能选错。这里验证的是原创 NES 诊断程序，无法据此推断陌生商业游戏的通关率。

## 从源码重建

使用 Python 3.10 以上标准库。先执行上方命令至创建 `out` 目录，无需下载数据包。

```sh
cargo fetch --locked
sh tests/paired.sh ../rust-ai-emulator beacon > "$out/beacon.log"
python3 examples/beacon.py "$out/beacon.log" target/beacon-stride.json "$out/beacon"
BEACON_GOAL="$out/beacon/Beacon-goal.json" sh tests/paired.sh ../rust-ai-emulator context > "$out/context.log"
python3 examples/context.py "$out/context.log" "$out/beacon/Beacon-goal.json" "$out/context"
CONTEXT_DIR="$out/context" sh tests/paired.sh ../rust-ai-emulator challenge > "$out/challenge.log"
python3 examples/crosscheck.py "$out/challenge.log" "$out/context" "$out/crosscheck"
python3 examples/horizon.py "$out/challenge.log" "$out/crosscheck" "$out/horizon"
python3 examples/pivot.py "$out/challenge.log" "$out/horizon" "$out/report"
python3 tests/pivot_smoke.py "$studio" "$host" "$out/report" target/challenge-samples
python3 examples/pivot_report.py "$out/report"
printf '%s\n' "$out/report/Pivot.html"
```

`Pivot.json` 保存候选、逐步按键作用及每次替换记录。`Pivot.csv` 汇总各编号和条件。`Pivot-demo.json` 提供 1 号样本的 95 条真实重放，相同帧只存一次。`Beacon-goal.json` 与 `Context-model.json` 配套使用。两份演示卡带与仓库原始生成器使用相同的 MIT 许可。
