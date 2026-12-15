# 第四轮 · 用观赛台复现跨局学习

[首页](../README.md) · [比赛调度](../apps/studio/src/competition.rs) · [视觉测量](../crates/training/src/vision.rs) · [经验存储](../crates/storage/src/records.rs) · [本机服务](../apps/studio/src/web.rs)

Studio 把同一份手柄输入、游戏画面、声音与 RAM 变化放在一条时间线上。默认运行三种公开策略。每位选手使用独立的模拟器进程，每局固定 16 帧，结束后另起进程重放。观众能查看裁判结果和画面匹配的地址。模型只能收到自己的观察记录。

## 先不接模型，比较两次启动

在两个项目的共同父目录运行。已有仓库可跳过克隆。需要近期稳定版 Rust 和 Cargo。首次构建竞技场时需要下载锁定的依赖，模拟器联调使用 [f4688b4](https://github.com/rshi0212/rust-ai-emulator/commit/f4688b47840a8c4b2f563d443f77d35a12596bf8)。

```sh
git clone https://github.com/rshi0212/rust-ai-emulator.git
git clone https://github.com/rshi0212/retro-ai-arena.git
cargo build --manifest-path rust-ai-emulator/Cargo.toml -p rae-host --frozen
cd retro-ai-arena
cargo build --workspace --locked
host=../rust-ai-emulator/target/debug/rae-host
studio=./target/debug/arena-studio
mkdir -p artifacts
trial=$(mktemp -d artifacts/lab-37.XXXXXX)
"$studio" "$host" --challenge 37 --jobs 3 --memory "$trial/records" --export "$trial/first.html"
"$studio" "$host" --challenge 37 --jobs 3 --memory "$trial/records" --export "$trial/second.html"
echo "$trial"
```

打开刚打印目录里的两份 HTML。选「画面探索」，在第一局点击第 5 帧、第 6 帧。飞船的横坐标从 16 变为 48，同时手柄输入变成向上。策略从随后的一帧开始重复该键，在第 11 帧首次达标。第二次启动先复核旧局，再从冷启动的游戏中直接试用学到的按键，第 6 帧达标。两份文件都可离线切换选手、逐帧回看和试听整段声音。回放速度只改变浏览器的显示节奏。

| 样本 37 的内置策略 | 第一局 | 读取一局经验后 | 用来选择动作的信息 |
| --- | --- | --- | --- |
| 画面探索 tracker | 第 11 帧 | 第 6 帧 | 逐键尝试，重复让飞船向右移动的按键 |
| 内存试键 probe | 未达标 | 未达标 | 根据一帧空输入排除干扰，仍会误认另一计数器 |
| 空输入 idle | 未达标 | 未达标 | 始终等待 |

只有 [tracker](../crates/training/src/tracker.rs) 在这三种策略中复用经验做决定。另两组用于对照。这里测量的是公开程序上的确定性策略，不能用于估计大模型能力。多局 RAM 差分和分组排行榜仍由 [arena-league](third-round.md) 提供。

## 启动网页观赛

沿用上面的 shell 变量。下面的命令采用新的经验目录，默认只监听 [127.0.0.1:8790](http://127.0.0.1:8790/)。

```sh
"$studio" "$host" --challenge 37 --jobs 3 --matches 2 --memory "$trial/live"
```

浏览器点击「启动比赛」后可以切换选手。停止跟随直播后可回看之前的帧。赛后点击「开始下一场」复用同一批选手及经验目录。默认只允许启动一场，刷新页面不会加场。服务只保留最近一场的界面数据，需要独立保存报告时用单场的 `--export` 和新文件名。按 Ctrl+C 退出服务。

| 选项 | 含义 |
| --- | --- |
| `--challenge 0..255` | 默认 37，使用 [LAB/1 原创样本](https://github.com/rshi0212/rust-ai-emulator/blob/main/docs/fourth-round.md) |
| `--jobs 1..8` | 并发选手上限，默认 2。工作线程动态领取下一位选手，显示按报名顺序排列 |
| `--matches 1..8` | 本次服务允许的开赛次数。失败的场次也占用次数 |
| `--fps 1..60` | 开启限时决策。默认逐步等待。实时模式每名选手每局最多一个在途请求，超时帧空输入，迟到动作丢弃 |
| `--port PORT` | 更换网页端口，0 表示由操作系统分配。使用终端打印的地址访问 |
| `--memory DIR` | 显式开启跨局记录，省略时每场独立 |
| `--export NEW.html` | 立即执行一场并写入新文件，不能同时设置网页端口 |

服务仅接受同源空请求启动预设场次。它检查 Host、Origin 和下一场编号，拒绝重复、过期或超额的开赛请求。页面无法指定新模型、密钥、目标地址、输出路径或游戏动作。此工具假定本机用户可信，请勿对公网转发。并发槽位只规定调度上限，实际吞吐还取决于推理服务和设备负载。

## 接入本地和在线模型

在同一终端设置 `MODEL_A` 和 `MODEL_B` 为两个已安装的本机 Ollama 模型名。下例只发送未标注的 RAM 和输入历史，默认使用本机端口 11434。

```sh
"$studio" "$host" --local "${MODEL_A:?}" --local "${MODEL_B:?}" --jobs 2 --matches 2 --memory "$trial/local"
```

- 需要图片时添加 `--vision`。第一步还没有画面，后续决策附带前一帧的 PNG。选手收不到声音、图标读数、匹配地址、样本编号、对手轨迹或裁判反馈。
- 使用 `--ollama-port PORT` 选择本机端口。请核实本机推理服务的实际执行位置，避免本机服务转发请求。
- 在线模型使用 `--cloud MODEL`，从环境变量 `OLLAMA_API_KEY` 读取密钥。指定在线模型并开赛会把观察内容发送到 Ollama 托管服务，可能消耗额度。开启经验功能时还会发送该选手最近的输入和内存变化。不要把密钥写入命令行参数或提交到仓库。
- 可重复指定上述模型选项，最多八位模型选手。添加 `--baselines` 可同时运行三种对照策略。每名模型每场最多发起 16 次请求，每次限时 90 秒，不做自动重试。网页的场次限制不能代替供应商的费用上限。

## 匹配、复核与经验边界

1. 视觉模块知道 LAB/1 的飞船轮廓、图标和横条编码。它在画面中测量坐标、生命、得分和关卡，无需预填五项的 RAM 地址。
2. 对每一项读数，模块将整段时间序列与 2,048 个 RAM 字节逐个比对。样本不足、缺帧、读数不变时不认定地址。多个地址同步变化时保留全部候选。样本 37 第一局的五个唯一匹配依次为 `0x006C`、`0x006D`、`0x006E`、`0x006A`、`0x006B`。匹配只能说明该局中数值一致。
3. 新进程按实际输入重放，逐帧比较 RAM、原始像素和 PCM。只有复核通过才交给独立的样本裁判。失败的选手单独标记，其他选手保留已复核结果。
4. 记录按 LAB 协议版本、变体、来源、选手、端口、节奏和画面权限分开。成功复核后追加一份含输入、时间及 RAM 的 `.rae`。再次读入时重放最近最多七局，验证输入和 RAM。损坏的记录会使该选手本场失败。模型只得到自己的历史按键及 RAM 差分，不更新权重。
5. 本地目录不会自动清理旧局。需要支持硬链接的文件系统。记录未签名，模型名称和端口也无法确定权重版本，换核心或模型版本时请新建目录。录像含画面、声音、选手名和 RAM 变化，分享前请确认数据可公开。

## 回归测试

[Studio 联调](../tests/studio_smoke.py)用真实模拟器进程和一个本机服务模拟两位模型选手。首次请求互相等待，只有两路请求确实重叠才放行。第二场逐条检查模型收到的历史按键。另有损坏经验、网页重复开赛和跨来源请求测试。[浏览器测试](../tests/browser_smoke.py)使用 Chrome 检查七种视口下的逐帧定位、选手切换、音频解码与地址显示。

从竞技场仓库运行 `sh tests/paired.sh ../rust-ai-emulator` 可检查全部 256 组公开变体的 RAM 学习和图形测量。测试中的预期地址只用于事后断言。不同变体共享同一游戏规则和图形布局。仍需独立的陌生游戏样本，才能验证跨游戏泛化和无提示探索。
