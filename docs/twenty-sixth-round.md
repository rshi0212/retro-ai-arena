# 第二十六轮 · Tracker 从画面学习位移控制

[首页](../README.md) · [上轮实测](twenty-fifth-round.md) · [实验脚本](../examples/tracker.py) · [新增样本](../examples/tracker.json) · [验证](../tests/tracker_smoke.py)

在 8-Bit Table Tennis 中，让左侧球拍向下移动 10 像素。固定按 6 帧走了 18 像素，Tracker 根据试按结果选择了 3 帧，走了 9 像素。打开 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 中的 Retro-AI-Arena-Tracker 实验包，离线查看 `Tracker.html`，切换目标、原始画面和空输入对照。选择 Concentration Room 可查看按格移动的光标。

## 覆盖范围

保留上轮 17 款游戏，另加 Chase、CodeMaster、Flappy NES 和移动示例 6502 NES Game。共 21 个样本，12 个原版可加载，5 个使用[上轮兼容副本](twenty-fifth-round.md)，4 个未加载。17 个可运行样本中有 5 个通过验证，另 12 个暂缓定位。新增 4 个样本均未通过定位。未通过可能与初始菜单、画面变化、运动速度或判定阈值有关，不能据此认定游戏不响应输入。

| 样本 | 方向 | 18 帧负向 / 正向位移 | 固定 6 帧命中 | 自动命中 |
| --- | --- | ---: | ---: | ---: |
| Falling | 水平 | −24 / +23 | 1/6 | 6/6 |
| 8-Bit Table Tennis | 垂直 | −54 / +54 | 2/6 | 6/6 |
| Galaxy Patrol（兼容副本） | 垂直 | −36 / +36 | 2/6 | 6/6 |
| Pong（兼容副本） | 垂直 | −72 / +64 | 0/6 | 6/6 |
| Concentration Room | 垂直 | −48 / +48 | 2/6 | 6/6 |
| Concentration Room | 水平 | −48 / +48 | 2/6 | 6/6 |
| 合计 | 6 个轴 | | 9/36 | 36/36 |

## 如何选动作

1. 仅从手柄输入和模拟器的 256 × 240 调色板索引画面判断。沿用上轮启动序列。找不到可验证的轴时再试一次 Start 后的画面，以及等待 180 帧、按 A 4 帧、松开 20 帧的起点。在首个成功起点检查两个轴后停止。游戏名和 RAM 不参与控制决策。
2. 从同一起点分别松开、按负方向和正方向，统一在 30 帧结束时与松开画面对照。两种方向都改变的区域必须有 40 至 1,024 个像素，且能放进 48 × 48 的框中。沿轴平移空输入模板，搜索正负 110 像素内的匹配。匹配率至少 80%，最高与次高相差至少 6 个百分点。要求方向正确，空输入也必须唯一定位在原位。
3. 比较按住 8、12、18 帧再松开到同一时点的位移。连续移动按 12 帧观测估计速度，长按可能触及边界。若 8、12 帧均为一步而 18 帧恰好两步，另用单帧试按确认步长。每个方向都要通过按 8 帧、松 3 帧、反向 8 帧、再松 11 帧的回程测试，允许偏差 2 像素。
4. 先确定每个轴的全部动作，再开始评分。测试序列统一先空等 3 帧，与试探序列错开。连续移动目标为正负 10、15、20 像素，按各自方向的速度取整到最近的帧数。按格移动目标为正负 1、2、3 格，每次按 2 帧，间隔 4 帧。对照组方向相同，固定按住 6 帧。每次都补齐到 30 帧，位置误差不超过 2 像素计为命中，无法定位计为未命中。

## 如何解读

这是对已经通过验证的局部图形做短程位移预测。定位与评分使用相同的视觉匹配规则，没有独立的游戏内部坐标真值。阈值在查看这批游戏表现后设定，测试时序不同，但游戏和起点并未留出。按格目标取自实测步长。基线没有做时长优化，36 个任务复用了部分相同按法及画面。结果不能外推到陌生游戏、连续实时操控、角色身份识别、得分或通关。

## 从源码复现

在 Arena 仓库根目录运行，使用相邻的 [RAE 82f8dfd](https://github.com/rshi0212/rust-ai-emulator/commit/82f8dfd57dcd6ec47865b10e30e555fa066af817)、Python 3.10 以上及 curl。首次运行按[原有清单](../examples/homebrew.json)和[新增清单](../examples/tracker.json)下载并校验 SHA-256，缓存完整后可离线重跑。

```sh
cargo build --manifest-path ../rust-ai-emulator/Cargo.toml --release --frozen -p rae-host
python3 examples/tracker.py ../rust-ai-emulator/target/release/rae-host target/homebrew-cache target/tracker
python3 tests/tracker_smoke.py target/tracker
```

`Tracker.json` 记录启动序列、按键掩码与持续帧数、采样画面摘要、候选框、拒绝原因和目标误差。框坐标为包含端点的左右上下范围，顺序是左、上、右、下。相同起点下的重复输入只执行一次成对验证，共 302 对冷启动重放，每对的采样画面完全一致。`Tracker.html` 内嵌展示用画面。产物不含第三方 ROM。
