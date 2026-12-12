/// Delivers an owned message to an owner-defined state machine.
///
/// A runtime implements it for a mutable reference, replaces its current
/// variant in place and returns what the owner needs to act on.
///
/// ```compile_fail
/// use gpui_operation::Transition;
///
/// struct Idle;
/// struct Cancel;
///
/// // `Idle` does not implement `Transition<Cancel>`, so this will not compile.
/// let idle = Idle;
/// let _ = idle.transition(Cancel);
/// ```
pub trait Transition<Message> {
    /// The concrete type that results from this transition.
    type Output;

    /// Deliver `message` to this receiver.
    fn transition(self, message: Message) -> Self::Output;
}
