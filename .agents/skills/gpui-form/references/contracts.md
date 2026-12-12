# Form Internal Invariants

Public construction, paths and bindings are documented in the [guide](../../../../crates/gpui-form/docs/guide.md). These are the non-obvious constraints for changing their implementation.

## Identity and mutation

Descriptors contain schema/location data without retaining Form or native entities. Total paths remain valid for the session; item/case/optional paths carry runtime occurrence identity and can retire.

Occurrence IDs are never reused. Same-parent reorder preserves identity; reconstruction, removal/reinsertion, cross-parent move and whole-model replacement retire affected dynamic occurrences. Whole-model lifecycle changes preserve total paths and bindings. Read operations do not allocate topology identity.

Resolve and stage all recoverable work before mutating model/topology. A failed mutation changes nothing. A successful logical mutation advances revision once and emits at most one model event and notification. Equal model writes are no-ops; validation changes may still publish independently. Total set now returns Result so retiring unresolved dynamic drafts is a recoverable refusal. Use explicit discard_drafts before deliberate structural deletion.

## Bindings

A custom stateful adapter retains one non-clone `ControlBinding` and captures its typed writer in native event subscriptions. The binding owns Form observation, impact filtering, source suppression and retirement. Defer native-to-Form writes to avoid re-entering an active native entity update.

User input does not immediately project back to its source control. Programmatic changes reach affected controls; unrelated and validation-only changes do not call value setters. Coalesce queued projections to the latest value; retirement overrides queued values. Preserve total bindings across reset/rebase and retire dynamic bindings. Form owns unresolved typed display drafts under stable EditorKey plus path identity; unmount never deletes accepted drafts. Successful parsing clears only the source editor. Integer constructors require explicit keys; different editors need different keys. Mapping/display type mismatch must be rejected before restoration.

## Validation and saves

Validation resolves ordinary typed paths against one immutable model and topology snapshot. Check the session and occurrence before reading or attaching issues. A saved dynamic path can be used later only while its occurrence and session still match. Pending work is version-bound and cancelled before a new model revision is published; completed facts invalidate only at intersecting scopes. Pending validation blocks preparation.

Rules have stable owner IDs, explicit input dependencies and optional occurrence identity; result replacement is per owner across triggers, including empty results. Started rules recheck on dependency changes; drafts block dependent rules. Required and Garde have deterministic owners; synchronous replacement cannot clear async/control owners.

Native callbacks synchronously reserve shared edit tickets before defer. Pending tickets block prepare and their epoch invalidates old save versions even before model/draft admission; binding/window destruction settles tickets without deleting accepted drafts.

A prepared snapshot carries a session-bound version. Rebase a saved model only when that version is still current. Lifecycle/occurrence checks protect deferred writes; a revision advance alone must not reject consecutive valid user input.

Form owns revision advances and event publication. Commit model/topology, update validation, route bindings, then publish and drain native projection after releasing the Form borrow. Applications consume the public API and own persistence and notifications.

## Draft lifecycle, baseline and mapping

replace/reset/rebase require DraftPolicy and return Result. Preserve rejects pending admission or retirement of dynamic drafts atomically; Discard explicitly abandons covered drafts/tickets. Scalar writes retain unresolved drafts. rebase_preserving_edits stages one B/L/R merge plus remote baseline, preserving local conflicts and draft text. Direct child leaves merge recursively; opaque fields, Vec, Option and enum/case structures are conservative whole units by default. A declared field merge hook returns FieldMerge candidates within the same transaction and always retains the original remote baseline. Any intersecting unresolved draft skips that hook and preserves the entire local field and its identities; remote != baseline reports a field conflict. Without drafts, only a changed candidate retires that field's dynamic descendants. Hooks follow existing traversal boundaries and do not reconcile occurrence identities. Never infer external occurrence correspondence by index. Path baseline reads never allocate; unmatched current occurrences return None.

Model, baseline, topology and draft content changes advance one editing revision. Combined model/draft changes share one revision and notify; error-message-only changes do not advance it. ModelChanged requires an actual model change; DraftChanged and SessionChanged cover other session changes.

ControlMapping parses once with storage, baseline and the application context snapshot at native entry. Parsed explicitly replaces the whole value; Update carries a one-shot fallible transform over latest storage at admission. Capture owned intent and baseline/context fragments, never an old whole map as the update base. Each call reserves one ticket; validate lifetime/generation/path/ticket before executing it. Failed updates and structurally rejected candidates retain original display and a problem as the source editor draft, with no model/baseline/topology change or automatic retry. Cancelled/retired work never runs or creates orphan drafts. Successful equal candidates still clear only the source (PathKey, EditorKey) draft; model and draft changes share a revision. Changed composite candidates use existing retirement checks and refuse draft loss. Refresh only reprojects clean editors without pending admission, never reparses drafts or writes domain values. Exhaustive EditResult matches must explicitly handle Update. Applications own inheritance and persistence. Native controls retain IME/cursor/selection/focus ownership.

## Per-editor scope

Form::discard_editor_draft targets an exact typed path plus EditorKey, not a subtree. Accepted drafts, source issues and native tickets use that scope. Cancelled updates never run; peer drafts/tickets and new source input survive discard notifications. Route editor-only notifications to source controls without advancing lifecycle generations. Source issue replacement and reconnect also use path plus EditorKey, independently of control IDs. Draft removal or ticket cancellation advances once and shares DraftChanged with that revision; issue-only changes stay validation-only. No-op discard and all reads leave revision unchanged. Storage, baseline and topology stay unchanged.

Form::editor_status returns accepted unresolved state and only its current source ValidationIssues, even after unmount or mapping-context key loss. Pending native input is excluded, so has_draft=false is not proof that no input is queued. Query never reparses text or allocates path identity; do not build a parallel application invalid-state map. Keep private control IDs and generated editor identities internal. Mapped bindings/writers and stateful adapters forward editor_status/discard_draft. Raw ControlBinding takes the key explicitly; original discard_drafts retains subtree scope.
