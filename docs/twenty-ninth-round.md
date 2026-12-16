# 第二十九轮 · Compass 跨类型位移与路线复用

[首页](../README.md) · [实验代码](../examples/compass.py) · [证据复核](../tests/compass_smoke.py) · [Tracker 对照](twenty-sixth-round.md) · [Scout 双手柄标定](twenty-eighth-round.md)

在 Chase 中，单按下、右各 8 帧会分别下移、右移 12 像素。连续按下再按右却只下移 16 像素。要求下移 16 像素时，按单步位移相加的策略选了两次下，复测走了 24 像素。记忆策略选了下再右，走了 16 像素。

从 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 成功运行中下载 Retro-AI-Arena-Compass。离线打开 Compass.html，默认选择 Chase。切换到「目标选键」，对比同一目标的相加与记忆结果。空输入和操作结果取自相同时刻。图中绿框表示定位结果，橙色虚框表示预测位置或指定目标。

## 逐项结果

沿用 [17 款游戏](../examples/homebrew.json) 和 [4 个补充样本](../examples/tracker.json)，含一个移动示例。12 个原版可运行，5 个使用[兼容副本](twenty-fifth-round.md)，4 个无法加载。17 个可运行样本中，10 个找到可重复位移。Tracker 当时通过 5 个，要求反向回程，判定标准不同。此轮新增检出 MashyMashy、Stallar、Chase、CodeMaster 和 6502 NES Game。

| 样本 | 单步复测通过组数 | 两步位移预测 | 相加选键 | 记忆选键 |
| --- | ---: | ---: | ---: | ---: |
| Falling | 1 | 2/4 | 1/1 | 1/1 |
| 8-Bit Table Tennis | 2 | 2/4 | 2/2 | 2/2 |
| Galaxy Patrol | 2 | 4/4 | 2/2 | 2/2 |
| MashyMashy | 2 | 1/4 | 1/1 | 1/1 |
| Concentration Room | 6 | 12/16 | 9/16 | 16/16 |
| Pong | 2 | 1/4 | 2/3 | 3/3 |
| Stallar | 1 | 2/4 | 3/4 | 4/4 |
| Chase | 1 | 2/4 | 2/4 | 4/4 |
| CodeMaster | 2 | 1/4 | 1/1 | 1/1 |
| 6502 NES Game | 1 | 3/4 | 2/4 | 2/4 |
| 合计 | 20/20 | 30/52 | 25/38 | 36/38 |

2048、Thwaite、RoboRun、Furniture Fight、Snek、File Fixers、Flappy NES 未检出，可能与菜单、动画、过渡或方向限制有关。Petris、Nova the Squirrel、Runner 和 Witch n' Wiz (Compo) 未加载。未检出不能据此判定游戏没有响应。

## 实验方法

1. 沿用 Tracker 的三个开局序列，尝试到首个产生候选的起点。分别空等或按四个方向键之一 18 帧，松开 12 帧。每条测量序列都从冷启动重放两次，核对各采样画面。决策只看 256 × 240 调色板索引，不读 RAM、游戏名或源码。
2. 在第 8、30 帧分别枚举六种按键对。取两张按键画面相对空输入都变化的 20 到 1,024 个像素，外框最大 48 × 48。沿两个轴分别搜索正负 4 到 96 像素。只统计颜色相同且目标处发生变化的像素，要求匹配率至少 65%，领先次优至少 6 个百分点。两次位移必须不同，允许垂直交叉或同向跳转。单步复测延迟 4 帧，要求外框各坐标误差不超过 4，两个位移各自的横纵绝对误差之和不超过 2。
3. 优先采用第 30 帧的候选，每步按 18 帧松 12 帧。仅第 8 帧有候选时每步按 8 帧，直接衔接。对各按键对枚举两步顺序，允许重复，重复路线用首次出现的模板。先求位移和，再延后 4 帧实测。用模板在同期空输入与操作画面分别全屏搜索，计入所有同色模板点。若匹配不可靠且两键有共同不变的坐标，就将该坐标限定在原值上下 4 像素重试。这一步帮助区分外观相同的两侧球拍。仅全屏搜索命中 26/52，加入限制后命中 30/52，含 2 条仍无法定位的失败路线。
4. 各样本从实测两步位移中取不重复的非零向量作为目标。相加法用预测向量，记忆法用已测向量，按横纵绝对误差之和最小选路线，并列取首个。冻结选择后延迟 9 帧复测，共用同一路线的策略共享该次录像。误差之和不超过 2 像素为命中，无法定位计失败。6502 NES Game 有两个目标因起步时间改变后误差过大而两种方法均失败。

目标来自记忆表，结果只检验已见路线换时点复用。Concentration Room 占 16 个目标，去掉该游戏后相加法命中 16/22，记忆法命中 20/22。测量和评分使用相同的视觉规则，没有独立坐标真值。阈值参考了本批样本。移动图形可能是菜单光标，未验证角色身份、未知关卡、得分或通关。没有调用语言模型。

## 复现

使用相邻的 [rust-ai-emulator 2e14836](https://github.com/rshi0212/rust-ai-emulator/commit/2e1483652c116cb2d922f0ef6ea01aff2d11d884)，需 Rust、Python 3.10 以上、curl。首次按清单下载并核对散列，实验产物不含 ROM。

```sh
cargo build --manifest-path ../rust-ai-emulator/Cargo.toml --release --locked -p rae-host
python3 examples/compass.py ../rust-ai-emulator/target/release/rae-host target/homebrew-cache target/compass
python3 tests/compass_smoke.py target/compass
python3 tests/browser_smoke.py target/compass/Compass.html compass
```

最后一项需要 google-chrome。Compass.json 记录输入起点、采样摘要、候选与复测，images 索引指向 HTML 内嵌画面。Compass.csv 为 52 条路线，Goals.csv 为两种方法的 76 条目标记录。手柄掩码 16、32、64、128 依次为上、下、左、右。向右和向下为正。
