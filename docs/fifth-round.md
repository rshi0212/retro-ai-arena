# 第五轮 · 按键松开之后，游戏才有反应

[首页](../README.md) · [响应模型](../crates/training/src/impulse.rs) · [训练与复核](../apps/studio/src/study.rs) · [分组榜单](../apps/studio/src/standings.rs) · [ECHO 样本](https://github.com/rshi0212/rust-ai-emulator/blob/main/docs/fifth-round.md)

## 在本机复现实验

从两个仓库的共同父目录开始。已有仓库可跳过克隆。首次构建需要近期稳定版 Rust 和 Cargo，竞技场使用锁定的外部依赖。持续集成固定使用[模拟器 0375239](https://github.com/rshi0212/rust-ai-emulator/commit/03752394b4feef6b7e2e7f101855fc20bf6d5fa2)。

```sh
git clone https://github.com/rshi0212/rust-ai-emulator.git
git clone https://github.com/rshi0212/retro-ai-arena.git
cargo build --manifest-path rust-ai-emulator/Cargo.toml -p rae-host --release --frozen
cd retro-ai-arena
cargo build --workspace --release --locked
host=../rust-ai-emulator/target/release/rae-host
studio=./target/release/arena-studio
mkdir -p artifacts
"$studio" "$host" --echo --challenge 37 --learn --baselines --jobs 4 --export artifacts/echo-37.html
```

打开生成的 HTML，选择「RAM 响应模型」，依次点击第 1、2、3 帧。飞船前两帧留在起点，第 3 帧才前进。单次试键对进度字节的影响为 +1，延迟 2 帧。第 8 帧完成 6 次移动。切到「画面探索」，可观察把当前画面变化归因给最近一次按键会出什么错。首次导出后请另选新文件名，程序不覆盖现有报告。

去掉 `--export artifacts/echo-37.html` 就能启动本机网页。打开终端打印的地址，点击「启动比赛」。保留 `--learn` 可单独运行本地响应模型。去掉 `--echo` 可用同一策略比较无延迟的 LAB 样本。未指定外部选手时不连接模型服务。

## 模型获得了哪些信息

训练库只接收冷启动 RAM、实际手柄动作与随后每帧的 RAM。样本编号、画面、目标、达标帧、地址含义和其他选手的信息都不传给训练库。观赛台展示的坐标与图标读数来自单独的视觉模块。它们只供观众核对结果。

| 训练局 | 依次试按的键 | 目的 |
| --- | --- | --- |
| 1 | 全程等待 | 记录同一帧上本来就会发生的变化 |
| 2、3 | A、B、Select、Start，然后上、下、左、右 | 收集单次按键后的响应 |
| 4、5 | 右、左、下、上，然后 Start、Select、B、A | 在不同时间点检验同一响应能否复现 |

每局 16 帧，每次只按一个键一帧，再等待三帧。每局用独立的新进程重放后才可加入训练。对全部 2,048 个字节，模型计算相邻帧的差值，扣除空输入组在相同时刻的差值，以有符号字节表示结果。某个字节只有在正、反序实验中都只随同一按键、同一延迟产生相同变化时，才获得非零系数。`predict` 可查询特定按键在 0 至 3 帧后预测的单次增量。

单独的演示策略假设只有一个按键能引起可重复的持久变化。满足条件时在新一局连续使用该键。多个按键或零个按键符合时保持空输入。每场重新拟合，5 局训练与 1 局计分分开，训练不使用历史记忆或在线请求。若设置 `--fps`，只对计分局的决策施加实时截止。

这是一种小型、稀疏的离散响应模型。它可以检验确定性环境中的局部按键效果。效果可能来自计数器或动画，无法单靠它判断哪一个字节代表获胜。更长延迟、组合键、菜单切换、随机反馈和多阶段目标仍可能使判断失败。

## 只探测本地 ROM

只对自己有权使用且受当前模拟器支持的 iNES 文件执行。沿用上面的变量，将路径换成本机文件。可通过 `--skip` 在每局开始后先等待相同帧数，默认 0，范围 0 到 3,584。

```sh
"$studio" "$host" --inspect-rom ./roms/own-test.nes --skip 120
```

该命令单独运行，不能混用模型、网页、存储和导出选项。它启动 5 个实验进程和 5 个复核进程，输出 JSON 后退出，不改写 ROM，不上传观察数据，也不调用预设的通关判据。输入有等待时，每局连同等待阶段一起复核。

| 输出 | 解释 |
| --- | --- |
| `button` | 手柄掩码，A 为 1，B 为 2，Select 为 4，Start 为 8，上下左右依次为 16、32、64、128 |
| `offset` | 2 KiB 工作 RAM 内的十进制偏移 |
| `lag` | 0 表示执行动作后立刻读到变化，1 表示再过一帧，以此类推 |
| `delta` | 相对空输入对照的有符号增量 |
| `unique_action` | 唯一有稳定效果的按键。多个候选或证据不足时为 null |

测试另外生成一份不带 LAB 图形的原创 NROM。A 使 113 号字节减一，B 使 114 号字节加一。测试要求返回两条独立证据并保留空的唯一动作。代码见[本地 ROM 联调](../tests/studio_smoke.py)。

## 两个推理节点同场

每个 `--node PORT MODEL` 为一个独立的本机 Ollama 接口指定端口和模型。节点可以是本机进程，也可以是用户已建立的可信本地端口转发。需要确认实际推理地点和数据访问权限。竞技场只连接回环地址，不部署远程进程或分配显卡。

```sh
"$studio" "$host" --echo --challenge 37 --jobs 2 --matches 2 \
  --node 11434 "${MODEL_A:?}" --node 11435 "${MODEL_B:?}" --memory artifacts/echo-history
```

两台服务可以使用相同的模型名。端口不同的选手独立计分和保存经验。相同端口和模型名重复报名会被拒绝。ECHO 与 LAB 的历史互相隔离。密钥和云端数据边界沿用[第四轮接入说明](fourth-round.md)。本轮端口调度测试使用本机的两个模拟服务，不代表真实大模型吞吐或多机性能。

## 如何读榜

每位选手完成 RAM、画面与声音复核后加入当前场次的榜单。可切换达标帧数和本局达标耗时。耗时从本局开始采集计算，含本局推理和运行过程，不含此前的排队、探索、重放与加载。未达标的选手显示在末尾且没有名次，错误或尚未复核的选手不入榜。相同成绩并列。

榜单按本地、在线、内置策略和本地实验模型分组，再按可用经验局数分开。单场排名不能替代从第一次尝试起计时的[多局探索赛](third-round.md)。网页不提供正式的跨机器成绩认证。

## 测试范围

在竞技场根目录运行 `sh tests/paired.sh ../rust-ai-emulator`。矩阵覆盖 CHALLENGE、LAB 和 ECHO 三套公开变体，每套 256 个编号。ECHO 的预期有效键、进度偏移和延迟仅用于事后断言。CI 另用独立宿主进程检查本地 ROM、同名并发选手、经验隔离、开赛次数和浏览器交互。实测 256 个 ECHO 编号的有效键、进度地址和延迟全部匹配，独立重放确认每个编号的路线都在第 7 至 9 帧达标。所有变体来自原创诊断程序，尚未完成陌生商业游戏的盲测。
