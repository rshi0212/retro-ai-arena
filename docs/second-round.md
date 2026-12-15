# 第二轮 · 观赛、模型与逐帧复核

[首页](../README.md) · [运行器](../apps/watch/src/main.rs) · [原始模拟器](https://github.com/rshi0212/rust-ai-emulator/blob/c5b9ceb99426cab198cdedb119706ec805ae659b/docs/second-round.md) · [模型协议](../adapters/ollama/src/lib.rs)

这轮可以直接看见一个策略怎样试出有效按键。演示使用原创 NES 诊断程序「轨道试飞」，每局从冷启动开始，固定执行 16 帧。无需外部游戏文件、模型或密钥即可观看。以下命令适用于 Bash。

## 从零启动

从两个仓库的共同父目录开始。已检出的仓库可以跳过相应的克隆步骤。自动测试固定使用 [模拟器 c5b9ceb](https://github.com/rshi0212/rust-ai-emulator/commit/c5b9ceb99426cab198cdedb119706ec805ae659b)。

```sh
git clone https://github.com/rshi0212/rust-ai-emulator.git
git clone https://github.com/rshi0212/retro-ai-arena.git
cargo build --manifest-path rust-ai-emulator/Cargo.toml -p rae-host --frozen
cd retro-ai-arena
cargo build --workspace --locked
cargo test --workspace --frozen
host=../rust-ai-emulator/target/debug/rae-host
watcher=./target/debug/arena-watch
"$watcher" "$host" --probe
```

打开终端打印的地址，默认是 [127.0.0.1:8787](http://127.0.0.1:8787/)。可用 `--port 0` 自动选择空闲端口。用 Ctrl+C 结束服务。只运行自己信任的宿主程序，观赛服务仅供同一台机器上的用户访问。

**先看第 8 帧，再点第 9 帧。** 第 8 帧按左，只有计时字节变化。第 9 帧首次按右，飞船移动，另一个字节从 0 增至 1。策略据此继续按右。第 14 帧达标，比赛仍跑完 16 帧。画面下方的帧率选项只改变回放速度。方向键切帧，空格控制播放，观众不能发送游戏按键。

| 选手 | 观察与决策 | 诊断结果 |
| --- | --- | --- |
| `--probe`（默认） | 只对比 RAM，依次试键 | 第 14 帧达标 |
| `--right` | 知道答案的对照组，始终向右 | 第 6 帧达标 |
| `--idle` | 每帧等待 | 全程未达标 |
| `--local MODEL` | 本机 Ollama，按次请求 | 由实际返回的合法动作决定 |
| `--cloud MODEL` | 直接请求 Ollama Cloud | 由实际返回的合法动作决定 |

前三个选手是确定性程序。测试不会用其结果代替真实模型成绩。观赛页的中文解释属于观众界面，不会发送给模型。

## 导出和重放

```sh
mkdir -p artifacts
"$watcher" "$host" --export artifacts/orbit.html --trace artifacts/orbit.rae
./target/debug/arena-demo "$host" --verify artifacts/orbit.rae
```

使用新的文件名。指定 `--export` 后直接生成离线网页并退出，无需启动 HTTP 服务。浏览器中打开 HTML 即可查看。还可以用 `--trace` 保留逐帧输入、原始 RAM 和采集时间。两份文件都可能含观察数据，请按实验权限保存。

1. 模拟器返回当前边界的原始 RAM 和调色板索引。观赛模块编码为 256 × 240 PNG，记录相邻帧之间变化的字节。
2. 完整跑完 16 帧后，竞技场启动第二个宿主进程，重放同一串按键。此阶段不再调用模型。逐帧比对视频，并核对初始和后续 RAM、输入和帧号。
3. 只有核对通过，裁判才会查找最早达标帧。网页的「已复核」表示生成时通过了这些检查。HTML 没有签名，修改后无法自证真实性。`.rae` 不包含图像，单独复核它只验证原有输入和 RAM 记录。

页面显示采集期间的累计实际耗时，包含模型等待、通信以及此前帧的采集处理。它不代表主机硬件帧间隔，也不用于远程认证排名。

## 接本地或在线模型

以下示例继续使用上面的 `host` 和 `watcher` 变量。选择一条路径，替换成实际可用的模型名。程序不会安装模型，也不会自动切换服务。

```sh
# 本地，模型须已安装，服务须已在本机运行
"$watcher" "$host" --local 'YOUR_LOCAL_MODEL' --ollama-port 11434

# 本地多模态，需要支持图片的模型
"$watcher" "$host" --local 'YOUR_VISION_MODEL' --vision --export artifacts/vision.html

# 在线，事先通过安全方式设置环境变量 OLLAMA_API_KEY
"$watcher" "$host" --cloud 'YOUR_CLOUD_MODEL' --export artifacts/online.html
```

- **本地路径**只连接 127.0.0.1 的指定端口，不携带云端密钥，拒绝名称含 cloud 的模型。请确认服务实际使用本地权重，客户端无法识别代理或重命名后的远程模型。
- **在线路径**只有显式指定 `--cloud` 才使用。每局最多 16 次模型请求，可能消耗额度。发送内容包括任务说明、按键、当前 RAM 的非零字节、历史观察和已执行的按键。开启 `--vision` 后，从第二次请求起还会发送上一帧画面。不会把 ROM、裁判结论或密钥放入模型消息。不要把密钥写入仓库或命令参数。
- **两条路径**都使用逐步模式。服务器每次接收一份非流式请求。模型须只返回含一个整数的 JSON 对象，如 `{"buttons":1}`。上下、左右不能同时按下，0 表示等待。请求限时 90 秒，响应体上限 64 KiB。错误、超时、非法动作会中止本局，不自动重试或改用对照策略。

[联调测试](../tests/watch_smoke.py)用本机模拟端点检查 RAM、历史、图像和非法输入。测试还会只改动重放第 9 帧的一个像素，要求竞技场准确指出分歧并拒绝导出。[浏览器测试](../tests/browser_smoke.py)在 7 种宽度下检查图像、选帧、按键和播放控制。这些测试不依赖模型权重、API 密钥或外部推理服务。协议资料见 [Chat](https://docs.ollama.com/api/chat)、[Vision](https://docs.ollama.com/capabilities/vision)、[Cloud](https://docs.ollama.com/cloud) 和 [Authentication](https://docs.ollama.com/api/authentication)。

## 这一轮的边界

观赛接口只读，提供 `GET /` 和 `GET /state`。页面会在比赛进行时更新。演示很短，打开页面时常已执行完毕，可点「重播」。实验只接入普通逐步会话，未启用模拟器的研究存档。本页记录第二轮功能。最新的实时截止、多局探索及实验排名见[第三轮](third-round.md)。不要把本机不同进程视为安全沙箱。
