# Imee Stable Commit Contract v1

Status: frozen. This is a contract between independently versioned processes,
not an internal API of any one release. Normative keywords MUST, MUST NOT and
SHOULD are used in their RFC 2119 sense.

## 1. Purpose and ownership

Text producers (resident voice, AI rewrite/translation/reply, and future input
sources) MUST submit through the single `imee_core::voice_service::commit_final_text`
entry. They MUST NOT call TSF COM directly, synthesize keyboard input, paste
through the clipboard, or require a new receiver to be added to TSF for each
feature. Model choice, prompts, streaming previews, provider credentials and
panel UI are outside this contract.

The native transport is the v1 receiver already shipped in Imee 0.5.0:
top-level class `ImeeRenderReceiver.v1`, `WM_COPYDATA`, `dwData = 0x494D4556`,
bounded UTF-16LE payload, and acknowledgement only after an active TSF session
commits. Its fields and semantics MUST remain compatible.

## 2. Submit and acknowledgement

1. The producer supplies final plain Unicode text and an intended edit policy
   (replace explicit selection or insert at caret). Draft/interim model tokens
   MUST remain in the service-owned overlay.
2. The commit layer first offers the text to native v1 receivers. Only a
   foreground active session may edit and return acknowledgement.
3. If no native receiver acknowledges, the service MAY use the explicitly
   labelled Compatibility Typed fallback: collapse a selection for insertion
   when requested, then `SendInput` Unicode key events to the foreground input
   target. It MUST NOT target an Imee-owned process and MUST NOT claim native
   TSF delivery. Elevated targets, games and custom controls may reject it.
4. `Native`, `CompatibilityTyped` and `NoTarget` are distinct observable
   outcomes. “Recognised” or “generated” MUST NOT be reported as committed.
5. Cancellation is final: a late async result MUST NOT be submitted. Callers
   MUST verify the target/selection before destructive replacement where the
   platform exposes selection. On mismatch they keep the result for retry or
   copy.

## 3. Versioning and compatibility

- Application and protocol versions are independent. Adding a model, action,
  shortcut, style or provider is not a protocol change.
- v1 payload magic, encoding, receiver class and ack semantics are frozen.
  Unknown optional fields are ignored; existing meaning is never redefined.
- A breaking operation or transport requires a new major version and new
  parallel capability negotiation. v1 consumers and producers remain shipped.
- The native TSF receiver MUST stay minimal and business-free. It never parses
  model output, calls a network/provider, or implements AI task logic.

## 4. Conformance and upgrade guarantees

Contract tests MUST keep exercising new producers against a retained baseline
v1 receiver fixture, plus malformed/oversized payload rejection, inactive
receiver rejection, duplicate/late result suppression and no-target reporting.
An upgrade test MUST keep a baseline receiver process alive, switch the
producer to a newer implementation, and confirm native commit without
restarting that process. Review of changes touching the frozen receiver is a
separate release gate. Compatibility Typed is a fallback, not permission to
bypass this gate.

Already-loaded pre-0.5 processes cannot receive the new native message. They
are handled by the labelled fallback; this limitation cannot be retroactively
removed from mapped code.
