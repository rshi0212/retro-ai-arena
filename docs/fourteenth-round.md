# 第十四轮 · Rewind 快照对照

[首页](../README.md) · [研究宿主](https://github.com/rshi0212/rust-ai-emulator/blob/82f8dfd57dcd6ec47865b10e30e555fa066af817/docs/fourteenth-round.md) · [Rust 客户端](../adapters/rust-emulator/src/research.rs) · [计时脚本](../examples/rewind.py) · [原始测量](../tests/fixtures/rewind.json) · [首次构建](https://github.com/rshi0212/retro-ai-arena/actions/runs/49718964957)

第十三轮只调整试键顺序。第十四轮固定手柄搜索算法，测量从旧输入历史恢复整台机器能省去多少重复执行。首次测量在 GitHub Actions 的 Ubuntu CPU 上完成。下表为七组实验各自三次的中位数之和，耗时包括进程启动、搜索、复核和 JSON 输出。卡带生成、构建和制作报告不计时。

| 执行方式 | 探索进程启动 | 探索实际推进帧 | 校验另执行帧 | 耗时合计 |
| --- | ---: | ---: | ---: | ---: |
| cold 每次启动普通宿主 | 2,263 | 12,819 | 12,819 | 9.970 秒 |
| session 一场一个研究进程，每次回到初态 | 7 | 12,819 | 12,819 | 8.024 秒 |
| snapshot 同一进程复用精确按键前缀 | 7 | 2,335 | 2,335 | 1.801 秒 |

三种方式都是 2,263 次试按、14 个额外的普通宿主终点复核进程。快照在 2,030 次试按中复用了至少一帧，省去 10,484 帧，约 81.8%。与每次冷启动相比提速 5.53 倍，与单进程重跑相比提速 4.45 倍。普通宿主与研究宿主的校验方式也有差别，第一组与第二组的时间差不全来自启动进程。这里没有测实时游戏帧率、语言模型推理速度或不同机器上的加速比。

## 逐场对照

| 卡带 | 搜索策略 | 试按 | 冷启动 ms | 单进程 ms | 快照 ms | 复用帧 | 通关帧 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 37 | 独立探索 | 352 | 1506.6 | 1206.6 | 277.7 | 1567 | 9 |
| 37 | 仅单键和松键 | 11 | 19.4 | 11.9 | 11.3 | 1 | — |
| 101 | 独立探索 | 352 | 1515.5 | 1210.4 | 282.6 | 1567 | 9 |
| 101 | 迁移动作 | 352 | 1514.0 | 1207.5 | 278.3 | 1567 | 9 |
| 47 | 独立探索 | 387 | 1769.0 | 1443.2 | 307.0 | 1916 | 10 |
| 47 | 迁移动作 | 387 | 1768.8 | 1443.8 | 307.8 | 1916 | 10 |
| 202 | 独立探索 | 422 | 1877.0 | 1501.0 | 336.8 | 1950 | 10 |

每组内三种执行方式各排第一、第二、第三一次。每次都重新启动 Studio。三种方式的第一次到达、回退关系、失败终点和裁判画面全部相同。37 号单键对照仍无法离开起点。202 号保留一个失败终点和一个通关终点。换序后首次到达提前的效果仍来自[第十三轮](thirteenth-round.md)的动作迁移。

## 如何运行

从成功的 [Actions 工作流](https://github.com/rshi0212/retro-ai-arena/actions/workflows/workspace.yml) 下载 `Retro-AI-Arena-Rewind`，解压打开 `Rewind.html`。切换耗时、执行帧和启动次数，拖动试按编号查看前缀与新按键。选择同一位置的不同末键，查看记录中的实际去向。数据来自逐次记录的转移图，重建顺序及复用长度由测试核对。复核画面只显示所选终点的末帧。

`Rewind.csv` 包含 21 行、63 次计时及分项成本。`Rewind.json` 保存统计及输入和 RAM 的联合摘要。`Weave.json` 保存状态图、路线和复核 PNG。后续构建会重新计时，持续集成只要求非时间数据与原记录一致。

在两个仓库共同的上级目录运行。模拟器锁定为 [82f8dfd](https://github.com/rshi0212/rust-ai-emulator/commit/82f8dfd57dcd6ec47865b10e30e555fa066af817)。使用 Rust 工具链及 Python 3.10 以上的标准库。

```sh
cargo build --release --manifest-path rust-ai-emulator/Cargo.toml --frozen -p rae-host
cd retro-ai-arena
cargo build --release --locked -p arena-studio
host=../rust-ai-emulator/target/release/rae-host
studio=./target/release/arena-studio
out=$(mktemp -d target/rewind.XXXXXX)
"$host" --make-rom weave 202 "$out/202.nes"
"$studio" "$host" --weave-rom "$out/202.nes" --engine snapshot > "$out/run.json"
python3 examples/rewind.py "$studio" "$host" "$out/report"
python3 examples/rewind_report.py "$out/report"
printf '%s\n' "$out/report/Rewind.html"
```

## 证据和限制

- 省略 `--engine` 时使用第十三轮的冷启动行为和原始输出格式。显式选择 `cold`、`session` 或 `snapshot` 后增加 execution 字段。单键、预算、读入经验和导出经验仍使用原有规则。快照仅为研究模式服务，不能向竞赛提交其结果。
- 冷启动使用普通宿主逐条 SEAL。两种研究方式均在初始边界 SAVE。每条试按将余下按键交给两个独立副本，逐帧比较完整机器。命中缓存时两个副本复用同一个已验证前缀，不能据此独立证明该前缀正确。
- 每条试按按顺序将单字节长度、逐帧按键和末帧完整 2048 字节 RAM 写入 SHA-256。包括计时器和回显。三种方式必须得到相同摘要，并逐项比较所有状态边、候选路线和冷启动复核图像。另用[参数矩阵](../tests/paired.rs)对每个参数的每次试按逐字节交叉检查。
- 研究客户端检查分支号、槽位、编号、边界和复用长度，结束时检查初始 RAM 与封存响应。遇到错误即停止。缓存按槽位和精确手柄历史匹配，最多 32 条，淘汰时重新计算。进程退出后失效，不支持磁盘存档或跨游戏恢复。
