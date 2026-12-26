//! 引擎层：任务编排、进度上报、线程池管理。
//!
//! 模块划分：
//! * [`job`] —— 任务编排（`start` / `Job` / `Summary`）
//! * [`progress`] —— 进度与逐文件状态行
//! * [`conflicts`] —— 同名冲突的询问闸门
//! * [`error`] —— 类型化失败（取消 / 密码 / 权限）
//! * [`elevate`] —— 提权任务的进程间协议（作业文件 + 状态文件）
//! * [`fsutil`] —— 不跟随链接的遍历、临时文件守卫、路径安全
//! * [`algo`] / [`csa`] / [`archive`] / [`zipwrite`] / [`rar`] / [`sevenz`] / [`selftest`] / [`sys`]

pub mod algo;
pub mod archive;
pub mod conflicts;
pub mod convert;
pub mod csa;
pub mod custom;
pub mod elevate;
pub mod error;
pub mod fsutil;
pub mod job;
pub mod native;
pub mod progress;
pub mod rar;
pub mod rewrite;
pub mod selftest;
pub mod sevenz;
pub mod space;
pub mod sys;
pub mod transfer;
pub mod verify;
pub mod zipwrite;

#[allow(unused_imports)] // ConflictHook 由提权子进程转发冲突时使用
pub use conflicts::{ConflictAct, ConflictHook, ConflictReq, Conflicts};
pub use error::Fail;
pub use job::{start, start_with, Event, Format, Job, JobOptions, Mode, Outcome, Summary};
pub use progress::{Progress, Row, RowState};

pub mod sfx;

pub mod sfx_icon;
