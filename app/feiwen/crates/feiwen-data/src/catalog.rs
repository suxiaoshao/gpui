use std::fmt;

use gpui_kit::{App, AppContext, Entity, Global, Task};
use gpui_operation::{Operation, Phase};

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

struct Catalog(Entity<QueryCatalogState>);
impl Global for Catalog {}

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
    let catalog = cx.new(|_| QueryCatalogState::default());
    cx.set_global(Catalog(catalog));
}

pub fn entity(cx: &impl AppContext) -> Entity<QueryCatalogState> {
    cx.read_global(|catalog: &Catalog, _| catalog.0.clone())
}

pub fn phase(cx: &impl AppContext) -> Phase {
    entity(cx).read_with(cx, |state, _| state.phase())
}

pub fn data(cx: &impl AppContext) -> Option<CatalogOptions> {
    entity(cx).read_with(cx, |state, _| state.data().cloned())
}

pub fn problem(cx: &impl AppContext) -> Option<QueryCatalogProblem> {
    entity(cx).read_with(cx, |state, _| state.problem().cloned())
}

pub fn invalidate(cx: &mut App) {
    entity(cx).update(cx, |state, cx| {
        state.invalidation_generation = state.invalidation_generation.saturating_add(1);
        cx.notify();
    });
    request_follow_up(cx);
}

pub fn request_load(cx: &mut App) {
    let Ok(pool) = super::database::ready_pool(cx) else {
        return;
    };
    entity(cx).update(cx, |state, cx| {
        let target_generation = state.invalidation_generation;
        let started = state.operation.start(|run| {
            cx.spawn(async move |owner, cx| {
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
                    let should_follow_up = owner
                        .update(cx, |state, cx| {
                            if state.operation.complete(run, result).is_stale() {
                                return false;
                            }
                            if succeeded {
                                state.covered_generation = target_generation;
                            }
                            cx.notify();
                            succeeded
                        })
                        .unwrap_or(false);
                    if should_follow_up {
                        request_follow_up(cx);
                    }
                });
            })
        });
        if started.is_some() {
            cx.notify();
        }
    });
}

fn request_follow_up(cx: &mut App) {
    let should_refresh = entity(cx).read_with(cx, |state, cx| {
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
