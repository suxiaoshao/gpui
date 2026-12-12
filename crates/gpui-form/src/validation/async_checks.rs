use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

use gpui::Task;

use crate::topology::CanonicalAddress;

pub(crate) struct AsyncValidation {
    next_generation: u64,
    pending: HashMap<u64, PendingValidation>,
}

struct PendingValidation {
    address: CanonicalAddress,
    rule: Cow<'static, str>,
    task: Option<Task<()>>,
}

impl AsyncValidation {
    pub(crate) fn new() -> Self {
        Self {
            next_generation: 1,
            pending: HashMap::new(),
        }
    }

    pub(crate) fn is_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    pub(crate) fn reserve(&mut self, address: CanonicalAddress, rule: Cow<'static, str>) -> u64 {
        let generation = self.next_generation;
        self.next_generation = generation
            .checked_add(1)
            .expect("async validation generation space exhausted");
        self.pending.insert(
            generation,
            PendingValidation {
                address,
                rule,
                task: None,
            },
        );
        generation
    }

    pub(crate) fn attach(&mut self, generation: u64, task: Task<()>) {
        if let Some(pending) = self.pending.get_mut(&generation) {
            pending.task = Some(task);
        }
    }

    pub(crate) fn cancel_rule(&mut self, address: &CanonicalAddress, rule: &str) -> HashSet<u64> {
        let mut generations = HashSet::new();
        self.pending.retain(|generation, pending| {
            if &pending.address == address && pending.rule == rule {
                generations.insert(*generation);
                false
            } else {
                true
            }
        });
        generations
    }

    pub(crate) fn cancel_all(&mut self) -> HashSet<u64> {
        let generations = self.pending.keys().copied().collect();
        self.pending.clear();
        generations
    }

    pub(crate) fn finish(&mut self, generation: u64) -> bool {
        self.pending.remove(&generation).is_some()
    }
}
