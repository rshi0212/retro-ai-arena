# 第七轮 · 用 RAM 和画面共同探索本地 NES 文件

[首页](../README.md) · [搜索策略](../crates/training/src/survey.rs) · [执行与复核](../apps/studio/src/survey.rs) · [联调测试](../tests/survey_smoke.py) · [样本生成器](https://github.com/rshi0212/rust-ai-emulator/blob/main/docs/seventh-round.md)

在 Dock 37 中，取钥匙前后会两次经过同一个岔路口。画面上这两个时刻完全相同，内存里有一个稳定字节不同。把它们当成同一个状态，搜索就会错过通往出口的路线。

## 实测结果

| 文件 | 用于区分状态的观察 | 状态数 | 冷启动试验数 | 候选路线 | 去掉开场等待后 |
| --- | --- | ---: | ---: | ---: | ---: |
| Dock 37 | RAM | 1 | 9 | 未找到 | — |
| Dock 37 | 画面 | 11 | 99 | 未找到 | — |
| Dock 37 | RAM 与画面 | 22 | 198 | 8 帧 | 7 帧 |
| Pulse 37 | RAM 与画面 | 8 | 72 | 4 帧 | 3 帧 |

试验数是已探索的状态与动作组合数，不含校准、旧记录复查和候选路线重放。三种模式使用相同的动作顺序与上限。只看 RAM 的策略在 Dock 中试完最初的九种输入就停了。两个单独通道没有找到路线，只能说明这个搜索算法在该样本上的限制。融合策略在 Dock 上的 198 次试验共执行 1,224 帧，在 Pulse 上的 72 次试验共执行 252 帧。学习成本和最终一次操作的帧数需分开报告。

两个样本都由另一个仓库的 Rust 程序生成，均通过普通文件入口加载。搜索模块没有游戏编号、手柄语义、内存表、攻略、游戏名或判据。它按状态做广度优先搜索，不调用语言模型。两个原创公开样本均针对测试目的设计，无法据此估计任意陌生游戏的成功率。

## 在本机复现

从两个仓库的共同父目录执行。已有仓库可跳过克隆。需要近期稳定版 Rust。持续集成固定使用[模拟器 a8eb81c](https://github.com/rshi0212/rust-ai-emulator/commit/a8eb81c3ed297ca047f384b598fd95cfca29f260)。

```sh
git clone https://github.com/rshi0212/rust-ai-emulator.git
git clone https://github.com/rshi0212/retro-ai-arena.git
cargo build --manifest-path rust-ai-emulator/Cargo.toml --release --frozen -p rae-host
cd retro-ai-arena
cargo build --release --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/release/arena-studio
mkdir -p artifacts
out=$(mktemp -d artifacts/survey.XXXXXX)
"$host" --make-rom dock 37 "$out/a.nes"
"$host" --make-rom pulse 37 "$out/b.nes"
"$studio" "$host" --survey-rom "$out/a.nes" --rounds 12 --memory "$out/db"
"$studio" "$host" --survey-rom "$out/a.nes" --memory "$out/db" --export "$out/dock.html"
"$studio" "$host" --survey-rom "$out/a.nes" --sense ram --export "$out/ram.html"
"$studio" "$host" --survey-rom "$out/a.nes" --sense video --export "$out/video.html"
"$studio" "$host" --survey-rom "$out/b.nes" --export "$out/pulse.html"
printf '%s\n' "$out"
```

打开离线页面，点击状态图或绿色按键，查看记录中的后继状态。Dock 的 S05 与 S11 对应同一岔路口，画面一致，只有 S11 带有钥匙。播放路线可逐步对照。网页使用每个状态首次到达时的代表画面，不运行 ROM。它保存前 64 个状态的预览，超出范围时显示占位提示。

## 探索自己的文件

```sh
"$studio" "$host" --survey-rom ./roms/own.nes --boot 60 --hold 4 --rounds 24 --memory "$out/db" --export "$out/own.html"
```

请只使用有权运行且当前模拟器支持的 NES 文件。此命令在本机处理，不连接外部推理服务。每次选择新的导出文件名。默认开场等待 1 帧，可设置为 1 到 120 帧。每次按键保持 1 到 8 帧，默认 1 帧。每次最多新增 216 次试验，可用 `--rounds` 调整为 1 到 512 次。同一记录累计上限为 512 次，更长的前缀需要更多计算。

1. 开场后记录连续八次空输入观察，标记在此期间自行变化的 RAM 字节和像素。按 `--sense fused`、`ram` 或 `video` 从其余数据生成状态。执行器在三种模式下都采集两个通道，只有所选通道用于决定状态是否重复。
2. 对每个首次发现的状态，从冷启动重新走到该处，分别追加等待或八个单键之一。把新观察加入待测列表。没有读档、改写内存或提前读取通关条件。
3. 只有已发现状态的九种输入全部测完，且存在唯一的非起始状态在九种输入后都保持原样，才提出候选路线。候选从两个独立进程复跑，核对逐帧输入、RAM 和原始像素，并比对每段前缀与此前试验的终点。
4. 尝试删除整段开场等待。只有剩余每一帧的两个通道在去除自动变化后均对齐，且新路线能通过原始逐帧复核，才输出 `direct`。这里只尝试这一种删减，无法保证全局最优。
5. `--memory` 按 ROM 内容 SHA-256、算法版本、观察方式和时序参数分区。记录保存按顺序计算的摘要。再次启动时按同一顺序从冷启动重建已测状态，摘要不一致即拒绝继续。改文件名不影响读取。复查旧试验仍消耗时间。记录不含 ROM、画面和模型参数。HTML 含画面和文件摘要，请自行控制分享范围。

## 复核与通关的区别

通用模式的 `finish` 始终为 null。`replay_verified` 表示候选输入能得到相同结果。卡死、失败画面、菜单都可能满足候选条件。只有对这两个自制文件，独立测试脚本才会在搜索结束后按输入重新运行，检查右上角完成标记首次出现的帧。另有一个持续计数的独立程序用来检验预算耗尽时不会给出虚假成绩。

组合键、难以预测的动画、随机状态、延迟反馈、长时间引导流程都可能让状态数量剧增。若两段历史产生相同可见状态但后续规则不同，当前搜索只保留第一次到达的路径，可能错过解法。适用场景是规模有限、可重复的小型实验。
