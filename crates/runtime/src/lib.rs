//! 组织任务调度与比赛实例生命周期。

/// 按能力和资源分配任务，区分队列时间与比赛时间。
pub mod scheduler {}

/// 约定节点租约、超时、重试和唯一封存权。
pub mod worker {}

/// 控制观察、动作、计量和终止，不读取隐藏判据。
pub mod runner;

/// Monotonic control clock with at most one outstanding decision.
pub mod clock;
