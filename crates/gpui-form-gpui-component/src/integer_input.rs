mod error;
mod parse;
mod policy;

use std::{fmt::Display, ops::Deref, str::FromStr};

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EntityId, EventEmitter, FocusHandle,
    Focusable, IntoElement, Refineable, SharedString, StyleRefinement, Styled, Subscription, View,
    Window,
};
use gpui_component::input::{
    InputEditsEvent, InputEvent, InputState, NumberInput, NumberInputEvent, StepAction,
};
use gpui_component::{Disableable, Sizable, Size};
use gpui_form::{
    ControlProjection, ControlWriter, DynamicPath, Form, FormSchema, IntoTotalPath,
    ValidationMessage,
};

use crate::{FormIntegerInputBuildError, IntegerInputPolicyError};

pub use error::IntegerInputError;
pub use policy::IntegerInputPolicy;

mod sealed {
    pub trait Sealed {}
}

pub trait IntegerValue: sealed::Sealed + Copy + Eq + Ord + Display + FromStr + 'static {
    const ZERO: Self;
    const ONE: Self;

    fn checked_add(self, rhs: Self) -> Option<Self>;
    fn checked_sub(self, rhs: Self) -> Option<Self>;
}

macro_rules! integer_value {
    ($($type:ty),* $(,)?) => {$ (
        impl sealed::Sealed for $type {}
        impl IntegerValue for $type {
            const ZERO: Self = 0;
            const ONE: Self = 1;
            fn checked_add(self, rhs: Self) -> Option<Self> { <$type>::checked_add(self, rhs) }
            fn checked_sub(self, rhs: Self) -> Option<Self> { <$type>::checked_sub(self, rhs) }
        }
    )*};
}

integer_value!(
    i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IntegerInputEvent<N> {
    Change(Result<N, IntegerInputError<N>>),
    Blur,
}

struct IntegerInputEdit<N> {
    text: String,
    result: Result<N, IntegerInputError<N>>,
}

pub struct IntegerInputState<N>
where
    N: IntegerValue,
{
    editor_subscriptions: Vec<Subscription>,
    editor: Entity<InputState>,
    value: N,
    policy: IntegerInputPolicy<N>,
}

impl<N> IntegerInputState<N>
where
    N: IntegerValue,
{
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| InputState::new(window, cx));
        editor.update(cx, |editor, cx| editor.set_step(None, window, cx));

        let edits_subscription = cx.subscribe_in(
            &editor,
            window,
            |this, _, event: &InputEditsEvent, _, cx| {
                for (_, text) in event.edits() {
                    this.emit_edit(text.to_string(), cx);
                }
            },
        );
        let input_subscription =
            cx.subscribe_in(&editor, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Blur) {
                    cx.emit(IntegerInputEvent::<N>::Blur);
                }
            });

        let step_subscription = cx.subscribe_in(
            &editor,
            window,
            |_, _, event: &NumberInputEvent, window, cx| {
                let NumberInputEvent::Step(action) = *event;
                cx.defer_in(window, move |state, window, cx| {
                    // Page Up/Down can emit several steps before any write takes effect.
                    let next = match action {
                        StepAction::Increment => state.value.checked_add(state.policy.step),
                        StepAction::Decrement => state.value.checked_sub(state.policy.step),
                    };
                    if let Some(next) = next.filter(|value| state.policy.contains(*value)) {
                        state.set_value(next, window, cx);
                        state.emit_edit(next.to_string(), cx);
                    }
                });
            },
        );

        Self {
            editor_subscriptions: vec![edits_subscription, input_subscription, step_subscription],
            editor,
            value: N::ZERO,
            policy: IntegerInputPolicy::new(),
        }
    }

    fn emit_edit(&mut self, text: String, cx: &mut Context<Self>) {
        let result = parse::parse_integer(&text, self.policy);
        if let Ok(value) = result {
            self.value = value;
        }
        // Keep the source text paired with its parse result for Form admission.
        cx.emit(IntegerInputEdit { text, result });
        cx.emit(IntegerInputEvent::Change(result));
    }

    pub fn min(mut self, min: N) -> Self {
        self.policy = self.policy.min(min);
        self
    }
    pub fn max(mut self, max: N) -> Self {
        self.policy = self.policy.max(max);
        self
    }
    pub fn step(mut self, step: N) -> Self {
        self.policy = self.policy.step(step);
        self
    }
    pub fn value(&self) -> N {
        self.value
    }
    pub fn policy(&self) -> IntegerInputPolicy<N> {
        self.policy
    }
    pub fn editor(&self) -> &Entity<InputState> {
        &self.editor
    }

    pub fn set_policy(
        &mut self,
        policy: IntegerInputPolicy<N>,
    ) -> Result<(), IntegerInputPolicyError> {
        policy.validate()?;
        self.policy = policy;
        Ok(())
    }

    pub fn set_value(&mut self, value: N, window: &mut Window, cx: &mut Context<Self>) {
        self.value = value;
        self.editor.update(cx, |editor, cx| {
            editor.set_value(value.to_string(), window, cx)
        });
    }

    pub fn validate_policy(&self) -> Result<(), IntegerInputPolicyError> {
        self.policy.validate().map(|_| ())
    }
}

impl<N> EventEmitter<IntegerInputEdit<N>> for IntegerInputState<N> where N: IntegerValue {}

impl<N> EventEmitter<IntegerInputEvent<N>> for IntegerInputState<N> where N: IntegerValue {}

impl<N> Drop for IntegerInputState<N>
where
    N: IntegerValue,
{
    fn drop(&mut self) {
        self.editor_subscriptions.clear();
    }
}

impl<N> Focusable for IntegerInputState<N>
where
    N: IntegerValue,
{
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.focus_handle(cx)
    }
}

pub struct FormIntegerInput<N>
where
    N: IntegerValue,
{
    #[allow(dead_code)]
    subscriptions: Vec<Subscription>,
    editor: crate::editor::EditorAccess,
    state: Entity<IntegerInputState<N>>,
}

impl<N> FormIntegerInput<N>
where
    N: IntegerValue,
{
    /// Explicitly discard this source editor's accepted draft and queued input.
    pub fn discard_draft(
        &self,
        cx: &mut gpui::App,
    ) -> Result<gpui_form::LifecycleReport, gpui_form::LifecycleError> {
        self.editor.discard_draft(cx)
    }
    pub fn editor_status(
        &self,
        cx: &gpui::App,
    ) -> Result<gpui_form::EditorStatus, gpui_form::LifecycleError> {
        self.editor.editor_status(cx)
    }

    pub fn new<Root, Owner, Path, Build>(
        form: &Entity<Form<Root>>,
        path: Path,
        editor: impl Into<gpui_form::EditorKey>,
        build: Build,
        window: &mut Window,
        cx: &mut Context<Owner>,
    ) -> Result<Self, FormIntegerInputBuildError>
    where
        Root: FormSchema,
        Owner: 'static,
        Path: IntoTotalPath<Root, N>,
        Build: FnOnce(&mut Window, &mut Context<IntegerInputState<N>>) -> IntegerInputState<N>,
    {
        let path = path.into_total_path();
        let value = path.get(form, cx);
        let state = cx.new(|cx| build(window, cx));
        state.read(cx).validate_policy()?;
        state.update(cx, |state, cx| state.set_value(value, window, cx));
        let (binding, writer) = path.bind_control_in(
            form,
            &state,
            |state, projection, window, cx| match projection {
                ControlProjection::Value(value) => state.set_value(value, window, cx),
                ControlProjection::Retired => {}
            },
            window,
            cx,
        );

        let writer = writer.with_editor_key(editor, cx);
        if let Some(draft) = writer
            .draft_for::<IntegerInputState<N>, String>(cx)
            .map_err(FormIntegerInputBuildError::EditorType)?
        {
            state
                .read(cx)
                .editor()
                .clone()
                .update(cx, |input, cx| input.set_value(draft, window, cx));
        }
        let editor = crate::editor::EditorAccess::new(binding, &writer);
        let event_subscriptions = integer_event_subscriptions(&state, writer, window, cx);
        Ok(Self {
            subscriptions: event_subscriptions,
            editor,
            state,
        })
    }

    pub fn try_new<Root, Owner, Build>(
        form: &Entity<Form<Root>>,
        path: DynamicPath<Root, N>,
        editor: impl Into<gpui_form::EditorKey>,
        build: Build,
        window: &mut Window,
        cx: &mut Context<Owner>,
    ) -> Result<Self, FormIntegerInputBuildError>
    where
        Root: FormSchema,
        Owner: 'static,
        Build: FnOnce(&mut Window, &mut Context<IntegerInputState<N>>) -> IntegerInputState<N>,
    {
        let value = path.try_get(form, cx)?;
        let state = cx.new(|cx| build(window, cx));
        state.read(cx).validate_policy()?;
        state.update(cx, |state, cx| state.set_value(value, window, cx));
        let (binding, writer) = path.try_bind_control_in(
            form,
            &state,
            |state, projection, window, cx| match projection {
                ControlProjection::Value(value) => state.set_value(value, window, cx),
                ControlProjection::Retired => {}
            },
            window,
            cx,
        )?;

        let writer = writer.with_editor_key(editor, cx);
        if let Some(draft) = writer
            .draft_for::<IntegerInputState<N>, String>(cx)
            .map_err(FormIntegerInputBuildError::EditorType)?
        {
            state
                .read(cx)
                .editor()
                .clone()
                .update(cx, |input, cx| input.set_value(draft, window, cx));
        }
        let editor = crate::editor::EditorAccess::new(binding, &writer);
        let event_subscriptions = integer_event_subscriptions(&state, writer, window, cx);
        Ok(Self {
            subscriptions: event_subscriptions,
            editor,
            state,
        })
    }
}

impl<N> Deref for FormIntegerInput<N>
where
    N: IntegerValue,
{
    type Target = Entity<IntegerInputState<N>>;
    fn deref(&self) -> &Self::Target {
        &self.state
    }
}

fn integer_event_subscriptions<N, Root, Owner>(
    state: &Entity<IntegerInputState<N>>,
    writer: ControlWriter<Root, N>,
    window: &Window,
    cx: &mut Context<Owner>,
) -> Vec<Subscription>
where
    N: IntegerValue,
    Root: FormSchema,
    Owner: 'static,
{
    let edits_writer = writer.clone();
    let edits = cx.subscribe_in(
        state,
        window,
        move |_, _, event: &IntegerInputEdit<N>, window, cx| match event.result {
            Ok(value) => edits_writer.defer_set(value, window, cx),
            Err(error) => {
                let (code, message) = integer_issue(error);
                edits_writer.defer_draft_for::<IntegerInputState<N>, _, _>(
                    event.text.clone(),
                    code,
                    message,
                    window,
                    cx,
                );
            }
        },
    );
    let blur = cx.subscribe_in(
        state,
        window,
        move |_, _, event: &IntegerInputEvent<N>, window, cx| {
            if matches!(event, IntegerInputEvent::Blur) {
                writer.defer_blur(window, cx);
            }
        },
    );
    vec![edits, blur]
}

fn integer_issue<N: IntegerValue>(
    error: IntegerInputError<N>,
) -> (&'static str, ValidationMessage) {
    match error {
        IntegerInputError::Incomplete => (
            "integer_input_incomplete",
            ValidationMessage::key("gpui-form-error-integer-incomplete"),
        ),
        IntegerInputError::InvalidSyntax => (
            "integer_input_invalid",
            ValidationMessage::key("gpui-form-error-integer-invalid"),
        ),
        IntegerInputError::Overflow => (
            "integer_input_overflow",
            ValidationMessage::key("gpui-form-error-integer-overflow"),
        ),
        IntegerInputError::OutOfRange {
            min: Some(min),
            max: Some(max),
        } => (
            "integer_input_out_of_range",
            ValidationMessage::key("gpui-form-error-integer-range")
                .with_param("min", min.to_string())
                .with_param("max", max.to_string()),
        ),
        IntegerInputError::OutOfRange {
            min: Some(min),
            max: None,
        } => (
            "integer_input_out_of_range",
            ValidationMessage::key("gpui-form-error-integer-min")
                .with_param("min", min.to_string()),
        ),
        IntegerInputError::OutOfRange {
            min: None,
            max: Some(max),
        } => (
            "integer_input_out_of_range",
            ValidationMessage::key("gpui-form-error-integer-max")
                .with_param("max", max.to_string()),
        ),
        IntegerInputError::OutOfRange {
            min: None,
            max: None,
        } => (
            "integer_input_out_of_range",
            ValidationMessage::key("gpui-form-error-integer-range"),
        ),
    }
}

#[derive(IntoElement)]
pub struct IntegerInput<N>
where
    N: IntegerValue,
{
    state: Entity<IntegerInputState<N>>,
    placeholder: SharedString,
    prefix: Option<AnyElement>,
    suffix: Option<AnyElement>,
    appearance: bool,
    size: Size,
    disabled: bool,
    style: StyleRefinement,
}

impl<N> IntegerInput<N>
where
    N: IntegerValue,
{
    pub fn new(state: &Entity<IntegerInputState<N>>) -> Self {
        Self {
            state: state.clone(),
            placeholder: SharedString::default(),
            prefix: None,
            suffix: None,
            appearance: true,
            size: Size::default(),
            disabled: false,
            style: StyleRefinement::default(),
        }
    }
    pub fn placeholder(mut self, value: impl Into<SharedString>) -> Self {
        self.placeholder = value.into();
        self
    }
    pub fn prefix(mut self, value: impl IntoElement) -> Self {
        self.prefix = Some(value.into_any_element());
        self
    }
    pub fn suffix(mut self, value: impl IntoElement) -> Self {
        self.suffix = Some(value.into_any_element());
        self
    }
    pub fn appearance(mut self, value: bool) -> Self {
        self.appearance = value;
        self
    }
}

impl<N> Focusable for IntegerInput<N>
where
    N: IntegerValue,
{
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.focus_handle(cx)
    }
}
impl<N> Sizable for IntegerInput<N>
where
    N: IntegerValue,
{
    fn with_size(mut self, size: impl Into<Size>) -> Self {
        self.size = size.into();
        self
    }
}
impl<N> Disableable for IntegerInput<N>
where
    N: IntegerValue,
{
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}
impl<N> Styled for IntegerInput<N>
where
    N: IntegerValue,
{
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}
impl<N> View for IntegerInput<N>
where
    N: IntegerValue,
{
    fn entity_id(&self) -> Option<EntityId> {
        Some(self.state.entity_id())
    }

    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let editor = self.state.read(cx).editor().clone();
        let mut input = NumberInput::new(&editor)
            .placeholder(self.placeholder)
            .appearance(self.appearance)
            .with_size(self.size)
            .disabled(self.disabled);
        if let Some(prefix) = self.prefix {
            input = input.prefix(prefix);
        }
        if let Some(suffix) = self.suffix {
            input = input.suffix(suffix);
        }
        input.style().refine(&self.style);
        input
    }
}

#[cfg(test)]
mod tests {
    use super::{IntegerInputError, IntegerInputPolicy, parse::parse_integer};

    #[test]
    fn parses_exact_u64_values_above_two_pow_53() {
        let value = 9_007_199_254_740_993u64;
        assert_eq!(
            parse_integer(&value.to_string(), IntegerInputPolicy::new()),
            Ok(value)
        );
    }

    #[test]
    fn distinguishes_incomplete_overflow_and_range() {
        assert_eq!(
            parse_integer::<i32>("-", IntegerInputPolicy::new()),
            Err(IntegerInputError::Incomplete)
        );
        assert_eq!(
            parse_integer::<u8>("999", IntegerInputPolicy::new()),
            Err(IntegerInputError::Overflow)
        );
        assert!(matches!(
            parse_integer::<u32>("11", IntegerInputPolicy::new().max(10)),
            Err(IntegerInputError::OutOfRange { .. })
        ));
    }
}
