use crate::FormRevision;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lifecycle {
    Active,
    Retired,
    Dropped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PendingProjection {
    Value {
        revision: FormRevision,
        editor_sequence: u64,
    },
    Retired,
}

pub(super) struct BindingState {
    lifecycle: Lifecycle,
    pending: Option<PendingProjection>,
    drain_scheduled: bool,
    suppressed_through: FormRevision,
}

impl BindingState {
    pub(super) const fn new() -> Self {
        Self {
            lifecycle: Lifecycle::Active,
            pending: None,
            drain_scheduled: false,
            suppressed_through: FormRevision::INITIAL,
        }
    }

    pub(super) const fn lifecycle(&self) -> Lifecycle {
        self.lifecycle
    }

    pub(super) fn queue_value(&mut self, revision: FormRevision, editor_sequence: u64) -> bool {
        if revision <= self.suppressed_through {
            return false;
        }
        self.refresh_value(revision, editor_sequence)
    }

    pub(super) fn refresh_value(&mut self, revision: FormRevision, editor_sequence: u64) -> bool {
        if self.lifecycle != Lifecycle::Active {
            return false;
        }
        self.enqueue(PendingProjection::Value {
            revision,
            editor_sequence,
        })
    }

    pub(super) fn suppress_through(&mut self, revision: FormRevision) {
        self.suppressed_through = self.suppressed_through.max(revision);
        if matches!(
            self.pending,
            Some(PendingProjection::Value { revision: pending, .. }) if pending <= revision
        ) {
            self.pending = None;
        }
    }

    pub(super) fn retire(&mut self) -> bool {
        if self.lifecycle != Lifecycle::Active {
            return false;
        }
        self.lifecycle = Lifecycle::Retired;
        self.enqueue(PendingProjection::Retired)
    }

    fn enqueue(&mut self, projection: PendingProjection) -> bool {
        self.pending = Some(projection);
        !std::mem::replace(&mut self.drain_scheduled, true)
    }

    pub(super) fn drain(&mut self) -> Option<PendingProjection> {
        self.drain_scheduled = false;
        match (self.lifecycle, self.pending.take()) {
            (Lifecycle::Retired, Some(PendingProjection::Retired)) => {
                Some(PendingProjection::Retired)
            }
            (Lifecycle::Active, value @ Some(PendingProjection::Value { .. })) => value,
            _ => None,
        }
    }

    pub(super) fn close(&mut self) {
        self.lifecycle = Lifecycle::Dropped;
        self.pending = None;
        self.drain_scheduled = false;
    }
}
