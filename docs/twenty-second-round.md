# 第二十二轮 · Horizon 自动回查与试按预算

[项目首页](../README.md) · [上轮 Crosscheck](twenty-first-round.md) · [搜索器](../crates/training/src/weave.rs) · [Studio](../apps/studio/src/weave.rs) · [实验代码](../tests/challenge.rs) · [真实进程测试](../tests/horizon_smoke.py)

在改过失败分支的 Relay 1 号中，第一步按 Select 和按 B 会走进两条不同的路线。两条路线的画面逐帧相同。第 30 次试按，搜索器先找到了按 Select 的路线。固定回查四步在第 58 次试按后提交，事后复核失败。自动模式一直回到起点，在第 164 次试按确认第二个候选，暂停提交。

把这个例子的预算改为 100 次，搜索器会在第 92 次试按后停下。剩下的 8 次既不够确认下一个候选，也不够查完整张图。打开离线复盘页，切换「上限 100 次」和「足额预算」，可以对照这两次运行。

## 九组实验

| 策略 | 提交后复核通过 | 误停 | 发现歧义 | 未完成 | 试按 | 逻辑帧 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 首个即停 | 1,588 | 428 | 0 | 0 | 111,265 | 485,693 |
| 固定一步 | 1,419 | 373 | 224 | 0 | 133,009 | 641,841 |
| 固定四步 | 863 | 257 | 896 | 0 | 215,247 | 1,080,238 |
| 自动回查 | 672 | 0 | 1,344 | 0 | 241,085 | 1,199,015 |
| 全图检查 | 只记录 672 个唯一候选 | — | 1,344 | 0 | 270,144 | 1,322,720 |
| 自动回查，每例至多 100 次 | 0 | 0 | 409 | 1,607 | 180,896 | 877,478 |

自动回查比全图检查少试按 29,059 次（10.76%），逻辑帧减少 9.35%。和固定四步相比，它多试按 25,838 次（12.00%），避免 257 次误停，同时放弃 191 条本可通过复核的路线。未指定回查方式时仍沿用原有行为。

三组对照分别为原版、第二道锁补齐图案、第二道锁复制末帧。每组都只发现一个候选，224 个编号的路线都通过事后复核。自动模式和全图检查在每组都需要 26,656 次试按，**单候选场景没有节省试按**。

其余六组从不同步骤分叉。每个编号都有两个不同的吸收态通过视觉和上下文检查，只有一条路线能通过独立裁判。两条路线包含末尾松键在内的八帧画面全部相同。分叉位置只用于生成测试程序及事后核对。

| 从终点倒数的分叉位置 | 固定四步误停 | 自动检出歧义 | 自动试按 | 全图试按 | 限 100 次检出歧义 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 0 | 224 | 16,191 | 26,656 | 218 |
| 2 | 0 | 224 | 20,235 | 28,672 | 178 |
| 3 | 0 | 224 | 25,686 | 30,688 | 13 |
| 4 | 0 | 224 | 29,808 | 32,704 | 0 |
| 5 | 90 | 224 | 33,631 | 34,720 | 0 |
| 6 | 167 | 224 | 35,566 | 36,736 | 0 |

上限 100 次的运行都独立建图，409 例发现歧义，另外 1,607 例未完成。其中 8 例尚未发现第一个候选。未完成的案例共留下 12,052 次未使用的试按额度。增加预算后可以继续相同的探索顺序。

## 怎样做决定

- `--challenge auto` 需要 `--goal FILE`，与 `--finish-map` 互斥。原有 `--challenge N` 仍然只检查局部范围。单键、组合键、动作先验与 Stride 的兼容限制沿用原规则。
- 首次命中前按原顺序探索。命中后，沿首次发现路线回退一步，从该状态按广度优先补齐可达状态的所有动作。侧路比第一条路线更长也会继续查。当前范围查完才回到更早的状态，直接跳过已经查完的范围。已知动作无需重复试按。
- 每次补边前，计算查完整张图和找到第二个候选各自至少需要的试按次数。前者至少需要试完已发现状态的所有剩余动作。后者对于尚未观察到离开边的已知状态，至少要补齐它的剩余动作。全新状态则至少需要一次发现和一套完整的按键检查。取所有可能结论中的最低值。剩余预算严格小于这个值时暂停。下界随新证据变化，达到下界也可能还要继续探索。
- `goal.challenge` 使用 `horizon/1` 格式。`depth` 是实际执行的最大回退步数，尚未回退时为零。`stages` 按时间顺序记录每段开始时的回退步数、锚点编号 `anchor`、已用试按 `at`、全图已知状态未补齐的动作数 `open` 和下界 `min_extra`。外层 `open` 是停止时的数值。只有首个候选出现后因预算中止，外层才同时给出下界。
- `status` 为 `unique` 时全图只有一个受支持的候选，可以提交。`ambiguous` 表示第二个不同的候选已确认。`none` 表示查完全图没有匹配。`incomplete` 表示预算或状态上限阻止继续。后三者均不提交。成本字段沿用 Crosscheck，追加试按和帧数已经计入总数。

这里的全图仅指在选定输入菜单下、由稳定 RAM 区分的可达状态图，最多 32 个状态。隐藏状态、同一状态经不同路径产生不同画面、目标模板漏检或误检，仍可能改变判断。唯一候选也需要独立复核。Studio 只对已登记的原版指纹给出裁判结论，改版实验的胜负由外部测试在相同编号的原版上重放确定。

## 试用与断点恢复

从 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 下载 Retro-AI-Arena-Horizon，将六份文件放到 `retro-ai-arena/target/horizon`。在两个项目的共同上级目录执行，模拟器使用 [RAE 82f8dfd](https://github.com/rshi0212/rust-ai-emulator/commit/82f8dfd57dcd6ec47865b10e30e555fa066af817)。

```sh
cargo build --release --manifest-path rust-ai-emulator/Cargo.toml --frozen -p rae-host
cd retro-ai-arena
cargo build --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/horizon.XXXXXX)
"$host" --make-rom relay 37 "$out/test.nes"
run_horizon() {
  "$studio" "$host" --weave-rom "$out/test.nes" --engine snapshot --singles \
    --goal target/horizon/Beacon-goal.json --goal-mode fusion \
    --context target/horizon/Context-model.json --challenge auto \
    --memory "$out/memory" "$@"
}
run_horizon --probes 100 > "$out/paused.json"
run_horizon --probes 119 --verify-memory > "$out/resumed.json"
```

原版 37 号在第 66 次试按首次命中，第一轮在第 94 次试按暂停，剩余 6 次低于 9 次的下界。第二轮重新核对已有记录，追加 25 次试按后得到唯一候选，独立复核通过。更换回查模式需另用一个记忆目录。

## 从源码重建

沿用上面的构建和路径变量，使用 Python 3.10 以上标准库。无需预先下载模型。单独复现时先执行上面的构建和路径设置，跳过需要模型的两行 `run_horizon` 调用。

```sh
cargo fetch --locked
sh tests/paired.sh ../rust-ai-emulator beacon > "$out/beacon.log"
python3 examples/beacon.py "$out/beacon.log" target/beacon-stride.json "$out/beacon"
BEACON_GOAL="$out/beacon/Beacon-goal.json" sh tests/paired.sh ../rust-ai-emulator context > "$out/context.log"
python3 examples/context.py "$out/context.log" "$out/beacon/Beacon-goal.json" "$out/context"
CONTEXT_DIR="$out/context" sh tests/paired.sh ../rust-ai-emulator challenge > "$out/challenge.log"
python3 examples/crosscheck.py "$out/challenge.log" "$out/context" "$out/crosscheck"
python3 examples/horizon.py "$out/challenge.log" "$out/crosscheck" "$out/report"
python3 tests/horizon_smoke.py "$studio" "$host" "$out/report" target/challenge-samples
python3 examples/horizon_report.py "$out/report"
printf '%s\n' "$out/report/Horizon.html"
```

实验复用 32 个训练变体学到的 Context 模型和原有视觉模板，九种条件使用相同的 224 个留出编号。各策略单独建图，只缓存相同卡带、相同输入路线的观测。逻辑帧从起点计算，含视觉和内存对照，不扣除快照节省的帧，不计训练与事后裁判。这里没有测量实际耗时或商业游戏表现。

Horizon.html 可脱机查看每段回查、两种预算的实测结果和 1 号的真实重放。Horizon.json 和 Horizon.csv 含 12,096 条策略记录，Horizon-demo.json 保存六组逐帧图像。Beacon-goal.json 和 Context-model.json 是配套的冻结输入。
