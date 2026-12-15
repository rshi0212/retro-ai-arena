# 第九轮 · 打乱选项后，模型会改变探索策略吗？

[首页](../README.md) · [菜单与裁判流程](../apps/studio/src/planning.rs) · [CPU 实验](../examples/seed_cpu.py) · [离线复查](../examples/seed_report.py)

## 直接复盘已经完成的实验

在竞技场仓库根目录运行以下命令。无需模型、网络和 Rust 工具链。

```sh
python3 examples/seed_report.py tests/fixtures/seeded-37.json seeded-37.html
```

打开生成的 HTML，可以切换卡带、菜单种子、首局与再次运行。首次探索可查看每轮候选、模型数字分数和九次试键。点击通关路线可逐帧查看复核画面。页面中的百分比只在当时允许的数字中归一化，无法表示通关概率。

## 实测结果

[CPU 实验记录](https://github.com/rshi0212/retro-ai-arena/actions/runs/49593928743)中的双模型步骤成功，后续 Rust 格式检查发现的排版差异已修正。[原始数据](../tests/fixtures/seeded-37.json)保留首局、第二局、所有候选分数、目标索引和复核画面。下表只统计首局，数字是首次达标的试验序号。横线表示 16 轮内未达标。

| 样本 | 菜单种子 | 135M | 360M | FIFO | Recent | 固定第二项 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Dock 37 | 7 | 143 | — | 134 | 98 | 143 |
| Dock 37 | 37 | — | 143 | 134 | 98 | — |
| Dock 37 | 103 | — | 143 | 134 | 98 | — |
| Pulse 37 | 7 | 44 | 34 | 45 | 25 | 44 |
| Pulse 37 | 37 | 44 | 44 | 45 | 25 | 44 |
| Pulse 37 | 103 | 34 | 35 | 45 | 25 | 34 |

- 135M 首局达标 4/6，60 次请求全部选第二项，六次探索顺序均与固定第二项一致。单次 CPU 前向耗时中位数为 147.5 毫秒。
- 360M 首局达标 5/6，61 次请求中选第一项 28 次、第二项 33 次。其余位置没有被选中。单次 CPU 前向耗时中位数为 286.1 毫秒。
- FIFO 与 Recent 均达标 6/6。Dock 上 Recent 更早找到解，但所得路线要 11 帧，FIFO 及达标模型找到的路线为 7 帧。Pulse 上所有达标路线都是 3 帧。发现第一条解的速度和最终路线长度应分开比较。
- 模型组首局达标的九条路线合计用了 864 次试验和 78 次模型请求，包含达标后继续探索的部分。再次运行时，这九局共用 9 次试验、0 次请求。另三局没有可复用路线，会重新探索。两次运行共 60 份选手结果，其中 25 份复用已验证路线，包含 16 份固定策略记录。

两个样本和三个菜单种子不足以推断模型整体能力。较大的模型仍可能依赖位置或数字偏好。两种模型都没有在这组样本的通关率上超过固定策略。本次没有调用云端模型。

## 实验设计

[第八轮](eighth-round.md)的 135M 模型在正序和倒序下 41 次都选了第二项。这次使用同一提示、数字解码和 16 轮上限，对 Dock 37、Pulse 37 各运行三组独立的候选排列。37 是卡带的生成参数，7、37 和 103 是菜单种子，两者互不影响。

- 模型只收到候选编号、到达它的手柄路线、过滤后的非零 RAM 字节及相对开场的像素差异数。本次未把原始图像喂给模型。模型选择尚未展开的状态，控制器再试等待和八个单键。只剩一项时自动执行。
- 从最早发现的八个以内的待选状态中取出候选。对每个从零开始的展示前位置计算 SHA-256，输入是 UTF-8 文本 `planning-v1/{seed}/{turn}/{slot}`，轮次从 1 开始。按摘要升序排列。给定种子、轮次和候选数，选手使用相同的排列。选择不同时，后续看到的状态可以不同。
- FIFO 和 Recent 在候选中按发现先后选择，Second 总选展示的第二项。五位选手各自建图，互相没有提示。首通次数为第一次达到视觉判据的独立按键试验序号，每轮最多执行九次。探索结束后才进行裁判复核。
- 首通计时从探索开始，到首次成功试验结束。计入控制器、宿主和模型请求耗时。选手顺序执行，没有为各模型交换出场顺序。主机负载与进程启动会影响计时。逐步模式没有实时帧截止。

## 复用条件与边界

用 `--memory DIR` 启用本机记录。成功后，竞技场把通过独立复核的最短已知按键路线和逐帧摘要存入该选手的目录。没有获胜记录时下次仍会探索。版本、卡带 SHA-256、组别、模型名、端口、预算、开场帧数、图像开关和菜单排列共同决定目录。相同内容的文件改名不影响复用。更换权重时请换模型名或目录。

下一局从冷启动重新输入按键。每条路线仍需通过终点、逐帧 RAM、原始像素和摘要核对。命中时不请求模型，独立计时与排名。复用节省的是重复探索开销，没有更新模型权重，不能据此推断模型学会了另一款游戏。摘要可发现记录损坏，不能证明记录来自特定的模型。请使用可信目录，不用于无监督认证比赛。

只有已登记的两份 ROM 指纹和完整视觉标记同时匹配才计分。未知 ROM 可供探索和比较，但不会自动颁发通关记录。逐帧变化摘要来自模拟器的 [EVENTS 命令](https://github.com/rshi0212/rust-ai-emulator/blob/60b0dca15bc5ac32a71510dd5ce16c84c82c1bd7/docs/ninth-round.md)，仅供赛后查看。

## 本地复现

在两个仓库的共同上级目录执行。模拟器使用 [60b0dca](https://github.com/rshi0212/rust-ai-emulator/commit/60b0dca15bc5ac32a71510dd5ce16c84c82c1bd7) 或兼容版本。默认只运行三个固定策略。可在两次命令中加入同样的模型参数，具体连接方式和观察数据范围见[第八轮](eighth-round.md)。

```sh
cargo build --manifest-path rust-ai-emulator/Cargo.toml --release --frozen -p rae-host
cd retro-ai-arena
cargo build --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/seed.XXXXXX)
"$host" --make-rom pulse 37 "$out/pulse.nes"
for run in first retry; do
    "$studio" "$host" --plan-rom "$out/pulse.nes" --seed 37 \
        --memory "$out/history" --export "$out/$run.html"
done
printf '%s\n' "$out"
```

`--seed` 接受 0 到 4294967295，不能与 `--reverse` 同时使用。不设置时保留发现顺序。未给出 `--memory` 时每局重新探索。报告中的 `memory` 为 1 表示采用了上局路线，`events` 每帧依次为变化 RAM 字节数、变化像素数与非零音频采样数。HTML 保留复核得到的真实逐帧画面。

## 两个真实模型

使用 Linux x86-64、Python 3.12、ONNX Runtime CPU，每个模型两个推理线程。权重来自 [SmolLM2-135M](https://huggingface.co/onnx-community/SmolLM2-135M-Instruct-ONNX/tree/b8a5c0f183b78c55955a5364f610c36668b5e681) 和 [SmolLM2-360M](https://huggingface.co/onnx-community/SmolLM2-360M-Instruct-ONNX/tree/fe7c7db4c8921c9e3fa1c65cfd296fb3b1b1a8f9)。脚本校验两个量化权重和分词器。推理服务只监听回环地址，使用临时端口。模型对合法选项数字各执行一次候选分数比较，取单次前向推理得分最高的数字。网络只用于下载依赖和权重。

在上文同一终端中执行。普通持续集成不下载权重。手动运行工作流时可选 `cpu_trial`。

```sh
python3 -m venv target/cpu
target/cpu/bin/python -m pip install --only-binary=:all: -r examples/cpu-requirements.txt
sh examples/fetch-smollm.sh
sh examples/fetch-360.sh target/large
target/cpu/bin/python examples/seed_cpu.py "$studio" "$host" target/smollm target/large "$out/seeded.json"
python3 examples/seed_report.py "$out/seeded.json" "$out/seeded.html"
```

原始 JSON 中图像按内容去重，`png` 与 `film` 中的整数索引指向顶层 `images`。复查脚本检查菜单排列、调用和候选分数的对应关系、帧数以及复用前后的一致性。重新生成网页只用 Python 标准库，无需加载权重。
