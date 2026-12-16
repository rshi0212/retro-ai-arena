# 第十九轮 · Fusion 结合画面、按键与内存判断终点

[项目首页](../README.md) · [第十八轮区域识别](eighteenth-round.md) · [判断规则](../crates/training/src/beacon/fusion.rs) · [Studio](../apps/studio/src/beacon.rs) · [实验代码](../tests/fusion.rs) · [进程复核](../tests/fusion_smoke.py)

只按最后一键也能出现同样的终点信号吗？如果可以，信号可能来自随时都能触发的陷阱。Fusion 在图案匹配后，分别去掉前面的操作和最后一步，再观察两次改动是否影响了同一处内存。这个条件能排除部分陷阱，但需要多步操作才能触发的失败也可能通过。

## 换色重排后的提前提交

沿用第十八轮的 Weave 模板。32 个训练变体中，16 个具有唯一吸收态，学到 101 个像素。测试使用留出的 224 个 Weave 变体，以及未参与训练的 Tempo、Pulse 各 256 个变体。三款原创 NES 程序共用图案。每个变体更换配色、交换两侧的灯、移动图标。两组都使用固定试键顺序，未启用 Stride 或语言模型。

| 样本 | Regions 提前通过 | Fusion 提前通过 | Regions 试按 | Fusion 试按 | Regions 总逻辑帧 | Fusion 总逻辑帧 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Weave | 224/224 | 224/224 | 38,613 | 38,613 | 237,622 | 242,998 |
| Tempo | 256/256 | 256/256 | 35,456 | 35,456 | 351,808 | 362,048 |
| Pulse | 224/256 | 256/256 | 27,392 | 20,832 | 69,952 | 56,128 |
| 合计 | 704/736 | 736/736 | 101,461 | 94,901 | 659,382 | 661,174 |

两组提前提交的路线全部通过独立复核。Regions 漏检的 32 个 Pulse 样本继续补图，仍可在全图复核时找到终点。Fusion 能提前识别这些样本，原因是允许之前亮过的灯在末步再次亮起。两次内存对照负责筛查候选。另将通关图标删去一个角上的像素，两组都在全部 736 个样本上完成全图搜索，Fusion 没有启动对照。

**试按减少 6.47%，总逻辑帧增加 0.27%。** 搜索帧从 650,192 降至 633,808。两组各花 9,190 帧检查画面，Fusion 额外重放 1,472 次，共 18,176 帧。各路线从头计帧，未扣快照复用，也未计训练、独立裁判、校验和报告录制。实际耗时还取决于进程启动等开销。

## 失败路线的独立对照

下表统计单独输入已知失败路线后被识别器误认的次数，与上面的正常搜索分开。测试只改画面，保留失败状态及其转移规则。Weave 两行使用同一批 112 个变体。

| 画面带有完整模板的失败路线 | Regions 误认 | Fusion 误认 |
| --- | ---: | ---: |
| Weave 开局先松键一帧，再按陷阱键 | 112/112 | 0/112 |
| Weave 按通关路线操作，仅将最后一步换成陷阱键 | 112/112 | 0/112 |
| Relay 解开第一道锁后在第二道锁失败 | 128/128 | 128/128 |

Weave 的失败只需要最后一个按键。Relay 的失败同时需要前面的操作和末键，内存差异符合规则。**判断某个状态依赖哪些操作，仍不能判断它是否代表胜利。** 因此 Fusion 仅提供候选，默认设置和计分规则保持不变。

## 识别过程与计量

1. 搜索对某个非起点状态尝试全部 35 种输入，若都回到该状态，才冷启动检查进入它的路线。至少需要一帧先前画面。到达后再松键两帧，观察变化能否保持。
2. 先按 Regions 规则找完整图案。若只找到部分区域，允许其余区域的颜色在更早的帧出现过，但它们必须在末步改变。最终选中的区域中，至少有一个完整区域的每个像素都在原位置首次出现该颜色。形状、局部颜色关系和区域数量仍需全部满足模板。
3. 图案完整时，从冷启动执行两条等长对照路线。第一条只保留最后一键，第二条只去掉最后一键，移除的输入均替换为空输入。各自追加两帧松键，共同输入前缀的内存记录必须一致。
4. 对 2,048 字节匿名 RAM 逐位置比较。原路线末步的值必须改变且保持两帧。每条对照路线的末值也要保持两帧并与原值不同。`contrast.prefix` 和 `contrast.last` 分别记录满足条件的位置数，`joint` 记录交集。交集非空才命中。未做对照时 `contrast` 为 `null`。
5. 实验复用同编号原版的搜索 RAM 轨迹，检查画面时核对末步 RAM。独立裁判在搜索结束后冷启动未改动的卡带，逐像素检查完整的 8×8 通关图标。普通 Studio 仅对已登记指纹签发复核结论，画面改版与其他未知卡带显示 `unscored`。

## 快速试用

使用与第十八轮相同的 [RAE 82f8dfd](https://github.com/rshi0212/rust-ai-emulator/commit/82f8dfd57dcd6ec47865b10e30e555fa066af817)，从两个仓库的共同上级目录运行。这里先用两份 Weave 样本训练小模板。

```sh
cargo build --release --manifest-path rust-ai-emulator/Cargo.toml --frozen -p rae-host
cd retro-ai-arena
cargo build --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/fusion.XXXXXX)
for i in 6 8; do
  "$host" --make-rom weave "$i" "$out/$i.nes"
done
"$studio" "$host" --learn-goal "$out/goal.json" "$out/6.nes" "$out/8.nes"
"$host" --make-rom pulse 7 "$out/test.nes"
"$studio" "$host" --weave-rom "$out/test.nes" --engine snapshot \
  --goal "$out/goal.json" --goal-mode fusion > "$out/test.json"
"$studio" "$host" --check-goal "$out/test.nes" "$out/goal.json" '[128,1,2]' > "$out/check.json"
```

- Pulse 7 在第 77 次试按提交候选。查看 `test.json` 中的 `goal.checks[0]`。严格匹配 `strict` 为 64，最终 `support` 为 101，`contrast.joint` 为 1。该编号未登记，普通 Studio 显示 `unscored`。
- 只有显式给出 `--goal-mode fusion` 才启用此模式。没有模板时照常搜索，只给模板时默认使用固定坐标。要继续补图可加 `--finish-map`。三种识别方式分别使用自己的 `--memory` 目录，恢复时可加 `--verify-memory`。试按预算 `--probes` 只限制搜索。总逻辑帧为 `frames + goal.visual_frames + goal.control_frames`。
- `--check-goal` 直接诊断 1 至 31 帧的 JSON 输入序列，每帧为松键、单键或合法双键的整数掩码。它不检查吸收态、不写搜索记录、不计分。`check.json` 含原路线与两帧松键的 PNG、区域坐标和对照统计。

## 重建数据和离线复盘

从 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 下载 Retro-AI-Arena-Fusion，打开 Fusion.html。六个案例可同步逐帧切换。搜索中的对照只读内存，页面上的对照画面由 Studio 在实验后另行录制。Fusion.json 保留逐次检查，Fusion.csv 汇总同编号搜索，Losses.csv 记录 352 条失败路线，Fusion-demo.json 保存展示帧，Beacon-goal.json 可交给 Studio。

也可在快速试用后用 Python 3.10 以上标准库重建。测试会在 `target/region-samples` 生成少量原创示例。

```sh
cargo fetch --locked
sh tests/paired.sh ../rust-ai-emulator beacon > "$out/beacon.log"
python3 examples/beacon.py "$out/beacon.log" target/beacon-stride.json "$out/beacon"
BEACON_GOAL="$out/beacon/Beacon-goal.json" sh tests/paired.sh ../rust-ai-emulator regions > "$out/regions.log"
python3 examples/regions.py "$out/regions.log" "$out/beacon" "$out/regions"
python3 examples/fusion.py "$out/regions.log" "$out/regions" "$out/report"
python3 tests/fusion_smoke.py "$studio" "$host" "$out/report" target/region-samples
python3 examples/fusion_report.py "$out/report"
printf '%s\n' "$out/report/Fusion.html"
```
