//! Caller-controlled, fallible operations.
//!
//! [`Operation`] keeps three independent fields: the last successful `data`,
//! the latest `problem`, and the attempt that is `running`. Its [`Phase`] is
//! derived from them. The caller constructs tasks, routes their results back
//! and notifies; the operation decides what a result does to the state.
//!
//! ```rust
//! use gpui_operation::{Completion, Operation, Phase};
//!
//! // A running task is an opaque handle the caller constructs.
//! struct MyTask;
//!
//! let mut operation = Operation::<i32, std::io::Error, MyTask>::new();
//! let run = operation.start(|_run| MyTask).unwrap();
//! assert_eq!(operation.phase(), Phase::Loading);
//! assert_eq!(
//!     operation.complete(run, Ok(42)),
//!     Completion::Settled { rerun: false }
//! );
//! assert_eq!(operation.data(), Some(&42));
//!
//! let run = operation.start(|_run| MyTask).unwrap();
//! let _ = operation.complete(run, Err(std::io::Error::other("offline")));
//! assert_eq!(operation.phase(), Phase::Degraded);
//! assert_eq!(operation.data(), Some(&42));
//! ```
//!
//! [`Transition`] is an independent convention for owner-defined state
//! machines that receive owned messages; `Operation` does not use it.

#![forbid(unsafe_code)]

mod operation;
mod transition;

pub use operation::{Completion, Operation, Phase, RunId};
pub use transition::Transition;
