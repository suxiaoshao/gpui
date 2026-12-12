//! A repeatable operation with retained data, a problem, and a running attempt.

use std::mem;

/// Identifies one started attempt of an [`Operation`].
///
/// [`Operation::start`] hands the id to the closure that creates the task, so
/// the task can report back with it. A completion or progress report that
/// carries the id of an attempt that is no longer running is ignored.
/// Ids are local to one operation instance. Route reports back to the
/// instance that issued the id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RunId(u64);

/// A comparable projection of an [`Operation`]: which of its three fields are
/// set. It never borrows a payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    /// No data, no problem, nothing running.
    Idle,
    /// The first attempt is running.
    Loading,
    /// Data is available.
    Ready,
    /// An attempt is running while data remains available.
    Refreshing,
    /// The latest attempt failed and there is no data.
    Unavailable,
    /// An attempt is running after one failed without data.
    Retrying,
    /// Data is available and the latest attempt failed.
    Degraded,
    /// An attempt is running while degraded data remains available.
    RefreshingDegraded,
}

impl Phase {
    /// Whether an attempt is running in this phase.
    pub fn is_running(self) -> bool {
        matches!(
            self,
            Self::Loading | Self::Refreshing | Self::Retrying | Self::RefreshingDegraded
        )
    }
}

/// What [`Operation::complete`] did with a result.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Completion {
    /// The result settled the running attempt. `rerun` is true when another
    /// attempt was queued with [`Operation::queue_rerun`] while it ran; the
    /// owner starts it.
    Settled { rerun: bool },
    /// The attempt is no longer running; the result was dropped.
    Stale,
}

impl Completion {
    /// Whether the result belonged to an attempt that no longer runs.
    pub fn is_stale(self) -> bool {
        matches!(self, Self::Stale)
    }
}

struct Running<Task, Progress, Repair> {
    run: RunId,
    // Declared first so it is dropped before the rest of the attempt.
    _task: Task,
    progress: Progress,
    repair: Option<Repair>,
    rerun: bool,
}

/// A fallible operation that can run repeatedly, for long-term storage in an
/// owner: an Entity, a Global or a field.
///
/// - `data` is the last successful result. A failed attempt keeps it.
/// - `problem` is the latest failure. A successful attempt clears it.
/// - The running attempt owns its `Task`, a `Progress` value the owner may
///   update while it runs, and the `Repair` it was started with, if any.
///
/// Cancelling drops the task and leaves data and problem as they were.
/// The owner creates tasks, routes completion back with [`complete`] and
/// notifies; the operation decides what a result does to the state.
///
/// When the operation is dropped, a running task is dropped before the data.
///
/// [`complete`]: Operation::complete
#[must_use = "operation state must be retained"]
pub struct Operation<Data, Problem, Task, Progress = (), Repair = ()> {
    running: Option<Running<Task, Progress, Repair>>,
    data: Option<Data>,
    problem: Option<Problem>,
    next_run: u64,
}

impl<Data, Problem, Task, Progress, Repair> Default
    for Operation<Data, Problem, Task, Progress, Repair>
{
    fn default() -> Self {
        Self::new()
    }
}

impl<Data, Problem, Task, Progress, Repair> Operation<Data, Problem, Task, Progress, Repair> {
    /// An operation with no data, no problem and nothing running.
    pub const fn new() -> Self {
        Self {
            running: None,
            data: None,
            problem: None,
            next_run: 0,
        }
    }

    /// The last successful result, kept while later attempts run or fail.
    pub fn data(&self) -> Option<&Data> {
        self.data.as_ref()
    }

    /// Mutable access to the retained data, for edits the owner makes in
    /// place, such as removing an entry it deleted.
    pub fn data_mut(&mut self) -> Option<&mut Data> {
        self.data.as_mut()
    }

    /// The latest failure, kept while a later attempt runs.
    pub fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }

    /// Whether an attempt is running.
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// The running attempt.
    pub fn run(&self) -> Option<RunId> {
        self.running.as_ref().map(|running| running.run)
    }

    /// The progress the running attempt last reported.
    pub fn progress(&self) -> Option<&Progress> {
        self.running.as_ref().map(|running| &running.progress)
    }

    /// The repair the running attempt was started with.
    pub fn active_repair(&self) -> Option<&Repair> {
        self.running.as_ref()?.repair.as_ref()
    }

    /// Whether another attempt was queued to follow the running one.
    pub fn is_rerun_queued(&self) -> bool {
        self.running.as_ref().is_some_and(|running| running.rerun)
    }

    /// The id the next started attempt will receive.
    ///
    /// For an owner that has to create the task before it can borrow the
    /// operation mutably; [`start`](Self::start) hands the same id to its
    /// closure. Start synchronously without allowing another attempt to
    /// start between reading the id and installing the task.
    pub fn next_run(&self) -> RunId {
        RunId(self.next_run)
    }

    /// Which fields are set.
    pub fn phase(&self) -> Phase {
        match (
            self.data.is_some(),
            self.problem.is_some(),
            self.is_running(),
        ) {
            (false, false, false) => Phase::Idle,
            (false, false, true) => Phase::Loading,
            (true, false, false) => Phase::Ready,
            (true, false, true) => Phase::Refreshing,
            (false, true, false) => Phase::Unavailable,
            (false, true, true) => Phase::Retrying,
            (true, true, false) => Phase::Degraded,
            (true, true, true) => Phase::RefreshingDegraded,
        }
    }

    /// Starts an attempt unless one is running.
    ///
    /// `spawn` receives the attempt's id and returns its task; it is not
    /// called when an attempt is already running, and `None` is returned.
    /// Data and problem are kept until the attempt completes.
    pub fn start(&mut self, spawn: impl FnOnce(RunId) -> Task) -> Option<RunId>
    where
        Progress: Default,
    {
        self.begin(None, spawn)
    }

    /// Starts an attempt that carries out a caller-selected repair, unless
    /// one is running. See [`start`](Self::start).
    pub fn start_repair(
        &mut self,
        repair: Repair,
        spawn: impl FnOnce(RunId) -> Task,
    ) -> Option<RunId>
    where
        Progress: Default,
    {
        self.begin(Some(repair), spawn)
    }

    /// Cancels the running attempt, if any, and starts a new one.
    pub fn restart(&mut self, spawn: impl FnOnce(RunId) -> Task) -> RunId
    where
        Progress: Default,
    {
        self.cancel();
        self.begin(None, spawn)
            .expect("nothing runs after cancellation")
    }

    fn begin(&mut self, repair: Option<Repair>, spawn: impl FnOnce(RunId) -> Task) -> Option<RunId>
    where
        Progress: Default,
    {
        if self.is_running() {
            trace_ignored("start", self.phase());
            return None;
        }
        let run = RunId(self.next_run);
        self.next_run = self
            .next_run
            .checked_add(1)
            .expect("operation run id exhausted");
        let task = spawn(run);
        self.running = Some(Running {
            run,
            _task: task,
            progress: Progress::default(),
            repair,
            rerun: false,
        });
        Some(run)
    }

    /// Asks for another attempt after the running one, for a request that
    /// arrives while it runs. Returns false, and queues nothing, when no
    /// attempt is running: the owner can start one right away.
    pub fn queue_rerun(&mut self) -> bool {
        match &mut self.running {
            Some(running) => {
                running.rerun = true;
                true
            }
            None => false,
        }
    }

    /// Records progress for the running attempt. Returns false, and keeps
    /// nothing, when `run` is no longer running.
    pub fn report_progress(&mut self, run: RunId, progress: Progress) -> bool {
        match &mut self.running {
            Some(running) if running.run == run => {
                drop(mem::replace(&mut running.progress, progress));
                true
            }
            _ => {
                trace_ignored("progress", self.phase());
                false
            }
        }
    }

    /// Settles attempt `run` with its result.
    ///
    /// Success replaces the data and clears the problem; failure replaces the
    /// problem and keeps the data. The final state is installed before
    /// releasing the task, then any replaced data or problem. A result for
    /// an attempt that is no longer running is dropped and changes nothing.
    pub fn complete(&mut self, run: RunId, result: Result<Data, Problem>) -> Completion {
        let Some(running) = self.running.take_if(|running| running.run == run) else {
            trace_ignored("completion", self.phase());
            return Completion::Stale;
        };
        let rerun = running.rerun;
        let replaced = self.install_result(result);
        drop(running);
        drop(replaced);
        Completion::Settled { rerun }
    }

    /// Settles synchronous work without a task.
    ///
    /// Accepted while nothing runs and there is no problem, the same states
    /// that accepted `Settle` before: success replaces the data, failure
    /// keeps it alongside the problem. Returns false, and drops the result,
    /// otherwise.
    pub fn settle(&mut self, result: Result<Data, Problem>) -> bool {
        if self.is_running() || self.problem.is_some() {
            trace_ignored("settle", self.phase());
            return false;
        }
        drop(self.install_result(result));
        true
    }

    fn install_result(&mut self, result: Result<Data, Problem>) -> (Option<Data>, Option<Problem>) {
        match result {
            Ok(data) => (self.data.replace(data), self.problem.take()),
            Err(problem) => (None, self.problem.replace(problem)),
        }
    }

    /// Cancels the running attempt: drops its task and any queued rerun, and
    /// keeps data and problem as they were. Returns whether one was running.
    pub fn cancel(&mut self) -> bool {
        self.running.take().is_some()
    }

    /// Cancels the running attempt and forgets data and problem. Ids of
    /// earlier attempts stay stale.
    pub fn reset(&mut self) {
        let running = self.running.take();
        let replaced = (self.data.take(), self.problem.take());
        drop(running);
        drop(replaced);
    }
}

fn trace_ignored(what: &'static str, phase: Phase) {
    #[cfg(feature = "tracing")]
    tracing::debug!(?phase, what, "ignored operation request");

    #[cfg(not(feature = "tracing"))]
    let _ = (what, phase);
}
