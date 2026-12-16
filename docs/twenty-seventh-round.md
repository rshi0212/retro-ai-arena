# 第二十七轮 · Rally 双手柄视觉对战

[首页](../README.md) · [Tracker](twenty-sixth-round.md) · [控制器](../crates/training/src/rally.rs) · [运行与计分](../tests/rally.rs) · [实验导出](../examples/rally.py)

从 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 下载 Retro-AI-Arena-Rally，打开 `Rally.html`。默认展示 8-Bit Table Tennis 每 36 帧观察一次的对局。右拍第 59 帧回球，左拍第 176 帧失分。选择事件可跳到对应采样点。复盘展示每场前 360 帧，每 4 帧采样一次。旁边的最终比分与下表覆盖全部 1,500 帧。

## 两种移动策略直接对战

每行的两场交换左右位置。表中比分按策略累计，预测在前。领先、打平、落后均以固定时长结束时的比分计算。

| 观察间隔 | 8-Bit Table Tennis | Pong | 两款合计 |
| --- | ---: | ---: | ---: |
| 4 帧 | 0 ∶ 0 | 0 ∶ 0 | 0 ∶ 0 |
| 12 帧 | 0 ∶ 0 | 5 ∶ 0 | 5 ∶ 0 |
| 24 帧 | 4 ∶ 0 | 6 ∶ 2 | 10 ∶ 2 |
| 36 帧 | 5 ∶ 2 | 5 ∶ 1 | 10 ∶ 3 |
| 合计 | 9 ∶ 2 | 16 ∶ 3 | 25 ∶ 5 |

16 场直接对战中预测策略 10 场领先、6 场持平。其余 24 场为双方使用相同策略的对照。双方都静止时未发生成功回球。每 4 帧观察时，两种移动策略都能在两款游戏中维持整段对打。两边都用预测时，8-Bit Table Tennis 在四种间隔下都连续回球 13 次。Pong 在 4 和 12 帧间隔下连续回球 14 次，24 和 36 帧间隔下最长只有 4 次。

## 实验方法

- 使用 [8-Bit Table Tennis v1.0](https://github.com/mike42/8bit-table-tennis/tree/v1.0) 原版与 [Pong NTSC](https://github.com/zorchenhimer/nes-pong/tree/v1.2) 的 NROM 兼容副本。后者按[第二十五轮](twenty-fifth-round.md)的方法处理头部。校验原件与实测文件，产物不含第三方 ROM。
- [模拟器核心](https://github.com/rshi0212/rust-ai-emulator/commit/2e1483652c116cb2d922f0ef6ea01aff2d11d884) 的 `Nes::frame_with_pads` 每帧同时提交两个控制器的输入。原来的单手柄宿主协议保持不变。预热 304 帧，以 0 为起点，Pong 在 166 至 169 帧按 Select 选双人，两个游戏均在 180 至 183 帧按 Start。正式区间内，8-Bit Table Tennis 双方持续按 A 以便发球。
- 两边同时读取 256 × 240 画面。用预设的球场范围和调色板索引提取球与球拍包围框。静止策略不移动，追球策略直接瞄准当前球心。预测策略用相邻两次球心差估计速度，将来球外推到球拍前沿，并按上下边界反射。首次观察或球飞离时追随当前球心。目标丢失时不移动。根据球拍速度将误差换成按住帧数，下次观察时重新决策。
- 控制器没有 RAM 接口。锁定逐帧输入后，从冷启动重放，核对每个决策点画面和最后的完整模拟器状态。赛后裁判按上游源码读取比分、水平运动方向和球的横坐标。比分改变记为接球方失分，即使同帧改变方向也优先判失分。只有比分不变、方向改变且球在对应场边时才计回球。Python 重新按事件统计比分、回球及最长连续回球，并从决策记录复算双手柄输入。
- 每款游戏只使用一种确定性开局。球场、速度、启动操作和赛后计分位置按版本配置。结果衡量这两个场景下的视觉控制，不代表整局获胜率或陌生游戏的泛化能力。没有调用语言模型或测量真实硬件延迟。

## 从源码复现

在 Arena 根目录运行，两个仓库放在同一上级目录，模拟器版本固定为 `2e1483652c116cb2d922f0ef6ea01aff2d11d884`。需 Rust、Python 3.10 以上、curl 和 POSIX shell。

```sh
cargo fetch --locked
python3 examples/rally.py prepare target/homebrew-cache target/rally-input
RALLY_DIR=target/rally-input sh tests/paired.sh ../rust-ai-emulator rally > target/rally.log
python3 examples/rally.py export target/rally-input target/rally.log target/rally
```

`Rally.csv` 记录每场对局，比分与回球数均按左、右顺序。`Rally.json` 中 `inputs` 每行是两只手柄的掩码。`decisions` 依次为已运行帧数、球心、两拍中心纵坐标、目标纵坐标及计划按住帧数。负数向上、正数向下，动作在下一次观察或实验结束时截断。`events` 依次为事件帧号、回球或失分、涉及的球拍（左 0、右 1）和更新后球的横坐标。事件帧号从 1 开始。
