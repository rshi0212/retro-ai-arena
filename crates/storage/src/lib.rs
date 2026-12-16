//! 区分证据、私有经验和可公开成绩的存储边界。
//!

/// 管理不可变证据引用与受限保留期限。
pub mod artifacts {}

/// 区分私有任务记录、可公开摘要和修订历史。
pub mod records;

/// 分批保存跨会话探索的只读观察。
pub mod journal;
