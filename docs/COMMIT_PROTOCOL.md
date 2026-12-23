# Imee Stable Commit Contract v2

Status: active. This contract separates producing final text from applying it
to a document. It is a process boundary, not an API of one UI toolkit.

## 1. Roles and ownership

Text producers include resident dictation, AI rewrite/translation/reply and
future input sources. A producer owns only final Unicode text plus an edit
intent. Interim dictation text and model reasoning stay in the producer's own
overlay and are never submitted.

The commit router binds the request to a target lease, selects exactly one
registered sink and returns the sink's observable result. It never broadcasts,
parses model output or chooses behavior by application name.

A sink owns the editable document. Two kinds are peers:

- **Application-native sink**: an Imee UI surface edits its own text model and
  caret on its UI thread. The reusable transport is
  `imee_core::native_sink::NativeTextSinkHost`; the AI panel's context and
  instruction fields are the first users, not a special case.
- **TSF document port**: `imee-tsf/src/commit_sink.rs` is a frozen, minimal
  in-process primitive using only `imee_core::tsf_port`. It reports whether a
  focused document exists, applies one already-addressed plain-text edit, and
  echoes the real edit-session result with an opaque ticket. The DLL does not
  link the evolving router, lease policy, JSON protocol, model/AI behavior or
  retry logic. Those live in out-of-process producers such as voice worker and
  AI host.

Rime's own composition commits are the input method editing the focused
document it is attached to. They are not producer submissions and keep their
direct TSF edit-session path.

## 2. Producers and intent

Producers call `imee_core::text_commit::commit_text(text, intent)`.
`commit_final_text` is the insert-at-caret convenience used by dictation.

- `Insert`: insert at the caret, replacing an active selection as ordinary
  typing would. The native sink updates its UI text cursor after the inserted
  text (Rune `TextEdit` in the current settings/AI UI). TSF uses its selection
  insertion.
- `ReplaceSelection`: replace an existing selection. AI rewrite producers must
  verify the original target and selection before submitting. A native sink
  rejects this intent when no selection exists.

Text is bounded to 1 MiB of UTF-8. Empty text is never submitted. Character
indices in native UI sinks are Unicode scalar indices, converted to UTF-8 byte
boundaries only at the mutation point.

## 3. Target lease and selection

`TargetLease` captures the foreground top-level window, owning process and
input thread. Streaming producers such as dictation capture it when the
utterance starts and pass it to `commit_text_with_lease` at finalization.
One-shot producers capture it when applying a verified result.

Before any delivery the lease must still exist, be visible and be the
foreground window with the same thread/process. If not, the outcome is
`TargetChanged` and no sink is contacted. A late or cancelled result therefore
cannot land in a newly focused application.

The router enumerates top-level registered sinks for the lease's process and
queries each endpoint's capabilities. A candidate is eligible only when its
reported owner UI thread equals the lease's input thread. Application-native
sinks take precedence for that exact thread, then TSF sinks. Exactly one sink
receives the offer; there is no broadcast and no duplicate-write counting.

## 4. Wire protocols

### Application-native sinks: evolving router protocol v2

Application-native sinks use bounded JSON envelopes over `WM_COPYDATA`, with
`dwData = 0x494D4332` ("IMC2") and at most 2 MiB per envelope. Every message
contains `version: 2` and a tagged `kind`.

- `query`: asks an endpoint for capabilities. The result packs the owner UI
  thread id in the high 32 bits and capability bits in the low 32 bits. Zero or
  an unrecognized response means the endpoint does not implement v2.
- `offer`: carries a process-unique request id, target window, target pid,
  intent, final text and an optional acknowledgement window. It is addressed
  to one sink.
Capability bits are `REGISTERED`, `INSERT`, `REPLACE_SELECTION`,
`DEFERRED_ACK`, `APPLICATION` and `TSF`. `REGISTERED` is always present while
the endpoint lives, even with no focused editable field. This lets the router
distinguish "owned by Imee but not focused" from "no native sink" and prevents
fallback synthetic typing into an Imee-owned window. Insert/replace
capabilities are advertised only while a real editable field or focused TSF
document is available.

The application endpoint class is `ImeeNativeTextSink.v2`. The renderer event
window is not a commit endpoint.

### TSF document port: frozen fixed binary ABI v1

TSF exposes only `ImeeTsfDocumentPort.v1`, magic `IMD1`, over the same bounded
`WM_COPYDATA` transport. Its three operations are fixed little-endian binary
records with no serialization framework or router dependency:

- `probe` returns owner UI thread plus port capability bits: registered,
  insert, replace-selection and deferred-completion. Capabilities beyond
  registered appear only while a real TSF document has focus.
- `apply` carries an opaque ticket, already-selected target HWND/PID, insert or
  replace intent, producer completion HWND and UTF-8 text. The TSF port checks
  only native truth (focused context, foreground target, valid request), then
  invokes the actual TSF edit session.
- `complete` is a ten-byte one-way record carrying only the ticket and terminal
  `applied` or `rejected` result. It is posted after the real edit session
  knows its outcome; inline completion can return that result immediately.

The port has no routing table, retry, timeout, lease, UI/model or business
policy. Future producer/router upgrades must not require changing this ABI.

## 5. Acknowledgement and outcomes

`Applied` means the document owner completed the edit:

- A native sink's transport thread forwards the offer to its UI thread and
  waits. The UI thread validates the foreground window, its focused field and
  the intent, mutates the actual text buffer and caret, then replies. Only that
  reply becomes `Applied`.
- A TSF port accepts only when active with a focused context and foreground
  match. Its edit session reports the real `InsertTextAtSelection` result. An
  inline completion maps to `Applied` directly; otherwise the port returns
  pending and `DoEditSession` posts the fixed completion record to the
  out-of-process producer. The router waits only for its own opaque ticket.

`CommitOutcome` distinguishes:

- `Applied(Application | Tsf)`: confirmed by the document owner.
- `Unconfirmed(target)`: delivered or still pending, but no terminal receipt
  arrived before the bounded wait. This is not success.
- `Rejected { target, status }`: no focus, changed target, unsupported intent,
  busy, stale or rejected edit.
- `TargetChanged`: the captured lease is no longer current; nothing was sent.
- `CompatibilityTyped`: no v2 native sink matched and the target is not an
  Imee process, so Unicode `SendInput` was attempted. This is an explicitly
  unconfirmed best-effort gesture, never reported as native success.
- `NoTarget`: no deliverable target, including any Imee-owned process without a
  focused native sink.

`CommitOutcome::success()` is true only for `Applied`. UI status and dictation
overlay derive their wording from this result, never from recognition or model
completion.

## 6. Lifecycle and concurrency

- A native sink registers on its UI thread and advertises the currently
  focused local field. Losing focus withdraws insert/replace capabilities.
  Hiding or entering result/preview mode withdraws them and pending requests
  receive `NotFocused`.
- A TSF document port exists only for an activated text service and is destroyed
  on deactivation. Its window procedure never borrows `Inner` across a COM
  callback; the asynchronous edit session owns only cloned context and reply
  data.
- Native transport threads block only on their own UI thread's bounded reply;
  UI callbacks never re-enter transport waits. TSF completion uses a
  separate pumping window in the producer process.
- Request ids are process-unique. Deferred completions with another ticket
  are ignored. A TSF edit callback executes at most once and a native field is
  edited only after foreground/thread/focus validation in its owning update.
- Transport failures, timeouts and malformed or wrong-version envelopes never
  become success. Payload and text limits are enforced before allocation or
  delivery.

## 7. Conformance

Regression tests must cover envelope round-trip and limits, every outcome's
success classification, native query/offer/UI acknowledgement, deferred ack
correlation, Unicode-safe insertion at the real caret and selection
replacement, rejection without mutation, and lease expiry after foreground
changes. Real-process tests additionally verify Chromium TSF insertion through
the actual edit session and application-native insertion into the AI panel
without typing, including per-field routing and mid-text caret placement.

Logs record only metadata: character counts, intent, request id, status and
target kind. Final text, prompts, images, API keys and model responses are
never written by the commit layer.
