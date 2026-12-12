//! Observe GPUI entities with an initial delivery and optional change filtering.
//!
//! The observed entity owns the state. Use [`ObserveExt`] on the observing
//! owner's context and retain the returned subscription.

#![forbid(unsafe_code)]

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{Context, Entity, Subscription, Window};

/// Entity observations that first deliver the current value after registration.
///
/// The initial delivery is deferred until the observing owner is available.
/// Updates before that delivery may coalesce into the current value. Dropping
/// the subscription cancels pending and subsequent deliveries.
pub trait ObserveExt<Owner: 'static> {
    /// Delivers the source entity initially and whenever it notifies.
    fn observe_now<T: 'static>(
        &mut self,
        entity: &Entity<T>,
        on_change: impl FnMut(&mut Owner, &Entity<T>, &mut Context<Owner>) + 'static,
    ) -> Subscription;

    /// Delivers the source entity with the given window until that window closes.
    fn observe_now_in<T: 'static>(
        &mut self,
        entity: &Entity<T>,
        window: &mut Window,
        on_change: impl FnMut(&mut Owner, &Entity<T>, &mut Window, &mut Context<Owner>) + 'static,
    ) -> Subscription;

    /// Delivers an initial projection and later values that differ by `PartialEq`.
    fn observe_select<T: 'static, V: PartialEq + 'static>(
        &mut self,
        entity: &Entity<T>,
        select: impl Fn(&T) -> V + 'static,
        on_change: impl FnMut(&mut Owner, &V, &mut Context<Owner>) + 'static,
    ) -> Subscription;

    /// Delivers distinct projections with the given window until that window closes.
    fn observe_select_in<T: 'static, V: PartialEq + 'static>(
        &mut self,
        entity: &Entity<T>,
        window: &mut Window,
        select: impl Fn(&T) -> V + 'static,
        on_change: impl FnMut(&mut Owner, &V, &mut Window, &mut Context<Owner>) + 'static,
    ) -> Subscription;
}

struct Delivery<F> {
    started: Cell<bool>,
    callback: RefCell<F>,
}

impl<F> Delivery<F> {
    fn new(callback: F) -> Rc<Self> {
        Rc::new(Self {
            started: Cell::new(false),
            callback: RefCell::new(callback),
        })
    }
}

impl<Owner: 'static> ObserveExt<Owner> for Context<'_, Owner> {
    fn observe_now<T: 'static>(
        &mut self,
        entity: &Entity<T>,
        on_change: impl FnMut(&mut Owner, &Entity<T>, &mut Context<Owner>) + 'static,
    ) -> Subscription {
        let delivery = Delivery::new(on_change);
        let initial = Rc::downgrade(&delivery);
        let subscription = self.observe(entity, move |owner, entity, cx| {
            if delivery.started.get() {
                (delivery.callback.borrow_mut())(owner, &entity, cx);
            }
        });
        let source = entity.downgrade();
        let owner = self.weak_entity();
        self.defer(move |cx| {
            if let (Some(delivery), Some(entity)) = (initial.upgrade(), source.upgrade()) {
                let _ = owner.update(cx, |owner, cx| {
                    delivery.started.set(true);
                    (delivery.callback.borrow_mut())(owner, &entity, cx);
                });
            }
        });
        subscription
    }

    fn observe_now_in<T: 'static>(
        &mut self,
        entity: &Entity<T>,
        window: &mut Window,
        on_change: impl FnMut(&mut Owner, &Entity<T>, &mut Window, &mut Context<Owner>) + 'static,
    ) -> Subscription {
        let delivery = Delivery::new(on_change);
        let initial = Rc::downgrade(&delivery);
        let source = entity.downgrade();
        let owner = self.weak_entity();
        let observer = owner.clone();
        let subscription = window.observe(entity, self, move |entity, window, cx| {
            if delivery.started.get() {
                let _ = observer.update(cx, |owner, cx| {
                    (delivery.callback.borrow_mut())(owner, &entity, window, cx);
                });
            }
        });
        window.defer(self, move |window, cx| {
            if let (Some(delivery), Some(entity)) = (initial.upgrade(), source.upgrade()) {
                let _ = owner.update(cx, |owner, cx| {
                    delivery.started.set(true);
                    (delivery.callback.borrow_mut())(owner, &entity, window, cx);
                });
            }
        });

        let subscription = Rc::new(Cell::new(Some(subscription)));
        let on_close = subscription.clone();
        let window_id = window.window_handle().window_id();
        let close = self.on_window_closed(move |_, closed| {
            if closed == window_id {
                drop(on_close.take());
            }
        });
        Subscription::join(close, Subscription::new(move || drop(subscription.take())))
    }

    fn observe_select<T: 'static, V: PartialEq + 'static>(
        &mut self,
        entity: &Entity<T>,
        select: impl Fn(&T) -> V + 'static,
        mut on_change: impl FnMut(&mut Owner, &V, &mut Context<Owner>) + 'static,
    ) -> Subscription {
        let mut previous = None;
        self.observe_now(entity, move |owner, entity, cx| {
            let selected = select(entity.read(cx));
            if previous.as_ref() != Some(&selected) {
                on_change(owner, previous.insert(selected), cx);
            }
        })
    }

    fn observe_select_in<T: 'static, V: PartialEq + 'static>(
        &mut self,
        entity: &Entity<T>,
        window: &mut Window,
        select: impl Fn(&T) -> V + 'static,
        mut on_change: impl FnMut(&mut Owner, &V, &mut Window, &mut Context<Owner>) + 'static,
    ) -> Subscription {
        let mut previous = None;
        self.observe_now_in(entity, window, move |owner, entity, window, cx| {
            let selected = select(entity.read(cx));
            if previous.as_ref() != Some(&selected) {
                on_change(owner, previous.insert(selected), window, cx);
            }
        })
    }
}

#[cfg(test)]
mod tests;
