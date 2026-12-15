# 第十轮 · 从未通关的记录继续探索

[首页](../README.md) · [学习策略](../crates/training/src/causal.rs) · [试验与复核](../apps/studio/src/learn.rs) · [原始数据](../tests/fixtures/relay.json) · [自制卡带](https://github.com/rshi0212/rust-ai-emulator/blob/999b3a5c118ee4b0d634398c786a1516c1a417a8/docs/tenth-round.md)

## 直接查看 22 份运行记录

在竞技场仓库根目录执行。Python 标准库即可生成离线网页。

```sh
python3 examples/learn_report.py tests/fixtures/relay.json relay.html
```

选择 Relay 165 的自适应续局，切到第二轮。这个状态只有一个按键能从上一状态到达。进入后所有单键松开时都与等待相同。第三轮尝试有三个按键能到达的状态，发现还有后续变化。此后控制器会优先挑选类似的分支。点击各个按键可查看配对数值。列表里的状态编号只在本局内有效。

## 同一预算的结果

每轮展开一个状态，分别试等待和八个单键。每种输入保持一帧，再松开一帧。表中数字为首次达到独立视觉判据时的累计试验序号。每个选手最多八轮、72 次新试验。首局与续局累计计数，复核成本另列。横线表示未达标。

| 选择方法 | Relay 37 | Relay 165 |
| --- | ---: | ---: |
| 自适应，RAM 与画面 | 50 | 59 |
| 自适应，仅 RAM | 50 | 59 |
| 自适应，仅画面 | — | — |
| 固定先试少见结果 | 50 | — |
| 按发现先后探索 | — | — |
| SmolLM2-135M，CPU | — | — |
| SmolLM2-360M，CPU | — | — |

- 两份样本的首轮对照均能区分按键回显与持续状态。Relay 37 的相应偏移为十六进制 24 和 65，Relay 165 为 34 和 65。自动计时在两组中一同变化。推断只说明干预在这两个观察点的效果，不能直接断言某一地址是分数、生命或坐标。
- 只看画面的控制器把第一次隐蔽推进与原地等待合并，展开两个状态后已无待选项。三种观察模式仅影响识别状态所用的信息，赛后诊断均保存两种通道的差异。模型组使用融合模式，仅向模型传递路线、稳定非零 RAM 和像素差异数。
- 两份样本的自适应探索分别在第 50 和 59 次试验首次达标。带测量间隔的最短达标前缀为 11 帧。冻结探索后，对每条新发现的路径尝试删除测量用的松开帧，分别找到 6 帧解。重新从冷启动逐帧复核两次。6 帧是这次实验找到的长度，不对未知游戏作最优保证。
- 首次运行四轮都未达标。重新启动后先复核 36 次旧试验，再做 36 次新试验。两次四轮与直接八轮产生相同的状态图、决策顺序及最终路线。恢复避免重复决策，仍需花费模拟器重放时间。运行成本还包括空输入校准、每次新试验的一次独立复查、路线压缩和获胜复核。
- [双模型 CPU 实验](https://github.com/rshi0212/retro-ai-arena/actions/runs/49599397435)使用 GitHub Actions 上的 ONNX Runtime 与[上轮相同的权重](ninth-round.md)。双模型步骤通过，随后修正了格式检查指出的排版问题。135M 的 14 次请求都选第二项，360M 的 11 次请求中有 6 次选第一项、5 次选第二项。恢复时没有重新调用旧轮次的模型。两款模型均只选待展开状态，实际试键由 Rust 控制器执行。本次未使用在线推理。

## 选择、记忆和裁判的边界

1. 每个分支从相同按键前缀冷启动，对齐比较按下与松开两帧。按下才有差异记为短暂，松开才出现记为延迟，两帧都有差异记为持续。状态识别使用松开后的观察，并排除空等八帧期间自行变化的字节和像素。较慢的变化、不同历史产生的同一观测、闪烁或其他时序都可能误导这种方法。
2. 记录首次发现该状态时有多少个单键抵达同一结果。按这个数量分组。若任一按键松开后与等待结果不同，称该状态有响应。每组的估计值为「有响应状态数加一」除以「已展开状态数加二」。自适应策略按估计值从高到低试探，平局先选较少单键能到达的状态，再按发现顺序选择。无响应的状态也可能是终点。学习的是响应频率，未训练语言模型权重。
3. 可选记录保存选择编号、各轮输入与 RAM 和末两帧原始画面的联合摘要。目录按 ROM 指纹、版本、策略或模型名、端口、图像开关、观察模式和等待帧数隔离。恢复时先验证历史和选择的合法性，失败直接退出。请使用可信目录，变更模型权重时更改名称或目录。摘要无法证明记录的作者身份。
4. 裁判在探索结束后才核对卡带 SHA-256 和完整终点图标。仅登记的样本能获判，未知文件可以探索但不颁发成绩。赛后路线压缩不参与探索策略的学习。16 轮上限覆盖本目录下该身份的累计历史，使用新目录可重新开始。
5. [配对测试](../tests/paired.rs)另在 256 个 Relay 参数上检查仅 RAM 的自适应和固定策略。测试工具从冷启动复现前缀后在进程内复制状态，减少重复执行。控制器只收到未标注 RAM 和占位画面。预期地址及图标仅用于赛后断言。参数变体均来自同一份生成器，这些结果不能外推到商业游戏。

## 自行运行

从两仓库的共同上级目录开始。使用 [999b3a5](https://github.com/rshi0212/rust-ai-emulator/commit/999b3a5c118ee4b0d634398c786a1516c1a417a8) 或兼容宿主。导出与生成命令要求新的文件名。

```sh
cargo build --manifest-path rust-ai-emulator/Cargo.toml -p rae-host --release --frozen
cd retro-ai-arena
cargo build -p arena-studio --locked
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/learn.XXXXXX)
"$host" --make-rom relay 165 "$out/sample.nes"
for label in first resume; do
    "$studio" "$host" --learn-rom "$out/sample.nes" --rounds 4 \
        --memory "$out/history" --export "$out/$label.html"
done
python3 examples/learn_trial.py "$studio" "$host" "$out/comparison"
python3 examples/learn_report.py "$out/comparison/results.json" "$out/compare.html"
printf '%s\n' "$out"
```

`--rounds` 为本次新增轮数，默认 8。可选 `--boot 0..16`、`--sense ram|video|fused` 和 `--policy adaptive|rare|fifo`。默认使用融合和自适应策略。第三条及后续试验会接着恢复同一目录内的进度，累计到 16 轮或没有待展开状态为止。

也可将内置策略替换为一个 `--local MODEL`、`--node PORT MODEL` 或 `--cloud MODEL`。模型从最早的至多八个待展开状态中选择。仅支持融合输入，可显式增加 `--vision` 发送 PNG。云端接口需要 `OLLAMA_API_KEY`，可能计费。只向获准服务提供有权共享的观察数据。复现本次两款模型时，按[第九轮说明](ninth-round.md)准备环境及权重，再用新目录运行以下命令。

```sh
target/cpu/bin/python examples/learn_trial.py "$studio" "$host" "$out/cpu" --models target/smollm target/large
python3 examples/learn_report.py "$out/cpu/results.json" "$out/cpu.html"
```
