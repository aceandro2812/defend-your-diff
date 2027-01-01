# Behavior-first reviews and requirement drift

Status: proposed after testing the Windows desktop preview. The [technical specification](SPEC.md) and [architecture](ARCHITECTURE.md) describe the existing review model and its release goals.

The preview implements behavior-first questions, committed Markdown requirement selection, and local drift reports. The packaged benchmark and broader UI pass remain later milestones.

## Desktop preview findings

Antigravity exercised the packaged application against disposable Git repositories and a local bare remote. It verified agent discovery, recursive folder discovery with dependency directories excluded, selective hook installation, preservation of an unmanaged hook, and a manual push opening the review window. In block mode, closing the window left the remote unchanged. An incorrect typed answer produced feedback and reopened the answer controls. The default microphone opened, recording stopped cleanly, and TinyASR handled silence.

The initial desktop test did not exercise spoken transcript editing, a completed desktop push, the installer, or warn mode in the desktop build. The existing headless tests cover warn mode and receipt reuse. Earlier smoke tests decoded synthetic audio and exercised the desktop confirmation protocol using a fixture.

In the follow-up test, the packaged app transcribed a live answer. TinyASR heard “implicitly” in place of “explicitly.” The developer corrected the transcript and the grader accepted the edited answer. A receipt was written and a retry advanced the bare remote, while output from the original push was unavailable. Long feedback clipped controls, and literal backticks appeared in text. The review body now scrolls, the action bar stays visible, and inline code uses monospace. The hook also prints a terminal message when it passes control back to Git. Track the brief blank startup frame for the broader UI pass.

## What the review should establish

Ask the developer to explain the expected user or system outcome, why the rule exists when that rationale is documented, and what should happen at a meaningful boundary. Grade the semantics of the answer. Accept a correct answer in ordinary language. A function name, implementation detail, or former behavior belongs in the rubric only when it changes the outcome under discussion.

| Current tendency | Behavior-first question | What a good answer demonstrates |
| --- | --- | --- |
| Ask what `Array.isArray(items)` does | What should the caller receive when there are no items? What if the caller supplies malformed input? | The outcome for both scenarios when the requirements distinguish them |
| Ask why a particular exception is thrown | Can the user retry after this operation fails? What has already been saved by that point? | Retryability and the expected state after failure |
| Ask for the before and after values | Should an explicitly empty port setting behave the same as an absent setting? | The expected default and configuration error behavior |

For a repo without a spec, ask what behavior the developer intends and ground each question in an outgoing change. Keep the grading rubric limited to what the evidence establishes. If the behavior is ambiguous, capture the developer's stated intent as a clarification and avoid requiring an inferred product decision. Keep one optional implementation follow-up for changes where the mechanism affects correctness, such as whether a write is rolled back.

## Requirement inputs and setup

- Add a **Requirements** section to the repo manager and review window. Let the developer choose a Markdown file or relevant heading for each repo. On the first review without a configured source, the window offers **Choose requirements** and **Continue without requirements**. Save the choice per repo. On subsequent reviews, display the selected source and let the developer change it before analysis.
- Start with repo-relative, tracked Markdown. Resolve the file from the committed outgoing tree, so the check sees the version that would ship. Verify that its path is within the repo and that it resolves to a regular Markdown blob. If the file is missing or uncommitted, explain how to commit it or continue without spec coverage according to policy. Folder-level defaults can suggest common filenames across repos. Each selected source still belongs to the repo being reviewed.
- Parse headings and explicit IDs such as `REQ-17` locally. Assign deterministic section IDs when requirements have no ID and display the heading and line range in the UI. Include only selected sections under an input limit, and show which sections and hunks were included. Show the preview before first use because configured reviewer CLIs can send requirements, code excerpts and answers to their provider.
- If the same push edits a materially relevant requirement, display the old and new wording with the implementation evidence. Mark it as a **requirement change**. In block mode, require the developer to acknowledge the changed requirement before issuing a receipt. Compare the implementation against the selected outgoing text and retain the prior wording as context.

## Analysis and decision flow

1. Collect the committed Git snapshot, selected requirement sections, and bounded implementation and test excerpts. Resolve evidence IDs and line spans locally. Start with the outgoing diff and relevant changed tests. If that evidence is insufficient, mark the conclusion as unresolved. A later version can include explicitly selected surrounding files.
2. Ask the reviewer to map relevant requirements to implementation evidence and propose a behavior-focused question for each primary scenario. Keep the current two-question interaction for the first version. Validate all returned requirement and evidence references and accept shorter coverage when there is only one meaningful scenario.
3. Grade the developer's answer against the intended outcome and relevant rules. Separately assess what the implementation shows. When requirement wording admits multiple interpretations, surface the ambiguity and ask for clarification.
4. Combine the assessments in the coordinator. Every material mismatch needs paired evidence. A code mismatch points to the requirement and changed behavior. An answer mismatch points to the requirement and a summary of the confirmed answer. If a model asserts drift without adequate support, show an evidence gap for review.
5. If the check finds a mismatch or ambiguity, generate the report before returning the hook verdict. Block mode stops on supported material drift, material answer mismatch after retry, or an unresolved required rule the developer cannot clarify. Warn mode shows the same findings and follows the configured permissive policy. Explicitly selecting **Continue without requirements** uses a behavior-only review, unless that repo requires a spec.

| Outcome | Example | Next action |
| --- | --- | --- |
| Implementation drift | Spec says an empty setting must fail, but the change falls back to 8080 | Fix the behavior or explicitly revise the requirement and review again |
| Answer mismatch | Implementation and spec reject malformed input, but the developer says it returns zero | Revisit the required rule, then answer again |
| Both disagree with the requirement | The implementation returns zero for malformed input and the developer describes that behavior correctly | Fix the requirement or implementation mismatch, then describe the intended outcome |
| Requirement ambiguity or insufficient evidence | The spec says to “handle invalid data” without defining the result, or the sampled hunks omit the deciding branch | Clarify the requirement, or include evidence that can resolve the question |

Question generation, answer scoring, and implementation drift are model-assisted. A passed check demonstrates coverage of the selected scenarios and excerpts. It does not establish full compliance with the specification.

## Markdown report and receipt

Generate Markdown from a typed assessment in the coordinator. Store it under the repository's Git metadata directory and display **Open report** and **Export Markdown**. A developer chooses an export destination. The hook never writes to the tracked working tree automatically. Make failures easy to find from the terminal by printing the report path.

Include the destination, commit IDs, selected spec and section references, coverage, and findings ordered by impact. Each finding lists the expected rule, observed implementation or summarized answer, the evidence, and a concrete next step. Include unresolved coverage separately. Use a short cited excerpt only when necessary to explain a finding. Persist neither raw audio nor full transcripts. Keep reports local and expire or delete them through a user-visible control.

Example finding:

> **Implementation drift · REQ-17**
>
> - An explicitly empty port setting should produce a configuration error.
> - The changed defaulting path treats empty and missing values the same.
> - The evidence is at `SPEC.md:24` and `src/config.js:18` in the reviewed commit.
> - Distinguish empty from absent and add one test for each.

Bind the next receipt format to the push snapshot, requirement source path, outgoing blob OID, selected section IDs, mode, and review-policy version. A new commit, source selection, requirement revision, or review-policy change requires a fresh assessment. Older receipts that predate the requirement flow cannot silently satisfy a spec-required repo.

## Implementation and verification order

1. Update question generation and grading first. Add fixtures for semantically equivalent answers, hidden implementation requirements, and questions lacking enough evidence. Compare old and new questions against the same small corpus with human ratings for clarity and relevance.
2. Implement requirement selection and commit-bound snapshots. Test the configured source, absent and uncommitted docs, requirements changed in the same push, and stale receipts. Add one successful TinyASR transcript-edit workflow to manual validation.
3. Add typed drift findings, local reports and deterministic outcomes. Exercise every outcome in both policies. In a disposable repo, complete the actual desktop review and confirm the remote advances only when the policy allows it. Run the user-scoped installer as a separate check.
4. Benchmark the enhanced package. Then hand the same fixtures and benchmark procedure to Antigravity for an independent run. Share a UI polish brief after the workflow, required states and benchmark are stable.

## Windows benchmark protocol

Use the packaged release build on the same Windows machine. Record hardware, OS, app build, agent version and model, spec size, diff size, model paths, and run count. Keep these phases separate:

| Phase | Measurements |
| --- | --- |
| Manager from launch to idle, then scan a fixed fixture folder | Time to first usable window, scan time, working set, and private bytes |
| Typed review with a deterministic reviewer | Hook-to-window time, submit-to-feedback time, review window and engine memory |
| Typed and spec-aware review with Antigravity | Question generation and per-answer grading latency, report time, and reviewer process-tree memory |
| TinyASR voice review, first and repeated transcription | Audio length, stop-to-editable-transcript time, desktop peak memory during model load and decoding |
| Cleanup after closing the manager or review | Whether app-owned processes and worker threads exit and microphone capture is released |

Measure each process separately for the desktop, bundled Node engine, and reviewer. For aggregate peak memory, sum the simultaneous samples and take the maximum across samples. Keep working set and private bytes distinct, and label a process-tree working set sum as an estimate because pages can be shared. Sample memory and process CPU at a fixed interval and report the interval. Record at least five cold starts and ten warm runs per scenario, with p50, p90, peak memory, and failures. Keep fixture and live-agent results separate so provider latency does not obscure the desktop cost. Include archive and app binary sizes. Use observed values to set performance targets after the first benchmark.
