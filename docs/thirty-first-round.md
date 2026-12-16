# 第三十一轮 · Insight 视觉推理与翻牌记忆

[首页](../README.md) · [Maze](thirtieth-round.md) · [决策算法](../crates/training/src/insight.rs) · [双仓库实验与裁判](../tests/insight.rs) · [复核和导出](../examples/insight.py)

从 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 成功运行中下载 Retro-AI-Arena-Insight，打开 Insight.html。默认展示 CodeMaster 困难模式延后 24 帧的开局。点「关键回合」可查看两种猜法首次分歧的位置。切换到 Concentration Room 可看到 72 张牌的第 10 轮，AI 翻开 B7 后认出 B2 是同一图案，放弃原定的 B8。

两款游戏共 38 场真实 ROM 实验，含 24 场单人猜图案、4 场手柄出题和 10 场翻牌。决策只使用画面、事先提供的玩法规则、模式和自身输入记录。界面坐标、颜色、按键及等待时长按版本配置。两套策略都没有回退、读取隐藏答案或牌序，也没有调用语言模型。这里验证了两种不同的游戏决策方法，未测试自动识别新游戏规则。

## CodeMaster

[上游源码与玩法](https://github.com/DanielVukelich/Codemaster-NES-homebrew/tree/db5405b2860af7f6238dca13f398c505f4a4529d)。四个位置各有八种图案，普通模式答案无重复，困难模式允许重复。两种策略首次都提交 0、1、2、3。绿灯表示位置和图案都正确，黄灯表示图案正确但位置不对。先匹配位置正确的项，再对剩余项一对一计数。根据四盏灯的颜色保留与全部历史反馈一致的答案。

- 固定顺序每轮提交字典序最小的剩余候选。
- 反馈分组依次假设每个剩余候选为下一次猜测，将可能答案按反馈分组。选择各组大小平方和最小的猜测，平局按字典序。这相当于假设剩余答案等概率时，最小化下一步的预期候选数。没有证明总步数最优。

单人模式在初次按 Start 前分别等待 180 帧，再额外等待 0、1、7、12、24、48 帧。每个开局用两种策略各跑一次。下表为实际成功局数和提交总次数，失败计满 10 次。

| 题组 | 固定顺序 | 反馈分组 |
| --- | ---: | ---: |
| 普通 | 6/6，29 次 | 6/6，30 次 |
| 困难 | 5/6，46 次 | 6/6，31 次 |
| 第二手柄特选难题 | 0/2，20 次 | 2/2，11 次 |

普通模式这六局分组法多用一次。困难模式少用 15 次，延后 24 帧的开局由失败变为第 6 次解出。不同开局不保证答案互异。

### 规则模拟与难题复现

在规则模型中按反馈递归划分候选，每个前缀只计算一次。下表单列规则穷举，平均值包含失败的 10 次提交。模拟数量没有计入 ROM 对局。

| 模式 | 策略 | 10 次内成功 | 平均提交次数 |
| --- | --- | ---: | ---: |
| 普通 | 固定顺序 | 1680/1680 | 4.903 |
| 普通 | 反馈分组 | 1680/1680 | 4.748 |
| 困难 | 固定顺序 | 4094/4096 | 6.256 |
| 困难 | 反馈分组 | 4096/4096 | 5.137 |

将固定顺序在困难模式穷举中未解出的 7763、7663 作为特选难题。由第二手柄在双人模式输入，求解器仅接收自己提交后显示的反馈面板。两题均复现固定顺序失败，分组法分别 5、6 次解出。7663 也出现在单人困难延后 24 帧的开局里。特选题有意针对基线弱点，不能用来估算自然开局胜率。

## Concentration Room

[上游 v0.02a](https://github.com/pinobatch/croom-nes/tree/v0.02a)。只测单人 Solitaire 的五种桌面，每种固定同一副牌序。按 9 列 8 行检测黑白牌背。翻开后移走鼠标形状的手柄光标，读取 16 × 16 图案，以全部像素相同判断配对。已知的对子优先消除，否则按列依次探索未翻位置。

预选策略在每轮开始时决定两张牌。即时回忆在翻开第一张后再次检索记忆，有匹配就改选第二张。两者跨轮保留已见图案，清除已消掉的对子。每轮翻两张，配错扣一分。

| 牌数 | 预选轮次 | 即时回忆轮次 | 即时回忆结束分数 |
| ---: | ---: | ---: | ---: |
| 10 | 10 | 8 | 17 |
| 20 | 20 | 15 | 35 |
| 36 | 36 | 29 | 49 |
| 52 | 52 | 42 | 64 |
| 72 | 72 | 57 | 79 |
| 合计 | 190 | 151 | |

两种策略都完成五桌。即时回忆减少 39 轮（20.5%）。牌序、图案位置和渲染条件未做随机留出，不能据此预测其他牌序、故事模式或其他游戏的成绩。

## 复核与复现

控制器结束后冻结手柄输入，从冷启动再次执行，并核对最终模拟器完整状态。裁判按固定版本的布局核对 CodeMaster 的实际输入、按图案出现次数独立计算的反馈、游戏灯号和胜负状态（0x42D）。翻牌裁判核对所选位置、牌面编号、配对结果、剩余牌数、分数和清桌状态（0x45 为 5）。Python 再从采样画面读取提示灯与牌面，复算候选数量和记忆匹配。

需要 Rust、Python 3.10 以上、curl、POSIX shell，以及放在同级目录的 [rust-ai-emulator 2e14836](https://github.com/rshi0212/rust-ai-emulator/commit/2e1483652c116cb2d922f0ef6ea01aff2d11d884)。下载复用 [Tracker](../examples/tracker.json) 和 [Homebrew](../examples/homebrew.json) 中的原版 SHA-256。包内不含 ROM。

```sh
cargo fetch --locked
python3 examples/insight.py prepare target/homebrew-cache target/insight-input
INSIGHT_DIR=target/insight-input sh tests/paired.sh ../rust-ai-emulator insight >target/insight.log
python3 examples/insight.py export target/insight-input target/insight.log target/insight
python3 tests/browser_smoke.py target/insight/Insight.html insight
```

最后一行需要 google-chrome。Insight.csv 每行一场。Insight.json 的 inputs 每项为两只手柄的按键掩码数组和连续帧数，turns 记录每轮证据。翻牌位置从 0 开始，等于列号乘 8 加行号。faces 为本局按首次出现顺序分配的图案号。models 中 hist 前十项表示恰好用 1 至 10 次解出的数量，最后一项为失败数量。Insight.html 内嵌 859 张采样画面，包含胜局和失败局。
