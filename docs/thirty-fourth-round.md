# 第三十四轮 · Axis 跨游戏松键时机学习

[首页](../README.md) · [上轮 Glide](thirty-third-round.md) · [学习与规划](../crates/training/src/axis.rs) · [双仓库实验](../tests/axis.rs) · [独立复算](../examples/axis.py)

在 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 下载 Retro-AI-Arena-Axis，解压后打开 Axis.html。默认展示 Runner 的跳跃。目标是让角色头顶在第 24 帧到达 Y = 72。按「即时停下」会按住 A 6 帧，截止时相差 26 像素。Axis 按住 15 帧，相差 2 像素。拖动滑块可以看同一截止时刻的其他按法，横轴是按住的帧数，纵轴是截止时的屏幕坐标。

## 同一套算法，七款游戏

每组单独给出按键、取色区域和坐标轴。学习器只接收试按时长和逐帧坐标，不接收游戏名称、内存、奖励或通关标记。不同游戏各自学习参数，共用算法。坐标以屏幕左上为原点。Runner 取角色白色像素的上边缘，其他游戏取指定颜色包围盒在该轴上的中点。

| 游戏 | 类型 | 观测与按键 | Start 后等待 | 许可 |
|---|---|---|---:|---|
| [Runner](https://github.com/zorchenhimer/nes-runner/tree/v1) | 跑酷 | 头顶 Y · A | 104 | MIT |
| [EDGERACE](https://github.com/fuba/nes-race-danmaku/tree/fa416b09776339102f7eb35428efe64cb476062a) | 竞速 | 赛车 X · 左、右 | 120 | CC0 |
| [Flappy NES](https://github.com/filipemd/flappy-nes/tree/v0.1.0) | 飞行躲避 | 小鸟 Y · A | 58 | GPL-3.0 |
| [Falling](https://github.com/xram64/falling-nes/tree/52dcb8a951200562e696dfc2aba5d4d14edd0078) | 平台躲避 | 角色 X · 左、右 | 60 | MIT |
| [Galaxy Patrol](https://github.com/rlannon/NES_GalaxyPatrol/tree/f969ada9ee7fd4e6a403a6f2fad58f9ff1f40f1c) | 街机射击 | 飞船 Y · 上、下 | 120 | MIT |
| [8-Bit Table Tennis](https://github.com/mike42/8bit-table-tennis/tree/v1.0) | 体育 | 左拍 Y · 上、下 | 120 | MIT |
| [Pong](https://github.com/zorchenhimer/nes-pong/tree/v1.2) | 双人对战 | 左拍 Y · 上、下 | 120 | BSD-3-Clause |

冷启动后等待 180 帧，按 Start 4 帧。Pong 另在从零开始的第 166–169 帧按 Select。等待表中帧数后再等待本次的延后帧数，记此刻为第 0 帧。每次只试一个键，从第一帧按到第 h 帧，其余帧松开。二号手柄全程为空。h = 0 表示全程松开。

### 训练与检验

1. **试按**。延后 0 帧，从相同起点分别按住 0、1、4、8、12、16、20、24、30、36 帧，每条轨迹持续 36 帧。首个与空按轨迹不同的画面之前有多少帧，就将输入延迟估为多少帧。
2. **预测**。查表只在实测时长中选，超过截止时间的长按等效于按至截止。即时停下模型用全程按住与全程松开两条曲线，取按住 h 帧加延迟时的两者之差，叠加截止时的自然漂移，取样最晚到截止帧。松键曲线在相邻试按时长的截止位移之间作线性插值，四舍五入到像素。
3. **选模型**。留一法逐个移除中间时长，用其他样本预测被移除的位移，按总绝对误差选方法。在开发组的 1,500 项任务中，留一法命中 1,303 项，松键曲线命中 1,339 项，差距都来自 EDGERACE。为检查不同时刻响应的影响，Axis 在延后 1、2 帧时，各补测 2、5、10、13、18、21、26、33 帧的按法。每个截止时间只用更短的补测时长，按位移预测的平方误差和选方法。两种选择器平局都优先即时停下。Axis 使用 26 条轨迹，其余各用 10 条，额外校准会增加成本。
4. **冻结与评分**。截止时间取 12、18、24、30、36 帧。以训练中按至截止的位移乘 1/6 至 5/6，向零取整作为目标偏移。提前选出预测误差最小的按住时长，平局选更短的。用新起点的坐标加上目标偏移得到绝对目标。裁判枚举 0 到 36 帧所有时长，分别读取截止画面，计算误差和事后最优值。目标无法达到时仍计入分母。

## 测试结果

| 方法 | 命中数 / 1,500 | 平均绝对误差（像素） |
|---|---:|---:|
| 查表 | 911 | 3.015 |
| 即时停下 | 1,187 | 3.578 |
| **松键曲线** | **1,331** | **1.470** |
| 留一法 | 1,277 | 1.589 |
| Axis 额外校准 | 1,305 | 1.502 |
| 事后穷举 | 1,372 | 1.222 |

在已有 10 条训练轨迹时，直接使用松键曲线表现最好。额外校准比留一法多命中 28 项，但仍少于松键曲线 26 项，差距来自 EDGERACE。Falling 上额外校准把总误差从 105 降到 55 像素，两种方法均全部命中。现阶段保持原有控制器与默认设置。

| 游戏 | 即时停下 | 松键曲线 | Axis 额外校准 | 事后穷举 |
|---|---:|---:|---:|---:|
| Runner | 1/125 | 32/125 | 32/125 | 73/125 |
| EDGERACE | 182/250 | 250/250 | 224/250 | 250/250 |
| Flappy NES | 4/125 | 49/125 | 49/125 | 49/125 |
| Falling | 250/250 | 250/250 | 250/250 | 250/250 |
| Galaxy Patrol | 250/250 | 250/250 | 250/250 | 250/250 |
| 8-Bit Table Tennis | 250/250 | 250/250 | 250/250 | 250/250 |
| Pong | 250/250 | 250/250 | 250/250 | 250/250 |

穷举也无法命中的 128 项分布在 Runner 和 Flappy NES。松键曲线在可命中的 1,372 项中错过 41 项，全部来自 Runner。跳跃回落时，相邻时长的截止高度可能相差很大，稀疏插值仍有局限。

开发组延后 1、2、3、5、8 帧，包含后续校准时刻，不在这组报告校准后成绩。测试组另用 4、6、7、9、10 帧。12 组按键 × 5 个测试起点 × 5 个截止时间 × 5 个目标共 1,500 项，误差不超过 2 像素算命中。多个任务会复用同一条轨迹，一些起点甚至产生完全相同的运动。这些任务不能视作独立游戏局数。此处评估单次按键后的短时定位，未检验长期存活、赛车名次或通关。

## 兼容性与复现

[模拟器 5032f65](https://github.com/rshi0212/rust-ai-emulator/commit/5032f65d15d9b781a05dd7dec5cbf25827cdff8a) 增加了显式启用的 `ines::load_volatile`。EDGERACE 的 iNES NROM 和 Runner 的 NES 2.0 MMC1 都以原始文件加载，8 KiB 卡带 RAM 每次加载时清零。默认严格加载器仍不接收这两种带电池标记的头部。不读取或持久化存档。Pong 仅按 iNES 解释头部，Galaxy Patrol 去除末尾 8 KiB 零填充，保留程序与图形数据。其余三款使用原文件。下载时核对 SHA-256，导出时另核对实际测试文件。来源与摘要见 [Homebrew](../examples/homebrew.json)、[Tracker](../examples/tracker.json) 和 [Axis](../examples/axis.py)。

**已知限制**。Falling 等待 120 帧后左移时曾丢失角色颜色，故采用更早的 60 帧起点。EDGERACE 在标题处多等 11 帧、按 Start 4 帧、松开 124 帧、向左按 3 帧再松开，模拟器在试按第 28 帧报告 `Write(0xD95D)`。额外等 17、23、31、47 帧时也观察到写入异常。原因待查，保留严格写入检查。本轮统一固定 Start 时刻，只改变进入游戏后的试按时间。

需要 Rust、Python 3.10 以上、curl、POSIX shell 和同级目录的 rust-ai-emulator。原始日志约 89 MiB。最后一行另需 google-chrome。

```sh
cargo fetch --locked
python3 examples/axis.py prepare target/homebrew-cache target/axis-input
AXIS_DIR=target/axis-input sh tests/paired.sh ../rust-ai-emulator axis >target/axis.log
python3 examples/axis.py export target/axis-input target/axis.log target/axis
python3 tests/browser_smoke.py target/axis/Axis.html axis
```

每个起点独立冷启动两次，各自复制检查点执行同一按法，核对每条轨迹末端的完整模拟器状态。共 12 × (10 + 16 + 10 × 37) = 4,752 对轨迹，校准时长在开发组会再次执行。Python 复算两条曲线、模型选择、按键时长、全部误差及画面坐标。Axis.json 含学习轨迹、校准样本、按键决策和两组全部坐标。Axis.csv 用 pilot 和 test 区分两组，Oracle 表示事后穷举。Axis.html 离线嵌入测试组延后 4 帧的 1,500 张截止画面。下载包不含 ROM 或存档。
