use std::fmt;

use gpui_kit::{App, AppContext, Task};
use gpui_operation::{Operation, Phase};
use gpui_store::{Store, StoreChange};

use crate::catalog_options::CatalogOptions;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryCatalogProblem(String);

impl fmt::Display for QueryCatalogProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for QueryCatalogProblem {}

type CatalogOperation = Operation<CatalogOptions, QueryCatalogProblem, Task<()>>;

pub struct QueryCatalogState {
    operation: CatalogOperation,
    invalidation_generation: u64,
    covered_generation: u64,
}

impl QueryCatalogState {
    pub fn phase(&self) -> Phase {
        self.operation.phase()
    }
    pub fn problem(&self) -> Option<&QueryCatalogProblem> {
        self.operation.problem()
    }
    pub fn data(&self) -> Option<&CatalogOptions> {
        self.operation.data()
    }
}

pub type QueryCatalogStore = Store<QueryCatalogState>;

impl Default for QueryCatalogState {
    fn default() -> Self {
        Self {
            operation: CatalogOperation::new(),
            invalidation_generation: 0,
            covered_generation: 0,
        }
    }
}

pub fn init(cx: &mut App) {
    QueryCatalogStore::install_global(cx, QueryCatalogState::default());
}

pub fn store(cx: &impl AppContext) -> QueryCatalogStore {
    QueryCatalogStore::global(cx)
}

pub fn phase(cx: &impl AppContext) -> Phase {
    store(cx).read(cx, |state| state.operation.phase())
}

pub fn data(cx: &impl AppContext) -> Option<CatalogOptions> {
    store(cx).read(cx, |state| state.operation.data().cloned())
}

pub fn problem(cx: &impl AppContext) -> Option<QueryCatalogProblem> {
    store(cx).read(cx, |state| state.operation.problem().cloned())
}

pub fn invalidate(cx: &mut App) {
    store(cx).update(cx, |state| {
        state.invalidation_generation = state.invalidation_generation.saturating_add(1);
    });
    request_follow_up(cx);
}

pub fn request_load(cx: &mut App) {
    let Ok(pool) = super::database::ready_pool(cx) else {
        return;
    };
    let app = cx.to_async();
    let _ = store(cx).update_if(cx, |state| {
        let target_generation = state.invalidation_generation;
        let started = state.operation.start(|run| {
            app.spawn(async move |cx| {
                let result = cx
                    .background_spawn(async move {
                        let conn = pool
                            .get()
                            .map_err(|error| QueryCatalogProblem(error.to_string()))?;
                        CatalogOptions::load(&conn)
                            .map_err(|error| QueryCatalogProblem(error.to_string()))
                    })
                    .await;
                let succeeded = result.is_ok();
                cx.update(|cx| {
                    let should_follow_up = store(cx).update_if(cx, |state| {
                        if state.operation.complete(run, result).is_stale() {
                            return StoreChange::Unchanged(false);
                        }
                        if succeeded {
                            state.covered_generation = target_generation;
                        }
                        StoreChange::Changed(succeeded)
                    });
                    if should_follow_up.into_result() {
                        request_follow_up(cx);
                    }
                });
            })
        });
        match started {
            Some(_) => StoreChange::Changed(()),
            None => StoreChange::Unchanged(()),
        }
    });
}

fn request_follow_up(cx: &mut App) {
    let should_refresh = store(cx).read(cx, |state| {
        super::database::is_ready(cx)
            && !state.operation.is_running()
            && allows_automatic_follow_up(state.operation.phase())
            && state.covered_generation < state.invalidation_generation
    });
    if should_refresh {
        request_load(cx);
    }
}

fn allows_automatic_follow_up(phase: Phase) -> bool {
    matches!(phase, Phase::Idle | Phase::Ready)
}
