# 第三轮 · 同一场挑战，多局试验

[首页](../README.md) · [比赛入口](../apps/league/src/main.rs) · [学习策略](../crates/training/src/lib.rs) · [计时](../crates/runtime/src/clock.rs) · [排名](../crates/benchmark/src/lib.rs)

这次可以用完全相同的起点，比较单局试键、多局探索和模型决策。默认实验没有网络推理。选手看不到变体编号、地址说明、对手历史或裁判判据。程序、生成规则和测试结果均公开，适合调试，无法证明参赛模型没有预先看过答案。

## 直接跑一场

从两个仓库的共同父目录开始。已有仓库可跳过克隆。首次构建需下载竞技场依赖，推荐使用近期稳定版 Rust。联调固定使用[模拟器 20ed5b0](https://github.com/rshi0212/rust-ai-emulator/commit/20ed5b0f06958219cb945baba7df93513d5c8a0d)。

```sh
git clone https://github.com/rshi0212/rust-ai-emulator.git
git clone https://github.com/rshi0212/retro-ai-arena.git
cargo build --manifest-path rust-ai-emulator/Cargo.toml -p rae-host --frozen
cd retro-ai-arena
cargo build --workspace --locked
cargo test --workspace --frozen
host=../rust-ai-emulator/target/debug/rae-host
league=./target/debug/arena-league
mkdir -p artifacts
"$league" "$host" --challenge 37 --out artifacts/trial-37
```

用浏览器打开生成目录下的 `report.html`。点「多局学习」和「第 2 局」，再点第 5 帧和第 12 帧。两次向上都改变了 0x008C，这个变化在相同帧号的空输入局里没有发生。观察表还会显示持续变化的 0x0021 和间歇跳动的 0x0035。只有观众看到这段解释。

| 公开样本 37 | 第一局 | 第二局 | 第三局 |
| --- | --- | --- | --- |
| 多局学习 learner | 记录 16 帧空输入 | 每键试两次，发现按键和地址 | 重复向上，第 6 帧达标 |
| 单局试键 probe | 误把干扰计数器当成有效反馈 | 从头再试，仍未达标 | 未达标 |
| 空输入 idle | 未达标 | 未达标 | 未达标 |

每局都跑满 16 帧，完成帧由独立重放之后的裁判确定。学习策略只拿到已执行的按键和原始 RAM。对于每个偏移，它把试键局的单帧变化减去空输入局同一帧的变化，按字节循环计算。只有某个键两次产生相同非零差值、其他键均无影响且地址唯一时，才会采用这个键。证据不足时再次试键。它假设冷启动可复现、动作影响立即出现，而且唯一有效动作推动目标。多个角色、延迟反馈或随机状态都可能打破这些假设。

## 快慢模式

```sh
"$league" "$host" --challenge 255 --rounds 3 --fps 30 --out artifacts/fast-255
./target/debug/arena-watch "$host" --probe --fps 20
```

| 选项 | 动作截止 | 计量 |
| --- | --- | --- |
| 省略 `--fps` | 模拟器停在当前边界等待模型 | 每帧调用一次，仍受请求超时限制 |
| `--fps 1` 到 `--fps 60` | 从首个观察起按绝对时间计算每帧截止点 | 迟到、工作线程仍忙或已过截止点均执行空输入，记录 misses |

实时组每局最多一个在途决策，不堆积请求，迟到结果不能用于后续帧。模型得到上一帧实际执行的按键。模型等待不会拖停实时帧时钟，模拟器本身、截图开销与操作系统调度仍会限制实际速度。收到的协议错误会中止实验，过期动作不会生效。已发出的过期网络请求仍可能消耗额度。这里的帧率是实验节奏，网页回放速度另外设置。`arena-watch` 沿用第二轮固定演示，变体比赛请用 `arena-league`。

## 同组比较模型

以下是可选命令。名称需要替换为实际可用的模型。使用在线命令会把观察数据发给云服务，并可能消耗额度。请先阅读[本地及云端的隐私边界](second-round.md)。

```sh
"$league" "$host" --local 'MODEL_A' --local 'MODEL_B' --rounds 2 --out artifacts/local
"$league" "$host" --local 'VISION_MODEL' --vision --fps 10 --out artifacts/local-vision
# 需要通过安全方式预设 OLLAMA_API_KEY
"$league" "$host" --cloud 'MODEL_C' --cloud 'MODEL_D' --rounds 2 --out artifacts/cloud
```

- 一场只使用一个挑战编号、一种节奏和相同的模型观察权限。可重复指定本地或在线模型，共计最多 16 个。允许同一名称分别参加本地组和云端组。两组分开排名。加 `--baselines` 可同时运行独立的内置策略组。
- 不指定模型时默认 3 局。指定模型后默认 1 局。显式 `--rounds` 可选 1 至 8 局。每个模型请求次数上限为局数乘 16。模型在每局开始时重建连接对象，只带入本选手已复核的历次按键和 RAM 变化。可选画面只传当前局的上一帧。不会训练权重或跨命令持久化模型记忆。
- 首通榜按首次开放观察到有效完成的累计微秒排序，计入此前失败局、局间复核和准备。速通榜按成功局最少游戏帧数排序。值相同共享名次，例如 1、1、3。未达标保留记录，名次和成绩为 null。当前为单次运行的本机实验榜，无跨主机公信力。

## 核验与重跑

```sh
"$league" "$host" --challenge 37 --verify artifacts/trial-37/entry-1-round-3.rae
sh tests/paired.sh ../rust-ai-emulator
```

第一条用新模拟器复核输入和 RAM，输出 16 个已核验帧与完成帧 6，绝不采用导入耗时参与排名。第二条离线编译一次临时的双仓库实验，逐个运行 32 种地址和 8 种按键的组合。每个变体用全新学习状态运行三局，并用另一实例重放。实测第一、二局均为 0 个达标，第三局 256 个全部在第 6 帧达标。该测试直接连接两个 Rust 库。另有[独立进程联调](../tests/league_smoke.py)覆盖变体 37、255、分榜、模型间记忆隔离和迟到响应。

`--out` 仅创建新目录。它包含报告 JSON、可离线交互的 HTML 和逐局 `.rae` 文件。报告显示模型名、按键、内存变化和耗时。原始记录包含完整 RAM。目录可能因中断只留下部分证据。记录没有签名，复核需要另行指定挑战编号，内容相同的轨迹不能证明样本来源。开启视觉后，比赛时还会对比两次输出的逐帧 PNG，导入文件不含图片。

公开变体使用同一个原创 NES 游戏和已知的裁判规则。这里评估的是在受控场景中发现即时按键效果的能力。通用 ROM 的终点识别、多步规划、正式隔离和实际模型比赛仍需进一步开发。
