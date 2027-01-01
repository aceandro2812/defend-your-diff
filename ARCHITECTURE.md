# Defend Your Diff technical architecture

Status: proposed. See the [technical specification](SPEC.md) for scope and acceptance criteria.

The [initial prototype](README.md) uses dependency-free Node.js for Git and review orchestration. The Windows desktop preview adds a Rust/egui repository manager and an on-demand review window. The engine owns grading and push results and opens the native review window over a private JSON Lines pipe. The package bundles the engine runtime and TinyASR assets. The capture stream and English transcription run inside the review process and release their resources when it exits.

Antigravity is available as an opt-in experimental reviewer. Its current invocation uses sandboxed plan mode in a temporary working directory and reads a bounded review payload from a temporary file. This differs from the target stdin-only, restricted adapter contract. Use synthetic samples until its effective tool access and retention behavior are validated.

## Implementation choices

Use a Rust CLI called `dyd`, with a system Git dependency, a synchronous review coordinator, and a dedicated worker for speech recognition. Use Clap for command parsing and Serde for versioned JSON. Prototype microphone capture with CPAL and resampling with Rubato. Pin dependency versions after the integration spike. Deliver a Windows x64 build first for the demo. Add independently verified macOS and Linux builds as a release milestone.

Use a deterministic fake grader for automated integration fixtures and the installed Codex CLI for the first live adapter. The default backend type is an installed coding agent. A direct HTTPS API is available by explicit configuration when implemented. Run the Rust TinyASR build spike against a pinned revision before choosing native Rust calls or the documented C ABI for the packaged integration. Keep the capture and recognition interfaces independent.

```mermaid
flowchart LR
    Git[Git pre-push] --> CLI[dyd CLI]
    Agent[Agent pre-push hook] --> CLI
    Terminal[Developer terminal] --> CLI
    CLI --> Review[Review coordinator]
    Review --> GitReader[Git snapshot reader]
    Review --> State[Local review store]
    Review --> Grade[Question and grading adapter]
    Grade --> Headless[Configured headless coding agent]
    Grade --> API[Optional direct API]
    Review --> Input[Terminal answer input]
    Input --> ASR[TinyASR worker]
    Input --> Mic[Microphone]
```

Start with one crate. Organize modules around commands, Git, review orchestration, question and grading adapters, terminal input, speech, and storage. Keep provider and speech code behind interfaces that can be replaced by deterministic test fixtures. Ship a separate thin harness package with its own manifest and instructions once the CLI contract stabilizes.

## Git adapter and snapshot resolution

The hook receives the remote name and URL as process arguments and one local/remote ref update per stdin line. The shim forwards both arguments and stdin unmodified. Diagnostic output never prints remote URLs because they can contain credentials. Use structured process arguments and fixed Git subcommands. Disable external diff and text conversion and read immutable Git objects. Hook stdin is reserved for Git input. Acquire the controlling terminal separately for prompts and detect headless execution explicitly. Verify Windows console input and skip interactivity for harness-launched pushes via an explicit noninteractive environment setting. [Git hook contract](https://git-scm.com/docs/githooks#_pre_push)

| Push case | Snapshot |
| --- | --- |
| Existing branch | Tree of the advertised remote commit to tree of the outgoing local commit. A non-fast-forward update uses the same endpoint comparison and is labelled as such. |
| New branch | Merge base between the outgoing commit and the configured base branch tip available locally. Resolve the base branch from explicit config or the remote's local default-branch tracking reference. Show the ref and resolved commit. If there is no trustworthy base, return unavailable. |
| Remote object absent locally | Return unavailable and tell the developer which history to fetch. No implicit fetch inside the hook. |
| Equal tree or excluded branch content | Skip with a reason and coverage counts. |
| Tags and deletions | Report as excluded. Resolve neither as an outgoing branch snapshot. |
| Multiple outgoing branches | Return unavailable with guidance to push individually. |

Review the net tree change. Intermediate commits that cancel out leave no questions under this scope. For an existing remote, the advertised old commit takes precedence over remote-tracking refs. For a new branch, bind the chosen base to the receipt so a changed local base invalidates it. Read the repository's object format for zero-OID handling. Parse machine-readable, NUL-delimited path metadata and assign opaque excerpt IDs. Include the before and after location for deleted or renamed lines. Bound Git output and file reads. If collection cannot complete within its cap, report incomplete coverage or return unavailable when it cannot safely construct the sample.

### Hook installation

Resolve the active hooks directory through Git, including `core.hooksPath` and linked worktrees. Install a thin, version-marked shim through an atomic write and diagnose executable permissions on the target platform. Use a stable CLI path with OS-appropriate quoting. Reinstall is idempotent. If an unrelated pre-push hook exists, preserve it and report the conflict with manual composition instructions. A shared hook directory outside the repository requires an explicitly chosen installation location. Uninstall only removes the owned shim and detects modifications before changing it. These rules keep the first release independent of any particular hook manager.

## Review domain and lifecycle

| Record | Fields |
| --- | --- |
| Snapshot | Repository identity, snapshot kind, head OID, base OID, actual or expected remote old OID, destination ref, remote identity, coverage and selected excerpt IDs |
| Question | ID, prompt, excerpt IDs and line span, rubric items with evidence references, required item IDs |
| Attempt | Question ID, input mode, verdict per rubric item, bounded feedback and retry count. Confirmed answer remains transient. |
| Review | Schema version, random ID, snapshot fingerprint, provider/model identity, review-policy version, questions, state, expiry |
| Receipt | Review ID, snapshot fingerprint and terminal pass state. Issued only from a completed interactive push-bound review. |

The snapshot fingerprint binds the resolved context, eligibility settings, grader identity, and policy version using canonical serialization. Persist normalized remote identity without credentials. Store repository-local state under Git's common directory and include the relevant ref and checkout context in receipt matching. A receipt can be reused briefly for an identical retry after transport failure. Set a ten-minute receipt TTL independently of the 24-hour review TTL.

```text
planned -> awaiting_human -> in_progress -> passed | failed | cancelled | unavailable
awaiting_human / in_progress / passed -> stale or expired when validated
```

Write complete review records atomically and use a per-review lock during interactive answering. Use bounded lock waits and return “already in progress” rather than starting another question session. Test crash recovery and parallel pushes. A matching receipt authorizes the local comprehension step only. Git and the remote still determine whether the push succeeds. Anyone who can modify local state or bypass the hook can bypass this check.

## Question and grading pipeline

1. Collect normalized text excerpts and context within the size budget. Rank with stable rules and tie-breaking. Assign evidence IDs and calculate coverage before the model call.
2. Ask the provider for typed question output with evidence references and discrete rubric items. Parse the response and check question count, size, unique IDs, valid locations, and presence of required items. Retry invalid output once within the deadline.
3. Present one question at a time. Send the question, supporting evidence, rubric, and confirmed answer to the grader. Treat code, comments, transcripts, and provider responses as untrusted data. Delimit inputs and apply the adapter isolation requirements below.
4. Require an assessment for each required item with one of `met`, `missing`, `contradicted`, or `uncertain`. Derive the overall verdict in the coordinator. A question passes when all its required items are met. Uncertainty gives the developer a retry and becomes a failed check if unresolved. Provider errors map to unavailable, independently of a failed answer.
5. Default to a 15-second deadline for each provider request and a 120-second system processing budget for one session, excluding human response time. Recoverable provider errors may be retried once within both budgets. Current defaults are tunable after measurement.

### Headless adapter contract

- Implement `generate(excerpts, schema)` and `grade(question, rubric, evidence, answer, schema)` over structured requests. Return parsed output or a typed error. The coordinator owns question validation, verdict rules, feedback, and receipts.
- `dyd doctor` discovers known binaries and reports compatible versions and capabilities. The developer selects the backend once. Use an explicitly configured executable path or a resolved path from user setup. Keep adapter selection, approved executable paths, and API credentials in user-controlled config. Repository data supplies review scope.
- Spawn the agent directly with structured arguments and a separate stdin pipe. Use an isolated working directory outside the reviewed repository. Send only the selected excerpts and answer payload, use documented noninteractive and ephemeral settings, and reuse supported CLI authentication. Bound runtime, stdout and stderr. Terminate the child process tree on cancellation. Parse the final structured result and handle missing binaries, authentication failures, rate limits, and incompatible output as unavailable.
- Use an adapter-specific restricted profile that excludes project instructions, review hooks, MCP servers, workspace access and mutation tools. Verify effective isolation against supported CLI versions and platforms before enabling an adapter. Read-only mode alone is insufficient because a tool can still read unrelated files. An installed binary whose permissions or output cannot be constrained is an unsupported backend.
- Codex is the first adapter to validate. Its documented `codex exec` interface supports noninteractive execution, saved authentication, ephemeral sessions, and schema-constrained output. Validate the exact isolation profile and auth behavior in the spike. Copilot, Antigravity, Grok, Claude Code, and OpenCode are candidates subject to equivalent versioned capabilities. Each adapter owns its invocation and parser. [Codex noninteractive reference](https://learn.chatgpt.com/docs/non-interactive-mode)
- A direct API follows the same request and response contract. Require explicit selection and destination consent, use environment or OS-stored credentials, and enforce request limits and timeouts. Agent errors surface through the configured warn/block policy without switching backends.

An installed agent can use a hosted model. Show the backend and its data path in setup, and keep raw microphone audio inside the TinyASR process path. Bound diagnostics to counts, timings, and reason codes.

## TinyASR data path

1. Check the selected microphone and local assets. Acquire models through an explicit setup command. Pin model identity and integrity metadata, cache in a user-local data directory, and verify redistribution terms before packaging assets.
2. Start recording only on explicit developer input. Bound each recording to 30 seconds by default. Normalize device samples to mono 16 kHz float PCM and pass them to a background worker. For the first demo, use final transcription after Stop. Streaming preview can follow if measured latency warrants it.
3. Load the model once per interactive process, preserve it across questions, and release it on exit. Clear PCM buffers after recognition or cancellation. Handle missing assets, silence, timeout, and unavailable devices with actionable feedback and typed input.
4. Put the recognized text in an editable confirmation step. Test acronyms, code identifiers, negation, and technical vocabulary across speakers. Tie grading to the confirmed answer. Use English as the first demo model and add verified language profiles independently. [TinyASR integration reference](https://github.com/dkaraush/tinyasr/blob/main/INTEGRATION.md)

## Harness plugin boundary

The stable integration surface is the CLI and versioned JSON. The Codex package contributes a pre-tool hook for supported simple push invocations and a skill for handoff instructions and an explicit push preparation command. The hook calls `prepare-push` and returns an explicit denial with the human handoff command while review is pending. It allows a retry with a matching receipt. Use a bounded hook budget. If generation exceeds it, save or reuse the pending plan and defer generation to the interactive answer command. Keep Git as the decision point for pushes that reach it, including invocations the agent adapter cannot recognize. Confirm manifest packaging and hook behavior against the supported Codex version before advertising compatibility. [Codex hook reference](https://learn.chatgpt.com/docs/hooks)

| Entry point | Who starts the review | How the push proceeds |
| --- | --- | --- |
| Manual terminal push | Git hook uses the advertised ref update and starts the configured headless agent when needed. | Developer answers in the terminal. Git returns the verdict for that push. |
| Supported agent push | Agent hook prepares against the destination and prompts a human handoff. | Developer completes the review. The retried agent hook and Git hook reuse the receipt after matching the current update. |
| Headless push that reaches Git without a receipt | Git reports the pending human step and a retry command. | Block mode requires a matching receipt. Warn mode reports the outcome and allows according to configured policy. |

Prevent grader recursion by launching workers outside the repository under the restricted profile with review hooks disabled. Mark worker invocations so a nested review request returns unavailable and cannot mint a receipt. Key pending push reviews by snapshot fingerprint so a repeated hook call can reuse the plan.

```json
{
  "schema_version": 1,
  "review_id": "example-review-id",
  "state": "awaiting_human",
  "reason_code": "HUMAN_REVIEW_REQUIRED",
  "scope": "push",
  "coverage": {"reviewed_files": 2, "eligible_files": 3, "sampled": true},
  "next_action": {"argv": ["dyd", "review", "answer", "example-review-id"]}
}
```

Machine-readable responses go to stdout and diagnostics go to stderr. Agent-visible status contains scope, coverage, state, and the next action. The interactive UI owns question display, answer collection, and detailed feedback. The agent can relay a request and poll on demand. A headless invocation cannot generate a human verdict through the supported API.

`prepare-push` resolves an explicit local source commit, configured remote, and full destination branch ref. It queries the current remote ref using Git and distinguishes an absent branch from a transport error. It then creates a push-bound plan. The hook rechecks the actual remote advertisement, updates, and current policy against the receipt before using it. A preview review with only a base and head never satisfies the hook.

## Delivery checkpoints

1. **Git and typed walkthrough.** Ship snapshot extraction, shim installation, terminal and headless routing, and deterministic pass/fail against local bare remotes. Confirm the Windows console path.
2. **Live grading.** Validate the installed Codex headless invocation, isolation and authentication. Add evidence validation, verdicts, retry, and sampling. Demonstrate manual Git pushes starting the agent on demand.
3. **TinyASR voice.** Verify pinned native build, assets, microphone permissions, transcript correction, and typed recovery. Record the end-to-end demo after verifying timing.
4. **Dual-hook integration.** Ship versioned JSON, receipts, the agent pre-tool hook and handoff skill. Validate a real Codex session including amend and remote movement. Package the plugin after exercising installation and update. Add other tested CLI adapters and the optional direct API against the same contract.
5. **Pilot and launch.** Collect question quality, completion time, and false block data with developer consent. Use the results to tune warn/block defaults and update the launch copy.
