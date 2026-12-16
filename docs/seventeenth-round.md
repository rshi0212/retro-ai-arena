# 第十七轮 · Beacon 识别候选终点并提前停止

[首页](../README.md) · [视觉学习](../crates/training/src/beacon.rs) · [搜索器](../crates/training/src/weave.rs) · [Studio](../apps/studio/src/beacon.rs) · [测试矩阵](../tests/beacon.rs) · [断点与误判测试](../tests/beacon_smoke.py) · [首次联调](https://github.com/rshi0212/retro-ai-arena/actions/runs/49729279186)

第十六轮的 Stride 提前找到了部分路线，但还要扫描整张图。Beacon 在搜索中主动检查无法离开的状态。如果按键反馈和画面都符合历史经验，就停止搜索并把当前路线送去独立复核。不加 `--goal` 时沿用原有行为。

## 先看结果

沿用 Stride 的 32 个训练变体和 224 个独立测试编号。112 个测试变体包含失败终点。表中“正确”指提前提交后由隔离测试矩阵冷启动确认的路线。完整扫描组和遮挡组不提前提交。

| 搜索方式 | 试按次数 | 搜索逻辑帧 | 额外画面帧 | 正确 / 误停 |
| --- | ---: | ---: | ---: | ---: |
| 完整扫描 | 90,608 | 528,325 | 0 | — |
| 在首个吸收态停止 | 33,915 | 202,385 | 0 | 190 / 34 |
| 固定顺序＋Beacon | 38,613 | 234,832 | 2,790 | 224 / 0 |
| Stride 在线排序＋Beacon | 32,725 | 195,795 | 2,790 | 224 / 0 |
| 固定顺序＋遮挡一个模板像素 | 90,608 | 528,325 | 3,024 | 0 / 0 |

相对完整扫描，单用 Beacon 少试 57.4%，叠加 Stride 少试 63.9%。后者连同画面检查共 198,585 个逻辑帧，减少 62.4%。固定顺序和 Stride 都检查了 258 次终点画面，其中 34 次拒绝了先遇到的失败终点。

试按以输入序列计数，逻辑帧按每条路线从起点重新执行计算。矩阵从实际模拟器生成一份输入到原始 RAM 的映射，各组只能按请求读取一次对应观察。程序断言提前停止组的请求序列恰好是对应完整扫描组的前缀。视觉检查另用模拟器冷启动。逻辑帧没有扣除进程内快照复用，也没有加上副本校验、裁判复核和训练成本。没有测量耗时加速比。

收集训练图需 12,944 次试按。Beacon 和 Stride 在矩阵中共享这些图，Beacon 另外观察 191 帧。分别用独立命令从头训练两份文件时会重复扫描，下载预训练文件可以省去这一过程。

## 识别依据

1. 对每份训练样本完整探索。只保留有且仅有一个非起点吸收态、到达路线至少两帧的图。吸收态表示对代表路线分别追加全部 35 种合法输入后，屏蔽时钟和按键回显的 RAM 都与该状态一致。32 份训练样本中有 16 份符合条件。训练不调用裁判，也不读取通关图标或内存地址的解释。
2. 独立重放选中的路径，额外松键两帧。寻找在路线末帧开始出现、此前该位置未出现过这种颜色、之后两帧颜色不变的像素。跨样本取位置与颜色的交集，得到 101 个像素。模板只含格式、样本数和像素位置与颜色。
3. 测试期间用相同的吸收态条件触发图像检查。所有像素都匹配时才提交候选。否则继续搜索，直至另一次命中、扫描完成、预算耗尽或达到状态上限。遮挡对照只改变识别器最后一次观察中的一个位置，224 个样本都回退到完整扫描。
4. 停止后才调用裁判。测试矩阵使用独立冷启动的完整图标判断。日常 Studio 仍需已登记的卡带指纹，并另起两个普通进程重放，要求 RAM 和画面一致。没有登记的样本只报告候选。即使有模板，也不能将它直接当作竞赛成绩。

**128 号反例**。固定顺序第 72 次确认第一个吸收态，0 个模板像素匹配，继续搜索。第 175 次第二个吸收态匹配全部 101 个像素。测试矩阵确认后一条路线通关，普通 Studio 对 128 号报告 `unscored`。另一项测试用刻意错误的模板诱导 202 号提交失败路线，独立复核报告 `rejected`。

## 直接使用

从成功的 [Actions 工作流](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 下载 Retro-AI-Arena-Beacon。解压后打开 Beacon.html，可对比两张真实终点截图、切换策略和筛选失败样本。Beacon.csv 为逐个变体对照，Beacon.json 记录每次检查和实测成本，Beacon-demo.json 保存 128 号冷启动画面。仅把 Beacon-goal.json 和 Stride-model.json 交给 Studio 搜索。

以下命令在两仓库共同的上一级目录运行。使用 Rust、Python 3.10 以上标准库和锁定的 [模拟器版本](https://github.com/rshi0212/rust-ai-emulator/commit/82f8dfd57dcd6ec47865b10e30e555fa066af817)。示例从两份训练样本开始，目标卡带为 101 号。

```sh
cargo build --release --manifest-path rust-ai-emulator/Cargo.toml --frozen -p rae-host
cd retro-ai-arena
cargo build --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/beacon.XXXXXX)
printf 'Working directory %s\n' "$out"
for i in 6 8 101; do
  "$host" --make-rom weave "$i" "$out/$i.nes"
done
"$studio" "$host" --learn-goal "$out/goal.json" "$out/6.nes" "$out/8.nes"
play_beacon() {
  "$studio" "$host" --weave-rom "$out/101.nes" --engine snapshot \
    --goal "$out/goal.json" --memory "$out/history" "$@"
}
play_beacon --probes 64 > "$out/partial.json"
play_beacon > "$out/search.json"
play_beacon --verify-memory > "$out/verified.json"
play_beacon --finish-map > "$out/complete.json"
```

- `--learn-goal` 接受 2 至 64 份不同的卡带，使用快照引擎完整探索，只写新文件。至少两份有效样本和八个共同像素才会导出。小样本命令用于演示，完整复现请使用下方脚本。
- `--goal FILE` 启用视觉检查。可附加 `--policy online --load-policy Stride-model.json`。不与单键扫描、导出动作片段和写策略文件同时使用。只加载自己信任的本地模板。
- `stop=candidate` 表示提前停止。查看 `goal.candidate`、`goal.checks` 和 `goal.verdict`。后者可为 `verified`、`rejected`、`unscored` 或 `not-submitted`。未完成的图不输出全图终点集合。检查所需额外进程与帧数分别见 `goal.visual_processes` 和 `goal.visual_frames`。
- `--finish-map` 使用相同模板，命中后也继续扫描，允许从提前停止的位置补完整图。补完后再次读取相同目录请保留这个参数，避免只读取更短的历史。模板、模式或起始策略改变时请使用新目录。恢复会重新观察画面，日志只保存试按和 RAM。

## 完整复现和限制

在上述构建后运行。测试脚本会重训 32 个样本并核对模板，真实 Studio 重跑 37、47、101、128 号的两种模式，另外检查预算边界、损坏文件、错误模板、严格复核和继续扫图。

```sh
cargo fetch --locked
sh tests/paired.sh ../rust-ai-emulator beacon > "$out/matrix.log"
python3 examples/beacon.py "$out/matrix.log" target/beacon-stride.json "$out/report"
python3 tests/beacon_smoke.py "$studio" "$host" "$out/report"
python3 examples/beacon_report.py "$out/report"
printf '%s\n' "$out/report/Beacon.html"
```

同一测试程序的画面布局和规则相似。测试编号互斥，仍有 11 个测试变体的完整通关路线在训练图中出现过。唯一吸收态也可能是失败，多个状态可能共享同一幅画面或稳定 RAM。模式因此保持可选，不能将本轮结果推广到陌生游戏、移动界面或隐藏状态不同的场景。
