# 第三十二轮 · Drift 动态避障

[首页](../README.md) · [上轮 Insight](thirty-first-round.md) · [视觉控制器](../crates/training/src/drift.rs) · [双仓库实验和裁判](../tests/drift.rs) · [复核与导出](../examples/drift.py)

在 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 成功运行中下载 Retro-AI-Arena-Drift，解压后用现代浏览器打开 Drift.html。默认定位到 Falling 日间标准开局的第 1,200 帧。金币在角色右侧，但右下方的平台正在接近，预判策略选择停下，等平台过去再拿金币。点「1266 +1」看拾取前的画面。切换策略可对照同一时刻，超出另一局时长时停在最后一张采样。

切换到 Flappy NES，选择延后 24 帧和预判策略，点红色的 694 查看失败前的画面。白框标出当前输入，按键条每格一帧。画面只做采样，不能用播放速度推算模拟器帧率。

## 设计和结果

两款真实开源 NES 游戏，共 4 种场景 × 9 个开局 × 3 种策略。每次从冷启动等待 180 帧，再分别延后 0、1、7、12、24、48、3、19、53 帧。Falling 日落和夜间模式还要按一次或两次下键，每次按 4 帧再松开 4 帧。随后按 Start 4 帧，释放时记为第 0 帧。前六个时点用于开发，最后三个在策略固定后追加。相同延后时间仅保证各策略起步条件一致，后续游戏的随机序列可能受输入或拾取影响。时点之间也不保证独立。

每场记录首次游戏结束的帧号，最多计 2,400 帧。分数取这一时点的游戏计分。跑满只表示观察期内存活，未验证长期生存或通关。全程不回退，不调用语言模型。控制器使用 256 × 240 调色板索引画面和自身输入历史，颜色、按键、运动模型和判定范围根据固定版本设置。没有测试陌生游戏上的零样本迁移。

### Falling

[原版与源码](https://github.com/xram64/falling-nes/tree/52dcb8a951200562e696dfc2aba5d4d14edd0078) · MIT。三种背景下每 4 帧观察一次，横向按键持续 4 帧。即时反应直接追金币，看不到金币时回中。预判策略匹配连续画面中横坐标相同的平台，估计上升速度，提前收窄可移动范围，在安全区内接近金币。没有专门追逐加命道具。三种策略都包含相同的角色识别，识别不到时松开。

| 策略 | 跑满局数 | 累计持续帧 | 金币 | 掉命 |
| --- | ---: | ---: | ---: | ---: |
| 静止 | 0/27 | 27,345 | 1 | 82 |
| 即时反应 | 0/27 | 29,090 | 79 | 84 |
| 预判 | 27/27 | 64,800 | 192 | 0 |

预判在日间、日落、夜间各跑满 9 场，分别拿到 63、64、65 枚金币。追加的 9 场全部跑满，拿到 69 枚。掉命按每帧剩余命数下降计，拾取加命道具后仍可能再掉命。累计金币也受存活时长影响，不能直接解释为单位时间拾取效率的提升。

### Flappy NES

[原版与源码](https://github.com/filipemd/flappy-nes/tree/v0.1.0) · GPL-3.0。每 2 帧观察一次，可以在第一帧轻按 A。通过画面中的管壁和开口确定目标，短暂遮挡时按每帧左移一像素更新位置。即时反应在角色不再上升且低于目标中心至少 20 像素时按 A。预判根据上次起跳和重力估算速度，比较继续滑行、起跳一次、起跳两次的路径，按穿越期间与管口中心的最大偏差和触地风险选动作。每次只执行下一步。

| 策略 | 跑满局数 | 累计持续帧 | 累计游戏得分 |
| --- | ---: | ---: | ---: |
| 静止 | 0/9 | 976 | 0 |
| 即时反应 | 0/9 | 1,422 | 0 |
| 预判 | 7/9 | 18,699 | 69 |

预判跑满的 7 场各得 9 分。延后 24 帧的开局在第 694 帧结束，得 2 分。延后 19 帧的开局在第 1,205 帧结束，得 4 分。追加 3 场中跑满 2 场，合计 22 分。离散采样和近似运动模型仍会在狭窄管口产生误差。

## 复核与复现

先固定完整按键流，然后独立冷启动重放，逐帧判分，并比较完整模拟器最终状态。108 场共重放 281,724 帧，含启动和游戏结束后补足观察窗口的帧。结束后的输入不计成绩。Falling 用 0x00、0x0B、0x19 和 0x1B 至 0x1C 核对状态、模式、命数和大端分数。Flappy NES 用 0x0F、0x07 和 0x211、0x215 核对游戏场景、停止标志和两位计分。Python 复算输入时长、事件、掉命和飞行分数，并核对采样中的角色、金币和平台像素。

需要 Rust、Python 3.10 以上、curl、POSIX shell，以及同级目录的 [rust-ai-emulator 2e14836](https://github.com/rshi0212/rust-ai-emulator/commit/2e1483652c116cb2d922f0ef6ea01aff2d11d884)。原版下载和 SHA-256 来自 [Homebrew](../examples/homebrew.json) 与 [Tracker](../examples/tracker.json)。导出不含 ROM。

```sh
cargo fetch --locked
python3 examples/drift.py prepare target/homebrew-cache target/drift-input
DRIFT_DIR=target/drift-input sh tests/paired.sh ../rust-ai-emulator drift >target/drift.log
python3 examples/drift.py export target/drift-input target/drift.log target/drift
python3 tests/browser_smoke.py target/drift/Drift.html drift
```

最后一行需要 google-chrome。Drift.csv 每行一场，duration 表示计分时长，end 为空表示跑满，held 为计分期内有按键的帧数。Drift.json 的 inputs 依次给出一号手柄掩码与连续帧数，origin 为启动段长度，events 依次记录窗口内帧号、得分、剩余命数。飞行模式以 1 或 0 表示存活或失败，目标横坐标 256 表示尚未识别到下一道管口。Drift.html 内嵌 4,001 张采样画面，标准开局及飞行延后 24 帧每 12 帧采样，其余每 48 帧采样。
