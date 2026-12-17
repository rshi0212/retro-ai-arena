# Retro AI Arena

**同一个陌生游戏，同一张手柄说明。哪个模型先学会通关？哪个模型能把路线缩得最短？**

*A modular benchmark for local and hosted AI agents exploring unfamiliar retro games.*

> **第三十四轮 · Axis 跨游戏松键时机学习**
>
> 在含 Runner 和 EDGERACE 的 7 款开源 NES 游戏上，松键曲线在 1,500 项短时定位测试中命中 1,331 项，比即时停下多 144 项。额外校准命中 1,305 项。事后穷举最多能命中 1,372 项。[查看方法、局限与交互复盘](docs/thirty-fourth-round.md)

> **第三十三轮 · Glide 试飞学习与提前爬升**
>
> Flappy NES 的 64 个测试开局中，Drift 跑满 53 场，Glide 跑满 64 场。使用平均参数并提前爬升也能跑满 64 场，按画面选择曲线进一步降低了高度预测误差。[对照两次旧失败、追加验证与双画面复盘](docs/thirty-third-round.md)

> **第三十二轮 · Drift 动态避障**
>
> Falling 的预判策略在三种模式的 27 场测试中全部跑满 2,400 帧，收集 192 枚金币。Flappy NES 的 9 场中有 7 场跑满，另两场在第 694 和 1,205 帧失败。[查看 108 场对照、逐帧输入和离线复盘](docs/thirty-second-round.md)

> **第三十一轮 · Insight 视觉推理与翻牌记忆**
>
> CodeMaster 困难模式的 6 个单人开局中，按反馈分组的策略全部解出，总提交次数由 46 降至 31。Concentration Room 五种桌面都完成清桌，即时回忆将轮次由 190 降至 151。[查看 38 场实验、两道特选难题和离线复盘](docs/thirty-first-round.md)

> **第三十轮 · Maze 视觉导航通关 Chase**
>
> 通道预判策略在三个起步时点都连续通过 5 关，收齐 257 颗宝石，全程没有掉命或恢复存档。标准开局共 471 次移动，冷启动复核 7,514 帧输入。[查看对照、通关复盘与复现方法](docs/thirtieth-round.md)

> **第二十九轮 · Compass 跨类型位移与路线复用**
>
> Compass 在 21 个开源 NES 样本中发现 10 个可重复位移的局部图形。更换起步时间后，查找实测路线命中 38 个已见目标中的 36 个，按单步位移相加选键命中 25 个。[查看逐项结果与离线复盘](docs/twenty-ninth-round.md)

> **第二十八轮 · Scout 球场自动标定**
>
> 在两款开源 NES 游戏中，Scout 从试按画面测出球拍速度、颜色与球场边界。改变颜色编号后重新标定，8 组自战的逐帧按键全部与原色一致。[查看实验与离线复盘](docs/twenty-eighth-round.md)

> **第二十七轮 · 双手柄视觉对战**
>
> Rally 在两款开源 NES 球拍游戏中测试静止、追球、预测三种策略。16 场交换位置的直接对战里，预测策略累计得 25 分，追球得 5 分。每场观察 1,500 帧，赛后冷启动复核输入和比分。

**[运行第二十七轮 Rally](docs/twenty-seventh-round.md) · [运行第二十六轮 Tracker](docs/twenty-sixth-round.md) · [运行第二十五轮开源游戏测试和 Cascade](docs/twenty-fifth-round.md) · [运行第二十四轮 Prism 实验](docs/twenty-fourth-round.md) · [运行第二十三轮 Pivot 实验](docs/twenty-third-round.md) · [运行第二十二轮 Horizon 实验](docs/twenty-second-round.md) · [运行第二十一轮 Crosscheck 实验](docs/twenty-first-round.md) · [运行第二十轮 Context 实验](docs/twentieth-round.md) · [运行第十九轮 Fusion 实验](docs/nineteenth-round.md) · [运行第十八轮跨游戏对照](docs/eighteenth-round.md) · [运行第十七轮提前停止实验](docs/seventeenth-round.md) · [运行第十六轮策略对照](docs/sixteenth-round.md) · [运行第十五轮断点续跑](docs/fifteenth-round.md) · [复现第十四轮快照对照](docs/fourteenth-round.md) · [复现第十三轮混合输入和模型轮换](docs/thirteenth-round.md) · [复现第十二轮时机实验](docs/twelfth-round.md) · [运行第十一轮组合键对照](docs/eleventh-round.md) · [复现第十轮按键实验](docs/tenth-round.md) · [复现第九轮双模型对照](docs/ninth-round.md) · [复现第八轮规划赛](docs/eighth-round.md) · [复现第七轮实验](docs/seventh-round.md) · [复现第六轮实验](docs/sixth-round.md) · [运行第五轮试键实验](docs/fifth-round.md) · [打开第四轮观赛台](docs/fourth-round.md) · [运行第三轮探索赛](docs/third-round.md) · [观看轨道试飞和接入模型](docs/second-round.md) · [运行首场实验](docs/first-round.md) · [工作区与依赖图](docs/workspace.md) · [Cargo 清单](Cargo.toml)**

从 [模型](crates/model/src/lib.rs)、[智能体](crates/agent/src/lib.rs)、[裁判](crates/referee/src/lib.rs) 或 [评分](crates/scoring/src/lib.rs) 查看模块声明。在仓库根目录运行 `cargo build --workspace --locked` 可单独构建本项目。

## 已验证的诊断样例

**组合与延迟**在四份原创 Duet 样本上识别到按下后 2 至 4 帧才生效的组合。保留相同按键时，迁移将首次达标从第 103 次试验提前到第 82 次。换掉有效按键后，反而从第 87 次推迟到第 89 次。[查看终点误判与实测边界](docs/eleventh-round.md)。

**按键与记忆**在两种 Relay 接线上检验短暂回显、持续变化与隐藏状态。自适应搜索在两款样本上均找到 6 帧路线。只靠画面的搜索和两款小型语言模型均未在 8 轮预算内达标。[查看 22 份运行记录与复核方法](docs/tenth-round.md)。

**双模型 CPU 对照**在两款原创样本上分别使用三个种子。SmolLM2-135M 有 60 次选择，全部选第二项，6 局中通过 4 局。360M 通过 5 局，61 次选择仍都落在前两项。按发现顺序探索的 FIFO 通过 6 局。九次成功的模型组路线再次执行时均无需模型请求。[用标准库生成离线复盘页](docs/ninth-round.md)。

**规划赛**同时记录探索成本、首通耗时和最短路线。三个对照策略分别按发现时间先后或固定的菜单位置选择。在两款样本的正序和倒序试验中，SmolLM2 在全部 41 次选择中都选第二项，完整复现了固定选第二项的策略。[查看 CPU 实验与复核方法](docs/eighth-round.md)。

**卡带探索**使用同一套 Rust 搜索策略。Dock 37 的内存与画面分别只能区分 1 个和 11 个状态，组合后可区分 22 个。去掉开场等待后，Dock 与 Pulse 两个自制样本分别用 7 帧和 3 帧到达通过独立检查的终点。任意本地 ROM 只报告可重放的候选路线。[查看方法、对照组与局限](docs/seventh-round.md)。

**两关试飞**中，策略在 QUEST 37 失败 16 次后于第 135 帧首次达标。探索完成后，策略从观察到的 RAM 状态关系中找到一条 11 帧路线，经冷启动重放后保存。256 个编号是同一个公开测试程序的参数变体。[查看探索过程、实测结果与局限](docs/sixth-round.md)。

**延迟反馈实验**把最新的按键与此前的按键分开检验。在 ECHO 37 中，模型从 5 局输入和未标注 RAM 中找出延迟 2 帧的响应，随后在第 8 帧达标。可以查看[实验过程和限制](docs/fifth-round.md)，或只用本地探测命令检查自己有权使用的 NES 样本。

**观赛台**使用带可见计数器的原创样本。37 号样本的画面探索策略首次在第 11 帧达标。重启后复核上局记录并复用按键，第 6 帧达标。[按步骤复现](docs/fourth-round.md)可以查看飞船坐标、生命、得分和关卡如何与 RAM 对齐。

**探索赛**采用带干扰计数器的 256 种公开变体。默认挑战 37 中，多局策略先用一局建立空输入对照，再用一局试键。它自己找到了有效按键和进度字节，第三局第 6 帧达标。[查看学习过程](crates/training/src/lib.rs)与[复核方法](docs/third-round.md)。

**原始演示**保留第二轮结果。在同一个自制 NES 测试程序中，直接按已知键的对照策略在第 6 帧完成目标。只看内存、依次试键的策略在第 14 帧完成。空输入组到第 16 帧仍未完成。每局均由独立的新模拟器进程重放核验。这项实验验证观察与控制流程，不能代表商业游戏或真实模型的成绩。

## 目标赛制下，智能体知道什么

比赛开始时，给每位选手相同的目标、按键说明、工具清单与资源预算。智能体可以读取未标注的原始工作 RAM，按需查看同一时刻的游戏画面，提交手柄动作并保存自己的观察。它需要自行判断哪个变化与移动有关、何时应该等待，以及什么事件可能意味着完成目标。

竞技场不提供游戏攻略、内存地址含义、奖励提示或人类示范。选手不能修改内存、读取裁判状态或通过外部搜索获得答案。正式成绩来自规定起点上可独立复核的一局。

## 两类计时与分组

| 研究问题 | 主要成绩 | 需要同时公开 |
| --- | --- | --- |
| 谁最早学会通关 | 从首次开放观察到首次有效通关的现实耗时 | 尝试次数、模型等待、预算、未通关样本 |
| 谁找到了更短的路线 | 从规定起点至通关边界的最少有效游戏帧数 | 核心与制式、操作权限、回放验证结果 |

实时组的游戏持续推进，逐步组可以停下来分析。两种模式各设本地榜和在线榜。只有运行规则、信息权限和资源口径一致时，才提供跨组对照。可在[示例成绩单](docs/benchmark.md)查看同一组选手为何会产生两位冠军。

## 三条独立路径

```mermaid
flowchart TD
    R["冻结赛制、预算和起点"] --> W["隔离的比赛实例"]
    W -->|"只读 RAM 与可选画面"| A["参赛智能体"]
    A <--> M["本地或在线模型适配器"]
    A -->|"手柄动作"| G["权限与时序检查"]
    G --> W
    W -->|"实际输入与检查点"| E["封存证据"]
    E --> V["独立裁判与回放验证"]
    V --> S["评分规则"]
    S --> L["分组榜单与复核记录"]
```

Rust 主控负责比赛生命周期。首选环境为独立的原创 Rust 模拟器 [Rust AI Emulator](https://github.com/rshi0212/rust-ai-emulator)。环境、模型、智能体、裁判和评分器均按版本接入。变更评分权重时可以重算既有证据，无须让模型重打一遍。

## 阅读路径

| 关注点 | 设计文档 |
| --- | --- |
| 模型、本地游戏、独立裁判如何协作 | [系统架构与信任边界](docs/architecture.md) |
| 要增加一个模型、模拟器或榜单，需要实现哪些职责 | [模块与插件](docs/modules.md) |
| 陌生游戏的提示边界、快慢模式、存档和反作弊 | [比赛规则草案](docs/rules.md) |
| 如何判定通关、统计未通关样本、复算排名 | [裁判、评分与示例成绩单](docs/benchmark.md) |
| 第一场比赛要证明什么 | [路线图与验收](docs/roadmap.md) |
| 如何贡献提案和测试案例 | [贡献指南](CONTRIBUTING.md) |

## 开放范围

本仓库原创内容采用 [MIT 许可](LICENSE)。游戏文件、模型权重、API 凭据、未公开测试集与真实选手的私有记录不随仓库分发。欢迎先从一项可以复核的比赛规则或一个反例开始讨论。
