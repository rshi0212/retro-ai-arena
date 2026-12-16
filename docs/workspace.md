# 竞技场工作区

[项目首页](../README.md) · [工作区清单](../Cargo.toml) · [模块设计](modules.md) · [比赛规则](rules.md)

工作区包含 17 个通用库包、4 个适配器包和 4 个应用。已实现的部分见[首轮实验](first-round.md)、[第二轮观赛](second-round.md)、[第三轮探索赛](third-round.md)、[第四轮观赛台](fourth-round.md)、[第五轮响应模型](fifth-round.md)、[第六轮路线探索](sixth-round.md)、[第七轮融合观察](seventh-round.md)、[第八轮规划赛](eighth-round.md)、[第九轮乱序与复用实验](ninth-round.md)、[第十轮按键实验](tenth-round.md)、[第十一轮双键实验](eleventh-round.md)和[第十二轮时机实验](twelfth-round.md)，其他包仍保留设计边界。以下按编译依赖说明边界，箭头从使用方指向依赖项。运行时的数据流见[系统架构](architecture.md)。

## 选手与环境

```mermaid
flowchart TD
    A["arena-agent"] --> M["arena-model"]
    L["arena-local-model"] --> C["arena-ollama"]
    O["arena-online-model"] --> C
    C --> M
    C --> P
    M --> P["arena-protocol"]
    A --> P
    E["arena-environment"] --> P
    R["arena-rust-emulator"] --> E
    R --> P
```

具体推理端点由适配器处理。智能体只引用模型边界和选手协议，不能沿依赖链访问裁判、完整回放或隐藏结果。模型与模拟器适配器各自独立构建。竞技场不要求本地检出模拟器仓库。

## 裁判与评分

```mermaid
flowchart TD
    F["arena-referee"] --> V["arena-replay"]
    F --> R["arena-results"]
    S["arena-scoring"] --> R
    M["arena-metering"] --> R
    B["arena-benchmark"] --> S
    B --> R
```

裁判和评分器共享结果契约。评分器只能依赖 `arena-results`，无法通过其依赖取得裁判实现或原始回放。计量摘要与裁决事实将由受信流程传递。模拟器已通过独立进程接入。选手与裁判间的进程隔离、凭据保护及访问控制仍需独立实现和测试。

## 包目录

点击包名可打开对应的模块声明与职责说明。表中列出仓库内直接依赖，完整关系以各包的 Cargo 清单为准。

| 包 | 职责 | 直接依赖 |
| --- | --- | --- |
| [`arena-protocol`](../crates/protocol/src/lib.rs) | 约定选手可见的匿名身份、观察、动作和回执 | 无 |
| [`arena-results`](../crates/results/src/lib.rs) | 独立定义可核验的裁决事实和计量摘要 | 无 |
| [`arena-plugins`](../crates/plugins/src/lib.rs) | 定义插件身份、依赖和版本协商边界 | 无 |
| [`arena-security`](../crates/security/src/lib.rs) | 定义权限校验、资源隔离和拒绝事件 | `arena-protocol` |
| [`arena-environment`](../crates/environment/src/lib.rs) | 将模拟器能力收窄成比赛许可的观察与操作 | `arena-protocol` |
| [`arena-rust-emulator`](../adapters/rust-emulator/src/lib.rs) | 连接诊断与变体进程，共享 PNG 编码 | `arena-environment`、`arena-protocol` |
| [`arena-model`](../crates/model/src/lib.rs) | 统一模型能力、请求和错误的边界 | `arena-protocol` |
| [`arena-local-model`](../adapters/local-model/src/lib.rs) | 连接本机 Ollama | `arena-ollama` |
| [`arena-online-model`](../adapters/online-model/src/lib.rs) | 加载云端凭据并选择托管服务 | `arena-ollama` |
| [`arena-ollama`](../adapters/ollama/src/lib.rs) | 管理聊天协议、可选画面、预算及合法按键 | `arena-model`、`arena-protocol` |
| [`arena-agent`](../crates/agent/src/lib.rs) | 组织选手决策、实验与隔离的任务记忆 | `arena-model`、`arena-protocol` |
| [`arena-training`](../crates/training/src/lib.rs) | 学习[延迟响应](../crates/training/src/impulse.rs)、[测量画面](../crates/training/src/vision.rs)和匹配 RAM | `arena-protocol` |
| [`arena-competition`](../crates/competition/src/lib.rs) | 冻结赛制、运行节奏与预算清单 | `arena-plugins`、`arena-protocol` |
| [`arena-metering`](../crates/metering/src/lib.rs) | 记录每次尝试的耗时、用量与计价依据 | `arena-protocol`、`arena-results` |
| [`arena-replay`](../crates/replay/src/lib.rs) | 界定可独立复核的证据包 | `arena-protocol` |
| [`arena-referee`](../crates/referee/src/lib.rs) | 从封存证据产生事实与复核意见 | `arena-replay`、`arena-results` |
| [`arena-scoring`](../crates/scoring/src/lib.rs) | 只依据已裁决的事实与计量摘要计算指标 | `arena-results` |
| [`arena-benchmark`](../crates/benchmark/src/lib.rs) | 分组计算首次完成和最短路线排行 | `arena-results`、`arena-scoring` |
| [`arena-storage`](../crates/storage/src/lib.rs) | 分离证据、[跨局记录](../crates/storage/src/records.rs)和公开成绩 | `arena-protocol`、`arena-results` |
| [`arena-runtime`](../crates/runtime/src/lib.rs) | 控制帧截止、迟到动作、独立重放和比赛实例生命周期 | `arena-competition`、`arena-environment`、`arena-metering`、`arena-plugins`、`arena-protocol`、`arena-replay`、`arena-security` |
| [`arena-api`](../crates/api/src/lib.rs) | 定义管理接口和只读客户端视图 | `arena-protocol`、`arena-results` |

[arena-demo](../apps/demo/src/main.rs) 只负责装配实验并调用各阶段。依赖清单见[应用包](../apps/demo/Cargo.toml)。[arena-watch](../apps/watch/src/main.rs) 装配观赛、PNG、只读服务与模型。依赖清单见[观赛包](../apps/watch/Cargo.toml)。[arena-league](../apps/league/src/main.rs) 组织多局试验、独立复核与分组报告。依赖清单见[探索赛包](../apps/league/Cargo.toml)。[arena-studio](../apps/studio/src/main.rs) 调度并发实例、复核经验、音画和 RAM，提供本机控制、[分组排名](../apps/studio/src/standings.rs)、独立的[只读试键实验](../apps/studio/src/study.rs)、[跨局探索](../apps/studio/src/survey.rs)、[规划试验](../apps/studio/src/planning.rs)与离线报告。依赖清单见[观赛台包](../apps/studio/Cargo.toml)。通用库包不依赖这四个应用。

## 新增模块时从哪里开始

| 目标 | 修改范围 | 保持独立的部分 |
| --- | --- | --- |
| 新增模型服务 | 在 `adapters/` 新建包，依赖 [模型边界](../crates/model/src/lib.rs) | 智能体与裁判不引用具体供应商 |
| 新增模拟环境 | 按[环境适配器](../adapters/rust-emulator/src/lib.rs)的职责划分，映射新环境能力 | 规则与评分不识别芯片或 ROM 地址 |
| 新增通关判据 | 扩展[裁判](../crates/referee/src/lib.rs)，明确证据和复核条件 | 选手侧不能获得新的隐含提示 |
| 新增排行榜 | 在[评分](../crates/scoring/src/lib.rs)定义指标，在[基准](../crates/benchmark/src/lib.rs)定义分组 | 能从现有事实复算的指标不需重放游戏 |

## 构建和查看依赖

在本仓库根目录使用近期稳定版 Rust 和 Cargo 运行下列命令。模拟器只使用仓库内的路径包。竞技场还使用 JSON、HTTP、TLS、Base64 和 PNG 相关外部包，首次构建需下载锁文件中指定的依赖。构建不需要模型、ROM 或服务密钥。

```sh
cargo build --workspace --locked
cargo tree --workspace --frozen
cargo fmt --all -- --check
cargo doc --workspace --no-deps --frozen
```

格式检查需要 rustfmt。生成的文档位于本地 `target/doc/` 目录。运行 `cargo test --workspace --frozen` 检查库与离线策略。[完整联调](first-round.md)另需本地的 rae-host 可执行文件。

## 上游协议

原创模拟器适配器对齐 [Rust AI Emulator 环境协议](https://github.com/rshi0212/rust-ai-emulator/blob/main/docs/protocol.md)。模拟器宿主测试覆盖边界 120 按右 3 帧、推进 5 帧的例子。竞技场当前使用 RAE/1 的单帧子集，逐帧保存完整输入和 RAM。[观赛模式](second-round.md)另用 VIDEO 获取同一边界的画面。[观赛台](fourth-round.md)还会校验 LAB/1 或 ECHO/1 标识并通过 AUDIO 读取最近一帧的声音。
