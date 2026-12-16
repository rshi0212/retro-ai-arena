# 第十八轮 · Beacon 跨游戏终点识别

[项目首页](../README.md) · [第十七轮视觉学习](seventeenth-round.md) · [区域匹配](../crates/training/src/beacon/regions.rs) · [Studio](../apps/studio/src/beacon.rs) · [测试矩阵](../tests/regions.rs) · [真实进程复核](../tests/regions_smoke.py)

同一个图标换了位置和颜色，还能识别吗？本轮固定第十七轮学到的 Weave 模板，只改变识别方法。Tempo 需要控制按键节奏，Pulse 需要切换多盏灯。两款程序没有参与训练，但和 Weave 共用部分终点图案。

## 结果

表内为提前提交且通过独立复核的路线数。每行重复使用相同的 736 个编号，其中 224 个来自 Weave 留出集，另两款程序各 256 个。各组均按固定顺序试键，未启用 Stride 或语言模型。

| 画面条件 | 固定坐标合计 | 区域匹配合计 | 区域匹配 Weave | 区域匹配 Tempo | 区域匹配 Pulse |
| --- | ---: | ---: | ---: | ---: | ---: |
| 原版 | 672 | 704 | 224 | 256 | 224 |
| 整体平移 | 0 | 704 | 224 | 256 | 224 |
| 只换颜色 | 0 | 704 | 224 | 256 | 224 |
| 重排布局 | 0 | 704 | 224 | 256 | 224 |
| 换色并重排 | 0 | 704 | 224 | 256 | 224 |
| 换色重排后删去图标一角的一个像素 | 0 | 0 | 0 | 0 | 0 |

**换色并重排**时，两款新程序合计 480/512 条路线提前通过。计入 Weave 后，试按由 333,552 次降至 101,461 次，减少 69.6%。搜索逻辑帧加上画面检查，从 2,412,485 + 9,424 帧降至 650,192 + 9,190 帧，减少 72.8%。按各路线从起点重放计算，未扣快照复用，也未计训练、独立裁判和副本校验。实际耗时需另测。没有提前提交的搜索继续扫描，仍有机会在全图复核时找到通关路线。

**漏检与误认**。六种条件均没有提前提交失败路线。Pulse 有 32 个编号只匹配图标。以 7 号为例，中间的灯在第 1 帧亮起，第 2 帧熄灭，第 3 帧又亮起，无法满足首次出现的要求。单独测试 112 条 Weave 失败路线时，在开头增加一帧空输入，让识别器能看到变化前的画面。把失败图标移到空白处，只有 64 个像素匹配，0 条被误认。再补上一盏亮灯，**112 条全部骗过识别器**。这是单独的图像对照，未加入上表的搜索。原版冷启动复核确认这些路线全部失败。

## 在 Studio 中使用

从 [Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 下载 Retro-AI-Arena-Regions。打开 Regions.html 可离线切换六种画面、查看真实冷启动截图和逐个样本的试按成本。Regions.json 含每次检测的记录，Regions.csv 每行对照同一编号和画面条件。只把 Beacon-goal.json 交给搜索器。

在两个仓库共同的上级目录构建，使用与第十七轮相同的 [RAE 82f8dfd](https://github.com/rshi0212/rust-ai-emulator/commit/82f8dfd57dcd6ec47865b10e30e555fa066af817)。以下示例从两份 Weave 卡带开始训练，完整的 32 份训练流程见下节。

```sh
cargo build --release --manifest-path rust-ai-emulator/Cargo.toml --frozen -p rae-host
cd retro-ai-arena
cargo build --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/regions.XXXXXX)
for i in 6 8; do
  "$host" --make-rom weave "$i" "$out/$i.nes"
done
"$studio" "$host" --learn-goal "$out/goal.json" "$out/6.nes" "$out/8.nes"
"$host" --make-rom tempo 37 "$out/test.nes"
"$studio" "$host" --weave-rom "$out/test.nes" --engine snapshot \
  --goal "$out/goal.json" --goal-mode regions > "$out/test.json"
```

- 未指定 `--goal` 时仍执行原搜索。只指定 `--goal FILE` 或加上 `--goal-mode exact` 均使用固定坐标。只有显式指定 `--goal-mode regions` 才启用区域匹配。两种模式使用同一份 `beacon/1` 模板，Recall 需使用不同的 `--memory` 目录。原有固定坐标记录仍可读取。
- 新模式的 `goal.mode` 为 `regions/1`。查看 `goal.checks[].regions`，其中 `bounds` 依次为左上角横纵坐标、宽、高，`pixels` 为该区域的像素数。`support` 只累计完整匹配的区域。可用 `--finish-map` 继续补图。
- 只有与已登记指纹匹配的卡带才会签发复核结论。改过画面的测试卡带在普通 Studio 中显示 `unscored`。模板命中不会直接计分。

## 复现实验

使用 Python 3.10 以上标准库。在上面的构建后运行以下命令。测试程序在 `target/region-samples` 生成少量原创示例，仅供真实进程复核。

```sh
cargo fetch --locked
sh tests/paired.sh ../rust-ai-emulator beacon > "$out/beacon.log"
python3 examples/beacon.py "$out/beacon.log" target/beacon-stride.json "$out/beacon"
BEACON_GOAL="$out/beacon/Beacon-goal.json" sh tests/paired.sh ../rust-ai-emulator regions > "$out/regions.log"
python3 examples/regions.py "$out/regions.log" "$out/beacon" "$out/report"
python3 tests/regions_smoke.py "$studio" "$host" "$out/report" target/region-samples
python3 examples/regions_report.py "$out/report"
printf '%s\n' "$out/report/Regions.html"
```

1. 沿用 32 个 Weave 训练变体，其中 16 份具有唯一吸收态，得到 101 个共同像素。拆成上下左右相邻的连通区域，每块至少 8 个像素，至少两块，其中至少一块有颜色对比。任一条件不足都拒绝启用新模式。
2. 只有追加全部 35 种输入仍无法离开某一非起点状态时才检查画面。末帧颜色必须在此前所有画面的同一位置都未出现，并在松键两帧后保持不变。若没有先前画面则放弃本次匹配。对这些变化像素也做连通区域分解。
3. 每块图案以左上角为坐标原点，按行扫描并按首次出现顺序给颜色编号。每块可独立平移和换色。相同颜色必须保持相同，不同颜色不能合并。要求形状和颜色编号完全一致，重复图案按数量匹配，不能复用同一块。缩放、旋转、遮挡或与相邻变化粘连都可能导致漏检。
4. 测试程序只修改原创样本的精灵位置、颜色表或图块。按输入序列复用原版模拟器的 RAM，每次视觉检查都用对应画面的卡带冷启动，并核对路线末帧 RAM。搜索结束后另行冷启动未改动的同编号卡带，逐像素核验完整通关图标。真实 Studio 另对三款游戏的 37 号、Weave 128 和 Pulse 7 做进程复核。搜索器没有接触样本身份或判据。
