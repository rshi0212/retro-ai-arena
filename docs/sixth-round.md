# 第六轮 · 从第一次失败到可以复用的路线

[首页](../README.md) · [RAM 探索策略](../crates/training/src/explorer.rs) · [执行与复核](../apps/studio/src/journey.rs) · [原创样本与规则](https://github.com/rshi0212/rust-ai-emulator/blob/main/docs/sixth-round.md) · [CPU 推理程序](../examples/cpu_trial.py)

## 两项独立实验

| 选手与任务 | 已观察到的结果 | 范围 |
| --- | --- | --- |
| Rust 表格型 Q 学习与图搜索，QUEST 37 | 失败 16 次，首次达标在第 135 帧，重新从起点出发用 11 帧完成 | 探索局固定 256 帧，直到用完预算才尝试缩短路线 |
| SmolLM2-135M-Instruct 量化版，ECHO 37 | 16 次真实推理，15 次 A，第 8 帧按左，整局未达标 | 一次 CPU 逐步试验，动作均经独立重放核对 |

两项实验使用不同任务和预算，成绩不能混排。QUEST 的 256 个编号都来自同一个公开程序，部分编号共用路线。该样本适合检验菜单、失败、自动重生、换关和记忆隔离。评估跨游戏能力仍需要独立保留集。

## 亲自观察一局

使用近期稳定版 Rust。从两个仓库的共同父目录开始，已有源码可跳过克隆。联调固定使用[模拟器 f4cf615](https://github.com/rshi0212/rust-ai-emulator/commit/f4cf6152648179b10fd1c1c5c83888081f61b7ec)。

```sh
git clone https://github.com/rshi0212/rust-ai-emulator.git
git clone https://github.com/rshi0212/retro-ai-arena.git
cargo build --manifest-path rust-ai-emulator/Cargo.toml -p rae-host --release --frozen
cd retro-ai-arena
cargo build --workspace --release --locked
host=../rust-ai-emulator/target/release/rae-host
studio=./target/release/arena-studio
mkdir -p artifacts
out=$(mktemp -d artifacts/quest.XXXXXX)
"$studio" "$host" --quest 37 --frames 256 --memory "$out/routes" --export "$out/first.html"
"$studio" "$host" --quest 37 --frames 256 --memory "$out/routes" --export "$out/again.html"
```

打开 first.html，点击失败、重新出发或换关事件，可以跳到对应画面。切换至「精简路线」检查所有 11 次输入。再次启动时，again.html 只显示重新核验过的路线。去掉 `--memory` 可以始终从零探索。每次导出需要新的文件名。两条命令也会向标准输出写 JSON。

## 策略与裁判各自能看见什么

1. 策略每帧只读 2,048 字节工作 RAM 和帧边界。起初等待 8 帧，记录从边界 1 到 8 自行变化的字节，之后将这些位置屏蔽。策略看不到样本编号、地址含义、画面读数和通关条件。
2. 每个状态可尝试八个单键和等待。优先试未用动作，再按 Q 值和访问次数选择。新状态得 0.45，原地停留得 −0.10，转到其他已知状态得 −0.03。学习率 0.65，折扣 0.85。奖励仅反映探索过程。
3. 预算用完后，剔除在同一状态执行同一动作却产生不同结果的边。从起始节点广度优先搜索。只有一个可达的新状态经九种动作测试都留在原地时，才提出通往它的候选路线。菜单、卡死和失败画面同样可能满足这一条件。无法据此认定通关，也无法保证一般游戏的全局最短路线。
4. 将候选动作交给冷启动的模拟器。探索局与候选局各自由新进程重放，逐帧核对手柄输入和 RAM。观赛台按已知的 QUEST 图标布局从重放画面提取事件，画面首次达标帧必须与独立内存判据一致。画面识别只用于赛后核对。
5. 只有在路线最后一步首次达标才保存完整证据。存储按样本版本、编号和策略版本隔离。下次读入后重新执行并核对，拒绝超预算、损坏或与重放不符的记录。跨进程保存的是路线证据，Q 表只在探索局内存在。

运行 `sh tests/paired.sh ../rust-ai-emulator` 可复核全部编号。每个编号都从零建立策略，分别重放探索局和候选局。首次达标最少 27 帧，中位数 135 帧，最多 231 帧。256 条精简路线均在第 11 帧完成。这也符合该程序本身的下限，一次启动和两关各五次推进。

## 探索自己的本地 NES 样本

```sh
"$studio" "$host" --explore-rom ./roms/own.nes --frames 1200 --save "$out/own.rae"
```

只使用有权运行、受当前核心支持的文件。探索预算为 16 至 3,600 帧，默认 256 帧。指令在本机执行，保存的证据含完整工作 RAM，请自行控制访问权限。输出中的 `verified` 表示整局输入和内存已通过重放，`candidate` 是未经验证的路线猜测，`finish` 固定为 null。此模式没有专用裁判，不会把猜测送进正式榜单。游戏中的慢速计时器、组合键、随机因素和复杂菜单都可能让当前策略失效。

## 用 CPU 运行真实语言模型

以下命令沿用前面的 shell 变量。Linux 需要 Python 3.12、venv、curl 和 sha256sum。首次安装依赖和下载[指定版本的模型与分词器](https://huggingface.co/onnx-community/SmolLM2-135M-Instruct-ONNX/tree/b8a5c0f183b78c55955a5364f610c36668b5e681)需要联网。脚本会核验两个文件的 SHA-256。推理服务仅监听本机回环地址，无需 API 密钥。

```sh
python3.12 -m venv target/cpu
target/cpu/bin/python -m pip install --only-binary=:all: -r examples/cpu-requirements.txt
sh examples/fetch-smollm.sh
target/cpu/bin/python examples/cpu_trial.py "$studio" "$host" target/smollm "$out/real.html" --echo
```

打开 real.html，选中模型，逐帧查看耗时和九个动作的相对权重。旁边的 real.json 保存每次输入的 token 数、原始分数和前向计算耗时。脚本读取当前及最多四条历史 RAM 观察，忽略画面。只从数字 0 到 8 对应的下一个 token 中选分数最高者，分别代表等待或八个单键。界面显示这九个选项内部的 softmax 权重，不能解释成通关概率。

[实测记录](https://github.com/rshi0212/retro-ai-arena/actions/runs/49576777968)使用 GitHub Actions 测试机的 CPU 和两个推理线程。16 次前向计算共 6.61944 秒，平均 413.715 毫秒，不包括下载、加载、分词和进程通信。这次配置无法在每秒 60 帧时逐帧推理。不同处理器、推理后端和提示词会影响结果。

普通持续集成只[重放公开记录](../tests/recorded_trial.py)并核对[这 16 次决策](../tests/fixtures/smollm2-echo-37.json)和浏览器显示。需要重新推理时，可手动运行 Rust workspace 工作流并勾选 cpu_trial。模型权重不进入仓库。
