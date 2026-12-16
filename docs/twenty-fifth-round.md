# 第二十五轮 · 开源 NES 实测与 Cascade

[首页](../README.md) · [输入清单](../examples/homebrew.json) · [实测脚本](../examples/homebrew.py) · [双入口算法](../crates/training/src/weave/prism.rs)

## 17 款开源游戏

从 [GitHub Actions](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 的成功构建下载 Retro-AI-Arena-Homebrew，打开 `Homebrew.html`。选择游戏与单键，切换按住和松开后的两个时点。报告保留原始调色板索引，映射为 Studio 的显示色。数据包不包含第三方 ROM。

每款游戏先尝试原文件。8 款原版和 5 款兼容副本完成输入测试，另 4 款无法加载。每次冷启动等待 180 帧，按 Start 4 帧，等待 120 帧，分别按八个单键或保持空输入 18 帧，最后松开 12 帧。每路独立执行两次，对比全部 8 个采样点。13 款共 117 对重放均一致。

下表统计第 322 帧或第 334 帧与同一时刻空输入对照存在像素差异的单键数。点击游戏名查看上游版本。许可列列出仓库声明，使用各项目素材时请另查上游说明。

| 游戏 | 类型 | 许可 | 运行条件 | 有差异的键数 |
| --- | --- | --- | --- | ---: |
| [Falling](https://github.com/xram64/falling-nes/tree/52dcb8a951200562e696dfc2aba5d4d14edd0078) | 躲避 | MIT | 原版 | 3 |
| [8-Bit Table Tennis](https://github.com/mike42/8bit-table-tennis/tree/v1.0) | 体育 | MIT | 原版 | 3 |
| [Galaxy Patrol](https://github.com/rlannon/NES_GalaxyPatrol/tree/f969ada9ee7fd4e6a403a6f2fad58f9ff1f40f1c) | 街机射击 | MIT | 去除末尾 8 KiB 零填充 | 4 |
| [2048](https://github.com/mmuszkow/2048-nes/tree/d0b2841384b7881619e53863d5bb7a27263ccccd) | 数字益智 | Unlicense | 原版 | 4 |
| [MashyMashy](https://github.com/mitch3b/MashyMashy/tree/47717930a036a4207e9a6816b4c1a1475dbd230b) | 连按挑战 | MIT | 原版 | 8 |
| [Petris](https://github.com/fixermark/petris/tree/cb90ba45f8c0f28ff04ec4923b0a4ba42e817c4b) | 宠物互动 | MIT | 未运行 | — |
| [Concentration Room](https://github.com/pinobatch/croom-nes/tree/v0.02a) | 记忆翻牌 | GPL-3.0 | 原版 | 4 |
| [Thwaite](https://github.com/pinobatch/thwaite-nes/tree/v0.04) | 防御 | GPL-3.0 | 原版 | 4 |
| [RoboRun](https://github.com/heaven-hm/roborun-nes/tree/1.1) | 平台跳跃 | GPL-3.0 | 原版 | 0 |
| [Furniture Fight](https://github.com/pinobatch/rhde-nes/tree/v0.07) | 策略对战 | GNU All-Permissive | 原版 | 6 |
| [Snek](https://github.com/zorchenhimer/nes-snek/tree/release) | 贪吃蛇 | MIT | NROM 按 iNES 读取 | 2 |
| [Pong](https://github.com/zorchenhimer/nes-pong/tree/v1.2) | 双人对战 | BSD-3-Clause | NROM 按 iNES 读取 | 3 |
| [File Fixers](https://github.com/wendelscardua/file-fixers/tree/0.1.0) | 角色扮演 | MIT | MMC3 使用易失内存，不测存档 | 4 |
| [Stallar](https://github.com/wendelscardua/stallar/tree/0.1.0) | 街机挑战 | MIT | MMC3 使用易失内存，不测存档 | 3 |
| [Nova the Squirrel](https://github.com/NovaSquirrel/NovaTheSquirrel/tree/v1.0.6a) | 动作平台 | GPL-3.0 | 未运行 | — |
| [Runner](https://github.com/zorchenhimer/nes-runner/tree/v1) | 跑酷 | MIT | 未运行 | — |
| [Witch n' Wiz (Compo)](https://github.com/mhughson/mbh-A53-witchnwiz/tree/v1.0.0-nesdevcompo) | 解谜平台 | MIT | 未运行 | — |

- 《2048》按上键结束时像素差为零，再过 12 帧有 2,659 个像素不同。只检查按键结束时可能漏掉延迟反馈。
- 《RoboRun》在这两个时点均未检测到差异，仍需确认启动和输入时机。其他游戏的画面差异可能来自菜单、暂停或计时变化，无法据此判断角色受到控制或关卡已完成。
- Galaxy Patrol 的原件多出 8 KiB 全零尾部。Snek 和 Pong 的副本将简单 NROM 的 NES 2.0 标记转为 iNES。File Fixers 和 Stallar 的副本保留 MMC3，使用宿主的 8 KiB 易失内存，未验证持久化。仅在临时副本上处理，PRG 与 CHR 内容不变。
- Petris 文件长度与头部不符，尾部含非零内容。Nova the Squirrel、Runner、Witch n' Wiz 比赛版的板卡或头部超出当前加载器范围。原始错误见 `Homebrew.json`。
- 仅测试确定性单键输入，没有训练模型、自动识别玩法或评测真实游戏通关率。

## 从源码复现

在 Arena 根目录运行。相邻目录使用 [RAE 82f8dfd](https://github.com/rshi0212/rust-ai-emulator/commit/82f8dfd57dcd6ec47865b10e30e555fa066af817)。需 Python 3.10 以上和 curl。首次运行按清单从上游获取游戏，SHA-256 校验后放入本地缓存。后续可离线重跑。

```sh
cargo build --manifest-path ../rust-ai-emulator/Cargo.toml --release --frozen -p rae-host
host=../rust-ai-emulator/target/release/rae-host
python3 examples/homebrew.py "$host" target/homebrew-cache target/homebrew
```

## 独立对照实验 · Cascade

此项只在原创 Relay 上验证。保留默认行为和 [Prism](twenty-fourth-round.md) 接口。新选项先运行 Prism，仅在修正第一个入口后仍有冲突时，才尝试另一个入口。拒绝重复改写同一个键，分别核验两个入口的响应与视觉证据，忽略两个可疑键后仍须唯一支持原候选。最后重放完整替换计划，逐项对照两轮历史。最多修正两个入口，预算不足或仍有矛盾时暂缓提交。两个逻辑节点可以共享同一 RAM 观测，不能证明游戏内部存在两个不同的隐藏状态。

同一批 224 个留出变体的 double 组，Prism 全部暂缓，Cascade 全部通过事后独立裁判，试按从 35,778 增至 43,418（增加 21.35%）。逻辑帧从 194,160 增至 249,904。第 1 号样本在第 163 次试按发现第二个冲突，183 次完成第二次拆分，199 次完成重放并选择候选 9。Studio 对改版卡带仍标记为 unscored。

把上轮实验包解压到 target/prism。下列示例在最后一次试按前中断并恢复。两轮证据在 `goal.challenge.refinement` 和 `goal.challenge.second`，与 Prism 使用不同的 Recall 目录标识。

```sh
cargo build --locked -p arena-studio
memory=$(mktemp -d)
for n in 198 199; do
  target/debug/arena-studio "$host" --weave-rom target/prism/double-1.nes --engine snapshot --singles \
    --goal target/prism/Beacon-goal.json --goal-mode fusion --context target/prism/Context-model.json \
    --challenge cascade --memory "$memory" --verify-memory --probes "$n" > "target/double-$n.json"
done
```

完整批次可按上轮文档从源码重建后，在同一终端运行下列命令。报告保存首轮、第二轮的试按与观测记录。

```sh
python3 tests/cascade_smoke.py "$studio" "$host" "$out/challenge.log" "$out/report" "$out/cascade"
```
