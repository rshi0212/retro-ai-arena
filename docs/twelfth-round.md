# 第十二轮 · 长按几帧，何时松开，下一键交给谁？

[首页](../README.md) · [时机推断](../crates/training/src/timing.rs) · [执行及复核](../apps/studio/src/timing.rs) · [CPU 决策原始记录](../tests/fixtures/tempo.json) · [原创卡带](https://github.com/rshi0212/rust-ai-emulator/blob/2dccb8bd43902c26b01f15435539a3b4c0fd46e0/docs/twelfth-round.md)

在三个公开的 Tempo 变体上，Rust 控制器从无标签的 RAM 变化找到了连续动作所需的长按、松开时长。每一段由模型或固定规则指定优先尝试的接键。所有方法最终都在第 18 帧点亮三盏灯。**两个模型都没有超过固定选第二项的规则。** 本轮能确认按键探索、模型协作与冷启动复核可以一起工作，尚无证据表明语言模型提高了成绩。

## 查看离线报告

下载通过测试的 push 工作流中的 `Retro-AI-Arena-Tempo` 并解压。打开 `Tempo.html`，在右侧选择实验，依次点击三个动作段。每格对应一帧。表格展示控制器在五种长按时长下观测到的 RAM 数值。通关画面取自独立回放。`Tempo.csv` 提供每场的汇总，`Tempo.json` 保留完整路线和探测记录，`decisions.json` 保存模型输入摘要、候选分值、选择、词元数及推理耗时。

## 模型有没有节省试验？

同一策略各跑 6 场，覆盖 37、101、47 的正序与逆序菜单，每场三段动作。每段有七个候选接键。选中的键先试，失败则按菜单顺序补试其余键，最多七次。每次试验从冷启动输入完整前缀，复跑一次。下表中的试验次数包括等待对照、单键、长按、接键及最后一次停止确认，另计的复跑和最终两次独立复核不进入该列。

| 首选策略 | 6 场试验合计 | 首选命中 | 选择菜单第二项 | 每场完成帧 |
| --- | ---: | ---: | ---: | ---: |
| Rust 固定第一项 | 378 | 2 / 18 | 0 / 18 | 18 |
| Rust 固定第二项 | 376 | 4 / 18 | 18 / 18 | 18 |
| SmolLM2 135M Instruct INT8 | 376 | 4 / 18 | 18 / 18 | 18 |
| SmolLM2 360M Instruct INT8 | 376 | 4 / 18 | 17 / 18 | 18 |

两种模型共做 36 次真实 CPU 前向计算，对七个候选编号的单词元分值取最大值。CPU 模型仅看到候选编号、已执行路线和提议的最后一键、当前 RAM 与等待对照的差异、变化像素数。每个候选共用尝试前的观察。每次单独推理，模型看不到候选结果、游戏名称、地址含义、分数和裁判。135M 和 360M 的 18 次前向耗时合计约 3.11 秒与 6.40 秒，运行环境为 GitHub Actions 的 CPU，耗时不含模拟和进程启动。固定第二项对照是在看到位置偏好之后补做，属于探索性分析。这组样本没有检验实时 60 帧操作。

## 旧经验何时值得用？

只保存本次实际引起持续变化的单键对，去掉一个起始键对应多个接键的歧义记录。文件中没有地址、阶段号、时长或通关信息。时机每次重测。直接迁移按起始键匹配。开启筛选后，只要某段找不到对应关系，或旧经验推荐的接键首次试验失败，该场后续段落都恢复原始顺序。

| 使用 37 的按键对，正序 | 未迁移 | 直接迁移 | 筛选迁移 |
| --- | ---: | ---: | ---: |
| 101，按键相同、节奏变化 | 61 | 54 | 54 |
| 47，更换按键 | 63 | 64 | 63 |

47 在第一段就出现陌生的起始键，第三段恰好出现旧的起始键，但接键已经变化。提前停用旧经验避免了一次无效尝试。这条保守规则也可能跳过后续仍然有效的经验。本轮只测了两个迁移目标。

## 从源码复现

测试使用 [2dccb8b](https://github.com/rshi0212/rust-ai-emulator/commit/2dccb8bd43902c26b01f15435539a3b4c0fd46e0) 的宿主。在两仓库的共同上级目录执行。报告输出目录需为新目录。

```sh
cargo build --manifest-path rust-ai-emulator/Cargo.toml --release --frozen -p rae-host
cd retro-ai-arena
cargo build --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/debug/arena-studio
out=$(mktemp -d target/tempo.XXXXXX)
python3 examples/tempo.py "$studio" "$host" "$out/report"
python3 examples/tempo_report.py "$out/report"
"$host" --make-rom tempo 37 "$out/a.nes"
"$host" --make-rom tempo 101 "$out/b.nes"
"$studio" "$host" --timing-rom "$out/a.nes" --save-prior "$out/pairs.json"
"$studio" "$host" --timing-rom "$out/b.nes" --prior "$out/pairs.json" --screen-prior
printf '%s\n' "$out/report/Tempo.html"
```

默认脚本只需 Python 标准库。它会重新运行全部 28 场手柄探索。对于 12 场有模型参与的实验，每次先验证模型名及序列化观察菜单的 SHA-256，再由本机回环端点返回归档选择。原始推理发生在[首次 CPU 实验](https://github.com/rshi0212/retro-ai-arena/actions/runs/49698656573)的模型步骤，该步骤成功，随后发现的格式差异已修正。普通持续集成不重新下载权重。如需重新推理，可在工作流的手动运行入口启用 `cpu_trial`，或在上面的 shell 环境继续执行以下命令。下载脚本和解码器校验模型及分词文件。

```sh
python3 -m venv "$out/cpu"
"$out/cpu/bin/python" -m pip install --only-binary=:all: -r examples/cpu-requirements.txt
sh examples/fetch-smollm.sh
sh examples/fetch-360.sh target/large
"$out/cpu/bin/python" examples/tempo.py "$studio" "$host" "$out/live" --models target/smollm target/large
python3 examples/tempo_report.py "$out/live"
```

## 单场开关

| 参数 | 作用 |
| --- | --- |
| `--rounds 1..5` | 最多探测几段，默认 5。证据不足时提前停止 |
| `--reverse` | 将七个接键候选逆序 |
| `--second` | 始终先试菜单第二项 |
| `--prior FILE`、`--screen-prior` | 读入按键对，可选失配后停止迁移 |
| `--save-prior NEW.json` | 只写新文件，保存当前实验的无歧义按键对 |
| `--local MODEL`、`--node PORT MODEL` | 使用本机 Ollama 协议，默认端口 11434，或指定回环端口 |
| `--cloud MODEL` | 显式请求云端 Ollama，密钥由环境变量 `OLLAMA_API_KEY` 提供 |
| `--vision` | 为模型候选附加当前帧 PNG，仅对已获准向该端点发送画面的样本使用 |

固定第二项、迁移、模型三种策略互斥。仅运行本机 CPU 对照，不产生云端调用。云端开关会把候选路线、RAM 差异、变化像素数及选配的图片发往服务端。本轮未实测云端服务。

## 判据与边界

1. 每段做一次 11 帧等待和八次单键对照。寻找只对一种键变化的唯一字节，排除时钟和全按键回显。用 1 至 5 帧长按加 4 帧全松开逐一试验。只接受一种从按下当帧连续变化、松开后仍延续并在窗口内恢复的结果。
2. 按测得的节奏尝试接键，要求另一个 RAM 字节从接键帧起保持新值两帧以上，并与等长等待不同。确认用的两帧不计入动作路线。每次冷启动复跑核对完整按键、RAM 和观察窗内像素。探索停止仅表示证据不足或达到预算。
3. 冻结输入序列后独立回放两次，裁判只对已登记 SHA-256 的卡带检查完整通关图标。未登记的参数 38 仍能形成路线，但不给成绩。额外的[进程内参数测试](../tests/paired.rs)只向生产搜索模块提供 RAM，覆盖全部 256 个参数，另做冷启动复核。
4. 这是逐步模式的有结构探索。控制器事先知道要寻找“长按、松开、接键”的动作形式和搜索上限，事先不知道有效按键、具体时长、地址和成功条件。模型只影响接键试验次序。没有训练权重，也没有证明任意陌生 ROM 的通关能力或全局最快路线。
