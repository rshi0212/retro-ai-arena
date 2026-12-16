# 第十六轮 · Stride 自适应试键

[首页](../README.md) · [策略统计](../crates/training/src/stride.rs) · [搜索](../crates/training/src/weave.rs) · [命令行](../apps/studio/src/weave.rs) · [测试矩阵](../tests/stride.rs) · [独立进程复核](../tests/stride_smoke.py) · [实测构建](https://github.com/rshi0212/retro-ai-arena/actions/runs/49726787015)

给智能体一套合法按键，它能根据过去的搜索结果，学会先试哪些键吗？Stride 把发现新的稳定 RAM 状态当作一次有效探索。按键让状态保持不变、退回或转到其他已知节点时，试按次数仍会增加。搜索期间看不到通关标志，进入失败终点也可能被当成新发现。

## 结果

32 个 Weave 变体用于收集经验，224 个变体用于测试。先完成所有搜索，再由独立冷启动回放判定通关路线。下表统计该路线的终点**首次出现的试按序号**，越小越好。每个测试变体独立从同一份历史统计或空表开始。

| 试键方式 | 平均 | 中位数 | 100 次内到达 | 比固定顺序提前 / 相同 / 推迟 |
| --- | ---: | ---: | ---: | ---: |
| 固定顺序 | 137.38 | 132 | 6 | — |
| 仅本局反馈 | 192.04 | 197 | 0 | 3 / 0 / 221 |
| 只读历史统计 | 111.35 | 118 | 87 | 133 / 5 / 86 |
| 历史统计加本局反馈 | 111.09 | 118 | 89 | 136 / 2 / 86 |

**历史经验带来主要收益。** 最后一组的平均首次到达次数比固定顺序少 19.1%。与只读历史相比，在线更新在 51 个变体提前、120 个相同、53 个推迟，平均仅少 0.25 次。仅用本局反馈在 221 个变体上推迟。初期证据很少，几次返回已知状态就可能把常用动作排到后面。保留固定顺序为默认值。

- **完整路线重叠**。训练与测试编号不重叠，但其中 11 个测试变体的完整通关按键在训练图的候选终点中出现过。其余 213 个的平均值为 137.94 和 114.33，改善 17.1%。局部片段仍可能重复。所有变体来自同一原创 NES 测试程序。
- **相反的例子**。101 号固定顺序在第 127 次首次到达，历史加在线反馈在第 82 次到达。47 号从 102 推迟到 118。201 号有两个候选终点，从 98 推迟到 126。报告可以逐步查看差距从何时开始。
- **总成本**。训练使用 12,944 次试按，得到 336 份完整的非起点菜单，覆盖 189 种按键上下文。四个测试组各自仍需 90,608 次逻辑试按和 528,325 个逻辑帧才能完成全图扫描。首次到达由事后复核确认，这个实验没有测量提前停止、推理耗时或实际帧率。

## 直接使用

从成功的 [Actions 工作流](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 下载 Retro-AI-Arena-Stride。解压后打开 Stride.html 即可离线查看。Stride-model.json 可以直接传给 Studio。Stride.csv 有 224 行测试数据，Stride.json 包含四种方式的逐步到达序号。请将统计模型与含路线和测试答案的报告分开，仅向搜索器传入模型。

在两个仓库共同的上级目录运行。使用第十四轮锁定的 [RAE 82f8dfd](https://github.com/rshi0212/rust-ai-emulator/commit/82f8dfd57dcd6ec47865b10e30e555fa066af817)、Rust 和 Python 3.10 以上的标准库。下例先自己收集一局，再迁移到另一局。

```sh
cargo build --release --manifest-path rust-ai-emulator/Cargo.toml --frozen -p rae-host
cd retro-ai-arena
cargo build --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/stride.XXXXXX)
printf 'Working directory %s\n' "$out"
"$host" --make-rom weave 6 "$out/train.nes"
"$host" --make-rom weave 101 "$out/test.nes"
"$studio" "$host" --weave-rom "$out/train.nes" --engine snapshot \
  --policy collect --save-policy "$out/base.json" > "$out/train.json"
play_stride() {
  "$studio" "$host" --weave-rom "$out/test.nes" --engine snapshot \
    --policy online --load-policy "$out/base.json" --memory "$out/local" "$@"
}
play_stride --probes 64 > "$out/partial.json"
play_stride --save-policy "$out/next.json" > "$out/complete.json"
play_stride --verify-memory > "$out/verified.json"
```

只用一局收集的模型与报告中的 32 局模型不同。要复现表中 101 号结果，把解压出的 Stride-model.json 作为起始模型，并使用新的记录目录。

| 命令参数 | 行为 |
| --- | --- |
| 不指定策略 | 沿用原有搜索、动作片段与 Recall 格式 |
| `--policy collect` | 以固定顺序探索，完成后累计到模型。需指定新输出文件 |
| `--policy frozen` | 读取历史统计并排序，不更新。必须加载模型 |
| `--policy online` | 可选加载历史，根据本局反馈更新后续新节点的按键排序 |
| `--load-policy FILE` | 加载可信的本地统计文件，最多 1 MiB，累计上限一百万份完整菜单 |
| `--save-policy NEW.json` | 仅在完整扫描后写入新文件。已有文件拒绝覆盖 |

模型保存每种上下文的完整扫描次数与各键发现新状态的次数。由两者之差得出回到已知状态的次数。没有保存 ROM 身份、RAM、通关标签或完整路线。同一局重复并入模型会重复计数。每局应从原始起始模型恢复，再把新输出用于下一局。与单键扫描、导入动作片段不能同时使用。模型导出和动作片段导出请分开执行。

## 方法和复核

1. 对编号 0 至 255，按 ASCII 字符串 `stride-v1/编号` 的 SHA-256 从小到大取前 32 个训练。保留其余 224 个独立测试。训练程序按完整图的发现边累计，不读取终点裁判信息。训练后不将测试结果写回起始模型。
2. 起点始终使用原顺序完成 2 次空输入校准及 35 次扫描。之后按全局、上一个输入、上两个输入三个层级估计发现率。全局估计为 `(发现数 + 1) / (尝试数 + 2)`，更具体的上下文使用 `(发现数 + 4 × 上一级估计) / (尝试数 + 4)`。使用百万分之一精度的整数运算。缺少数据时沿用上一级估计。
3. 第一次展开某节点时按估计值降序排列全部合法动作，同分保留原顺序。在线组在每次非起点试按后更新。已经排好的菜单保持不变，防止漏键或重复试按。Recall 将策略版本、模式和初始统计指纹纳入实验身份。加载旧试按时重算全部决策，逐条比对请求。
4. 为控制成本，矩阵先用真实模拟器执行固定组，按精确输入历史保留末帧 RAM。其他组只能按请求取回单条 RAM，每条必须恰好消费一次。对照组逐一核对按键、转移图、动作片段和完整覆盖。每组独立冷启动复放所有候选终点。普通 Studio 对未注册的样本仍不判分。
5. 另用 32 个独立 Studio 进程从空表逐局导出，要求与矩阵训练模型逐字节相同。对 37、47、101、201 四个变体再通过真实研究宿主重跑四种模式，核对每步序号、复核图像及部分进度恢复。201 号在普通 Studio 只显示候选，在隔离矩阵中独立判断。

完整复现实验可在上述构建完成后执行。测试脚本会将两个 Rust 工作区连接在临时目录中。

```sh
cargo fetch --locked
sh tests/paired.sh ../rust-ai-emulator stride > "$out/matrix.log"
python3 examples/stride.py "$out/matrix.log" "$out/report"
python3 tests/stride_smoke.py "$studio" "$host" "$out/report"
python3 examples/stride_report.py "$out/report"
printf '%s\n' "$out/report/Stride.html"
```
