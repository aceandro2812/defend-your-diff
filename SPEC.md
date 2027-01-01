# Defend Your Diff technical specification

The proposed [behavior-first and requirement drift iteration](NEXT_ITERATION.md) records the desktop pilot findings, design, and benchmark plan.

Status: proposed. Related documents: [original idea](IDEA.md), [positioning](POSITIONING.md), [architecture](ARCHITECTURE.md).

## Goals and release scope

- Give the developer shipping a change a short opportunity to explain its behavior before review.
- Review committed outgoing changes through Git and expose a supported human handoff for a coding agent. The first harness adapter targets Codex.
- Ship a voice demo using local TinyASR transcription, with typing and transcript correction available throughout.
- Use a supported installed coding agent in headless mode by default for question generation and grading. Reuse its configured authentication. Offer a direct external API as an explicit alternative. Start with Codex and extend support through tested adapters.
- Scope the first release to local Git repositories with one outgoing branch update per push. Provide explicit outcomes for tags, deletions, multiple updates, missing baselines, and headless execution. Server-side enforcement, dashboards, team identities, and persistent scoring are outside the first release.

## Developer workflow

1. Run `dyd doctor` to check Git, hook location, provider availability and, when configured, the model and microphone. Run `dyd install --mode warn|block` to install locally. Default to warn. Use block for the demo and opt-in strict use.
2. Run `git push`. When there is no matching pass receipt, the Git hook launches the configured agent headlessly to generate the questions. Display the reviewed branch, file coverage, and how the baseline was chosen. Show a short code location with each question and let the developer open that location.
3. Choose voice or typing. Voice uses explicit start and stop commands with a visible recording indicator. Show the transcript for editing or re-recording before submission.
4. Show pass or fail and a brief explanation with a file reference. Allow one retry for a missed question. Editing and re-recording before submission consume no retry. A new committed diff creates a new review.
5. Run `dyd uninstall` to remove the installed hook. Git's documented bypass is available and the product does not treat a bypass as a completed review.

## Agent workflow

1. Before a supported push invocation, the installed agent hook invokes `dyd review prepare-push --head <commit> --remote <name> --ref <destination> --json`. The review coordinator resolves the current remote baseline and obtains or reuses a review from the configured headless agent.
2. If human review is pending, the agent hook stops the push attempt and tells the developer to run `dyd review answer <id>` in an interactive terminal. The command displays the reviewed commits and coverage, collects answers, invokes the configured grader, and saves the verdict.
3. The agent can check `dyd review status <id> --json` and retry the push after the developer passes. The Git hook matches the receipt against the real update and reuses the verdict. For a review before handoff without a push destination, use `dyd review plan --base <commit> --head <commit> --json`.
4. If the developer amends a commit, the destination changes, or the remote moves, the push requires a new review. The harness surfaces the stale status and tells the developer what changed. For a preview from an explicit base, it can still report the result as handoff context.

## Eligibility and question quality

- Include textual hunks from the outgoing tree comparison. Include tests and configuration when they explain changed behavior. Detect binary files and submodule pointer updates and report their exclusion. Apply user-configured path exclusions before model input.
- Start with a cap of 24 candidate hunks and 24 KiB of excerpt data per review. Sample using deterministic path and change signals, favoring branching, error handling, data writes, and observable behavior. Print examined versus eligible file counts and mark a sampled review.
- Ask one or two questions about distinct observable outcomes supported by the excerpts. If the model cannot ground a behavior question, return unavailable with a reason. Skip an empty eligible diff with a reason. A small code change can still have a material effect.
- Each question names a real excerpt and tests a behavior, edge case, invariant, or relevant failure. Avoid trivia, questions about unspecified business rules, and questions whose answers require omitted context. Accept semantically equivalent answers. Feedback identifies missing material points and avoids guessing at defects.

## Outcomes and release defaults

| Outcome | CLI exit | Warn hook | Block hook |
| --- | ---: | --- | --- |
| Passed | 0 | Allow | Allow |
| Ineligible by design, such as a tag-only push or no eligible text | 0 | Allow with reason | Allow with reason |
| Failed after retry | 10 | Allow with feedback | Block |
| Human review required or receipt stale | 11 | Allow with instructions | Block |
| Provider, baseline, or collection unavailable | 12 | Allow with reason | Block |
| Invalid install or runtime configuration | 13 | Allow with reason when the policy is known | Block |
| Cancelled | 130 | Abort | Abort |

Multiple branch updates and unclassified ref updates are unavailable. For a branch update mixed with tags or deletions, evaluate the branch and list the excluded updates. Native hook or runtime launch failures surface Git's error and abort. Hook exits should preserve upstream chained-hook failures, where chaining is supported. Status and plan commands returning a valid machine-readable response can exit 0 and expose the domain state in JSON.

## Privacy and accessibility

- Capture audio after an explicit user action and hold it in memory for the current answer. Send only confirmed text to the grader. An installed agent can use a hosted model, and either backend can send code excerpts, rubrics, and answers to its provider. Show the selected backend and data flow at setup. Changes to backend or destination require a fresh opt-in. Verify agent-side session retention settings per adapter.
- Persist review metadata, questions and rubrics needed for handoff, and a bounded feedback summary. Exclude raw audio, full patches, and transcripts from persistent state and diagnostic logs. Expire reviews after 24 hours by default and expose `dyd review clear`. Clearly label local project data that may contain model-generated code references.
- Keep typed input, transcript editing, and decline/cancel available from the keyboard. A missing microphone, model, or compatible audio device goes directly to typed input. State and coverage are readable without color.

## Verification and release criteria

| Area | Release check |
| --- | --- |
| Git | Local bare-remote integration fixtures prove allow, block, amend, stale remote tip, new branch, force-push, deletion, tags, multiple branches, spaces in paths, and noninteractive execution. |
| Grading | Use human-labelled correct, partial, incorrect, and paraphrased answers. On at least 40 held-out answers, target at most 10% false blocks for correct answers and 15% false passes for materially incorrect answers. Record the provider and model version. |
| Grounding | Structural validation rejects every invalid excerpt reference. Human review of at least 20 questions checks that at least 90% are answerable from displayed evidence. |
| Voice | Verify start, stop, cancel, denied microphone, device loss, silence, and typed fallback. Run scripted technical phrases and real answers through the Windows demo setup. Record transcript edits and separately measure transcription time. |
| Usability | Run at least 10 representative one-branch reviews with warm dependencies. Target a median under two minutes from push invocation to verdict. Report measured p50/p90 and cold setup separately. |
| Harness | Demonstrate that a manual push starts the configured agent and an agent-initiated push pauses before Git for handoff. Verify the retry reuses a matching receipt without a second model call, and that an amend invalidates it. No microphone opens during a headless agent invocation. |
| Privacy | Verify the audio path operates without network access after setup. Check backend input for selected excerpts and confirmed text only. Inspect application state and logs after cancellation and completed review. |

The metrics are release targets. The demo and launch copy should report observed behavior once the prototype runs.
