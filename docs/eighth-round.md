# 第八轮 · 让模型选择探索顺序

[首页](../README.md) · [规划接口](../crates/model/src/lib.rs) · [执行器](../apps/studio/src/planning.rs) · [裁判](../crates/referee/src/lib.rs) · [联调测试](../tests/planning_smoke.py)

## 谁负责什么

模型每次选择一个尚未展开的状态。Rust 控制器从冷启动复现该状态的已知路线，分别追加等待和八个单键。一次选择对应九次独立试验。模型不会看到完整地图、游戏编号、文件名、通关判据或评分结果。它也不能直接提交任意内存操作。只有一个待测状态时自动执行，不调用模型。

实验使用逐步模式。控制器把整条按键序列交给宿主，减少每帧跨进程等待。游戏仍按原来顺序逐帧执行。这项测量没有实时截止，不能据此宣布模型已经能以每秒 60 帧独立操作。

## 快速复现

从两个仓库的共同父目录执行。已有仓库可跳过克隆。使用近期稳定版 Rust。持续集成使用[指定的模拟器提交](https://github.com/rshi0212/rust-ai-emulator/commit/374e7ffe777672f1ba6a05fca27c3e7400cc00a5)。

```sh
git clone https://github.com/rshi0212/rust-ai-emulator.git
git clone https://github.com/rshi0212/retro-ai-arena.git
cargo build --manifest-path rust-ai-emulator/Cargo.toml --release --frozen -p rae-host
cd retro-ai-arena
cargo build --release --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/release/arena-studio
mkdir -p artifacts
out=$(mktemp -d artifacts/plan.XXXXXX)
"$host" --make-rom dock 37 "$out/dock.nes"
"$host" --make-rom pulse 37 "$out/pulse.nes"
"$studio" "$host" --plan-rom "$out/dock.nes" --export "$out/first.html"
"$studio" "$host" --plan-rom "$out/dock.nes" --reverse --export "$out/reverse.html"
printf '%s\n' "$out"
```

打开两个 HTML。切换首通耗时、最短路线排序，点击不同选手和轮次，查看当时可见的状态、选择结果、九次试验和目标画面。报告以首次到达的画面代表该状态。展示的回放速度仅为浏览方便。重复导出需要新文件名。

| 参数 | 含义 |
| --- | --- |
| `--rounds N` | 每位选手 1 至 16 轮，默认 16 轮。没有待测状态会提前结束 |
| `--boot N` | 每次试验先等待 0 至 32 帧，默认 0。等待也计入路线长度 |
| `--reverse` | 在同一候选集合内倒转展示顺序。保留按发现先后选择的对照组语义 |
| `--local MODEL` | 连接回环地址的 Ollama，端口 11434 |
| `--node PORT MODEL` | 指定回环地址端口，可反复使用，分别接入不同服务 |
| `--cloud MODEL` | 显式连接 Ollama Cloud，需要环境变量 `OLLAMA_API_KEY` |
| `--vision` | 附上各个候选状态的 PNG，仅可在配置模型时使用 |

最多配置八个外部选手，始终附带三个固定策略。选手逐个运行，互相不共享图、按键、成绩或模型历史。回环端口请使用可信任的本地服务。启用外部选手将发送候选路线、过滤后的非零工作 RAM 字节和相对起点的变化像素数。启用图像后还会发送截图。云端推理可能计费，只使用允许向相应服务提供观察数据的游戏。

```sh
"$studio" "$host" --plan-rom "$out/dock.nes" --local qwen3:8b --export "$out/local.html"
"$studio" "$host" --plan-rom "$out/pulse.nes" --node 11434 "$LOCAL_MODEL" --cloud "$CLOUD_MODEL" --export "$out/pair.html"
```

这些命令要求相应的模型服务可用。第二条命令先在本机环境中设置两个模型名及云端密钥。模型仅需返回形如 `{"choice":1}` 的对象，索引从 0 开始。超出范围、重复字段、附加操作、无效回复与连接失败会使该选手失败。其他选手继续，进程最后返回非零状态。失败者不参与排名。

## 同条件与复核

1. 每个选手独立等待并观察连续八帧，过滤会自行变化的 RAM 和像素。使用稳定 RAM 与稳定像素共同区分状态，只保留首次到达的路线。该方法继承了[第七轮的限制](seventh-round.md)，同一可见状态可能隐藏不同的历史。
2. 每轮展示最早发现的最多八个待测状态。FIFO 选择其中最早发现者，Recent 选择其中最新发现者，Second 在有选择时总选第二个展示位置。候选只有一个时，所有选手自动选择它。
3. 每次探索都使用模拟器的普通会话和手柄输入。宿主在封存前重放整条路线。所有探索结束后，竞技场再启动独立进程，改用逐帧输入复跑每一次试验，对比末帧全部 RAM 与原始像素。最短达标路线再完整执行两遍，逐帧比较两种观察并检查终点标记第一次出现的位置。
4. 裁判只对 Dock 37 和 Pulse 37 的指定 SHA-256 文件检查完整的 8×8 终点图案。其他文件仍报告探索和复核记录，`profile` 与 `finish` 为空，不建立成绩榜。可运行 `"$studio" "$host" --plan-rom ./roms/own.nes --boot 24 --rounds 4` 检查自己的兼容文件。
5. `first_probe` 是首次到达终点的试验序号。`clear_us` 从该选手开始校准到首次达标试验执行完毕，含前序尝试、模型请求和宿主封存，不含模型在场外预加载及赛后复核。`finish` 是本次预算内找到的最短达标帧数。不同组独立排序，未达标者不分配名次。不同机器和不同时间的耗时不可直接混排。

## 运行真实 CPU 试验

沿用上面的变量。首次安装 Python 3.12 依赖和下载权重需要联网。两个文件均按 SHA-256 校验。推理只在本机运行，服务监听临时回环端口。

```sh
python3.12 -m venv target/cpu
target/cpu/bin/python -m pip install --only-binary=:all: -r examples/cpu-requirements.txt
sh examples/fetch-smollm.sh
target/cpu/bin/python examples/plan_cpu.py "$studio" "$host" target/smollm "$out/cpu"
```

[CPU 适配器](../examples/plan_cpu.py)使用 SmolLM2-135M-Instruct 的量化 ONNX 权重。每个候选以编号、按钮序列、RAM 和变化像素数表示。该模型不读取截图。脚本只比较允许的下一个数字 token 的分数，选择最高项，随后把实际选择、前向耗时、token 数和分数写入配套 JSON。界面的百分比只在当前候选间归一化。普通推送不下载权重，手动运行 Rust workspace 工作流并选中 cpu_trial 可重新推理。

## 实测中出现的选项位置偏好

[这次四场复测](https://github.com/rshi0212/retro-ai-arena/actions/runs/49589496514)在 GitHub Actions 的 Linux CPU 上完成。模型使用两个推理线程。每场的上限是 16 轮，实际 Dock 跑满 16 轮，Pulse 在第 8 轮用完了所有待测状态。[原始决策与对照数据](planning-37.json)保留了候选下标、目标状态、模型分数和各选手的计时。

| 样本与顺序 | 模型调用次数 | 选中第二项次数 | 模型组与 Second 的首次达标试验 | 两组最短帧数 | 模型组首通耗时 | Second 首通耗时 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Dock 正序 | 15 | 15 | 125 | 7 | 2.451 秒 | 0.802 秒 |
| Dock 倒序 | 14 | 14 | 125 | 7 | 2.020 秒 | 0.754 秒 |
| Pulse 正序 | 6 | 6 | 36 | 3 | 0.556 秒 | 0.219 秒 |
| Pulse 倒序 | 6 | 6 | 27 | 3 | 0.400 秒 | 0.176 秒 |

四局需要模型选择的 41 轮全部返回下标 1。对每一局，模型和固定选第二项的策略进入了相同的状态，九次手柄试验也逐轮一致。Pulse 倒序后提前九次试验达标，固定策略同样获得这一变化。所以上述成绩只能证明整个控制器能完成任务，没有显示语言模型提供了额外的规划能力。这里的结论仅适用于这一模型、提示、受限数字解码和两个样本。更换处理器或运行批次后耗时会有变化。

常规测试还会在本机模拟端点切换两个模型、检查图片和 RAM 字段、拒绝越界选择，并修改一个不影响画面的 ROM 字节验证裁判会停止计分。云端路径仅检查缺少密钥的失败行为。此轮没有使用付费在线推理。
