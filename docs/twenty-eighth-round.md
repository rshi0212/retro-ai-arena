# 第二十八轮 · Scout 球场自动标定

[首页](../README.md) · [Rally 对照](twenty-seventh-round.md) · [标定算法](../crates/training/src/rally/scout.rs) · [双手柄实验](../tests/rally.rs) · [审计与导出](../examples/scout.py)

从 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 的成功运行中下载 Retro-AI-Arena-Scout，打开 Scout.html。切换两款游戏和两种颜色条件，每组可逐张查看 9 张试按对照和 16 张发球画面。关掉标记可查看输入给控制器的像素。

## 自动测量

| 游戏 | 左右拍横坐标 | 球拍纵向范围 | 球心反弹位置 | 速度（像素/帧） |
| --- | --- | --- | --- | ---: |
| [8-Bit Table Tennis v1.0](https://github.com/mike42/8bit-table-tennis/tree/v1.0) | 0–7、248–255 | 32–223 | 36、220 | 3 |
| [Pong NTSC v1.2](https://github.com/zorchenhimer/nes-pong/tree/v1.2) | 10–13、242–245 | 17–220 | 19、217 | 4 |

1. 每次从相同的双人开局出发。用静止画面对照两个端口分别向上、向下按 12 帧的结果，松开 4 帧再采样。取两个方向都发生变化的位置，要求球拍像素在两个方向各有唯一的平移匹配，计算速度。长按 42 帧再松开 4 帧测量可达范围，要求两侧速度、范围、色号相同。
2. 发球阶段运行 96 帧，每 6 帧采样。取连续三张里中间一张相对前后都变化的像素，寻找连续四个颜色一致、尺寸较小、横向同向移动的目标。Pong 的球与拍共用色号，靠横向位置区分。
3. 双方追球 600 帧，用球心垂直速度反向时的极值估计反弹边界。覆盖不足球拍活动跨度的四分之三时拒绝输出。Pong 实测下界为 217，比人工值小 1 像素，因此不能假定测量值与游戏内部常量完全相同。

每次标定共 11 次冷启动，每次预热 304 帧，另运行合计 960 帧，含预热共 4,304 帧，读取 625 张画面。每个游戏和配色组合标定一次，供 12 场复用。算法预设左右对称的竖拍、方向键、目标尺寸与运动范围。启动及发球沿用 Rally 的版本配置。标定和决策不读 RAM，不调用语言模型。

## 换边对战

双方都用 Rally 的预测策略。每 4、12、24、36 帧观察一次，每种间隔各打两场交换左右位置。下表是每款游戏每种配色 8 场的累计得分，自动标定在前，固定参数在后。每场 1,500 帧。

| 观察画面 | 8-Bit Table Tennis | Pong | 合计 |
| --- | ---: | ---: | ---: |
| 原色 | 0 ∶ 0 | 5 ∶ 5 | 5 ∶ 5 |
| 色号整体加 7 后对 64 取余 | 25 ∶ 5 | 40 ∶ 0 | 65 ∶ 5 |

色号重排仅作用于观察画面，保留位置、运动和颜色间的区分。固定配置仍按原色查找目标，换色会使其失去跟踪能力。这组对照只测重新标定的作用。另有 16 场双方自动标定的自战，按游戏与间隔组成 8 对，换色前后的决策、输入和事件完全相同。每款游戏只测一个确定性开局，未测试其他类型游戏、复杂背景、随机发球或真实硬件。累计得分不能解释为完整比赛胜率。

## 复现

在 Arena 根目录运行。使用相邻的 rust-ai-emulator 仓库，固定到 [2e14836](https://github.com/rshi0212/rust-ai-emulator/commit/2e1483652c116cb2d922f0ef6ea01aff2d11d884)。需 Rust、Python 3.10 以上、curl 和 POSIX shell。沿用 Rally 下载校验和 Pong 兼容头处理，产物不含 ROM。

```sh
cargo fetch --locked
python3 examples/rally.py prepare target/homebrew-cache target/rally-input
SCOUT_STUDY=1 RALLY_DIR=target/rally-input sh tests/paired.sh ../rust-ai-emulator rally >target/scout.log
python3 examples/scout.py target/rally-input target/scout.log target/scout
```

不设置 SCOUT_STUDY 时仍运行上一轮。每场锁定输入后冷启动重放，核对所有决策点画面和最终模拟器状态，赛后裁判读取版本对应的 RAM。Scout.csv 按左右顺序记录比分和回球数，scout_side 的 left、right 分别表示左、右侧自动标定，auto 表示双方自动标定。Scout.json 包含来源、散列、标定参数和全部对局，决策格式同 Rally，球心与两拍中心字段取左侧控制器的观察，目标和按住帧数由双方各自计算。
