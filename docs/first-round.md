# 首轮实验 · 从原始内存试出有效按键

[首页](../README.md) · [实验入口](../apps/demo/src/main.rs) · [模拟器诊断接口](https://github.com/rshi0212/rust-ai-emulator/blob/60e06bf697ce9060a453aae9df7e3d813ca1956c/docs/first-round.md)

这一轮验证一条完整路径。一个没有地址表的策略读取 RAM、尝试按键、选择影响额外字节的动作。每局结束后，竞技场用新进程重打一次，逐帧比对，最后才调用裁判。

**这是可复现的工程实验。** 三个选手都是仓库自带的确定性程序。没有调用在线或本地大模型，没有训练权重。样本、按键和判据全部公开，不能据此推断陌生商业游戏的通关能力。

## 运行

使用近期稳定版 Rust 和 Cargo。以下 Bash 命令从两个仓库的共同父目录开始。已有仓库可跳过对应的克隆步骤。运行时只应指定自己信任的模拟器程序。

```sh
git clone https://github.com/rshi0212/rust-ai-emulator.git
git clone https://github.com/rshi0212/retro-ai-arena.git
cargo build --manifest-path rust-ai-emulator/Cargo.toml -p rae-host --frozen
cd retro-ai-arena
cargo build --workspace --locked
cargo test --workspace --frozen
cargo build -p arena-demo --frozen
host=../rust-ai-emulator/target/debug/rae-host
./target/debug/arena-demo "$host"
```

首轮自动联调锁定[模拟器修订 60e06bf](https://github.com/rshi0212/rust-ai-emulator/commit/60e06bf697ce9060a453aae9df7e3d813ca1956c)。若需要复现同一修订，请在独立检出目录中使用该版本。竞技场可独立构建和单元测试，仅运行这场实验需要模拟器宿主。

## 怎么读结果

每位选手有 16 帧。诊断程序每帧更新一个时钟字节，仅在有效键被按下时更新另一个字节。后者第一次累计到 6 就算完成，裁判在整局结束后查找该边界。选手没有实时得分或终点通知。

| 选手 | 决策方式 | 可核对的结果 |
| --- | --- | --- |
| probe | 先观察一个空输入帧，排除当时变化的字节。依次试八个键，发现额外变化后重复该键 | 第 9 帧首次按到有效键，第 14 帧完成 |
| reference | 从第一帧直接保持已知的有效键 | 第 6 帧完成，作为已知答案的对照 |
| idle | 始终空输入 | 16 帧后未完成，验证计时器变化不会误判为通关 |

输出中的 `inputs` 以十六进制逐帧列出手柄掩码。probe 的前九次操作为 `00 01 02 04 08 10 20 40 80`。每局 `verified=16` 表示整段输入已核对。完成边界可以早于验证结束。

`observed_us` 从第一次观察交给策略时开始计时，到竞技场接收到完成帧的观察为止，包含决策、进程通信和观察传输。未扣除这些开销，不能当作硬件帧时间。此处只演示指标计算，不发布正式排名。

## 保存与复核

首次保存时指定一个不存在的目录。后续复核只需读取记录和启动新宿主，无须再次调用选手策略。

```sh
./target/debug/arena-demo "$host" --save trial-01
./target/debug/arena-demo "$host" --verify trial-01/probe.rae
./target/debug/arena-demo "$host" --verify trial-01/idle.rae
```

预期分别输出 `verified cleared frame=14` 和 `verified unfinished`。目录还会包含 `reference.rae`。已有目录不会覆盖。格式错误、非法输入、超出固定预算或重放分歧会使命令以失败状态退出。

## 哪些数据能得到验证

| 环节 | 实现 | 验收内容 |
| --- | --- | --- |
| 观察 | [进程适配器](../adapters/rust-emulator/src/lib.rs) | 核对握手、边界、响应长度与 2,048 字节原始 RAM |
| 决策 | [离线策略](../crates/agent/src/lib.rs) | 不读取测试程序的目标偏移，另用不同按键和地址做单元测试 |
| 执行 | [逐步运行器](../crates/runtime/src/runner.rs) | 合法按键、连续边界、固定总帧数、单调时间 |
| 封存 | [回放格式](../crates/replay/src/lib.rs) | 记录初始 RAM、每帧输入、相对时间和结果 RAM。模拟器内部另行重放并核对终态 |
| 复核 | [裁判](../crates/referee/src/lib.rs) | 再开独立进程重放，比较初态和逐帧结果，找出首次满足条件的边界 |
| 评分 | [计分](../crates/scoring/src/lib.rs) | 分开记录首通累计耗时和最短路线，未完成与待审不会获得零分优势 |

[持续集成](../.github/workflows/workspace.yml)会真实运行两个程序，保存并读回记录，再把 probe 的首帧从空输入改为有效键。重放必须拒绝这份记录，并定位到边界 1。

## 明确限制

- 探测策略只用一帧建立空输入对照。动画、随机数和延迟响应都可能导致误判。它没有学会通用的游戏规则。
- 首轮只有本机单手柄、逐帧模式、内存输入和固定诊断样本。图像传输与模型适配器见[第二轮](second-round.md)。
- 宿主独立运行，策略和裁判仍在同一受信演示进程中。不可用它承载不受信任的插件。正式盲测需要独立权限、保密判据和外部证据链。
- `RAEDIAG1` 记录是未签名的原始二进制数据，包含完整 RAM。仅用于本地诊断。复核能发现输入与结果不一致，不能证明记录作者、时间真实性或检测不影响可见 RAM 的所有输入改动。导入记录不参加耗时排名。
