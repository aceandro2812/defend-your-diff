# Defend Your Diff: a voice viva before `git push`

> Status: idea only. Nothing is built or tested yet.

See [product positioning and LinkedIn draft](POSITIONING.md), [technical specification](SPEC.md), and [technical architecture](ARCHITECTURE.md).

## The problem

AI agents can write more code than you carefully read. You can push a change
that you cannot explain, and find that out in review or in production.

## The idea

A `git push` is blocked until you can explain your change out loud. The tool
reads the diff, asks a few questions about it, listens to your spoken answers
and then allows or blocks the push.

Both Git and coding-agent hooks lead into the same review. The agent hook
starts the human handoff before an agent pushes. On a manual push, Git starts
the configured coding agent in headless mode to generate questions and grade
answers. A direct API is optional.

## The demo

You run `git push`. A question appears: "What happens here if the list is
empty?" You answer badly and the push is blocked. You look at the code, answer
properly and it goes through.

## What exists, and the gap

| Project | What it does |
|---|---|
| [CodeViva](https://devpost.com/software/codeviva) | Runs a viva about code |
| [RepoTalks](https://github.com/aniXsamurai/RepoTalks) | Runs a viva about a repository |

Vivas on code already exist, so that part is not new. What looked open in a
quick search is a **local gate on `git push`** that asks about the diff you are
pushing. Check both projects again before claiming this.

## How it would work

1. A `pre-push` hook receives the commits being pushed.
2. It builds the diff for those commits.
3. An LLM writes 2 or 3 questions, each with the points a good answer covers.
4. [TinyASR](https://github.com/dkaraush/tinyasr) transcribes your answers on
   the CPU.
5. The LLM grades each transcript against those points.
6. The hook exits with 0 to allow the push, or non-zero to block it.

## First version

In scope:

- One command to install the hook in a repository
- Questions about the current diff only
- Push-to-talk answers, with a typed fallback
- Pass or fail, with a short explanation of what you missed
- A way to skip, which `git push --no-verify` already provides

Out of scope: scores over time, team dashboards, web UI, server-side
enforcement.

## Choices to make

| Choice | Options | Trade-off |
|---|---|---|
| Grading backend | Installed coding agent by default or an explicit direct API | Reuse the developer's agent setup and authentication. A locally launched agent can still send the selected code and answers to its model provider. |
| Strictness | Block, or warn only | Blocking makes a better demo; warning is easier to live with |
| Large diffs | Sample the riskiest parts, or skip | Sampling needs a rule for what is risky |

## Risks

- **Grading may be unfair.** A good answer in your own words could fail.
- **Transcription may garble code terms.** In Halt's tests, "pytest" came out as
  "ptest". Show the transcript and allow a retry.
- **It may be annoying.** Skip tiny changes and keep the viva short.
- **It is easy to bypass.** It is a self-check, not a security control.
- **Privacy.** With a hosted model the diff leaves your machine. Say so clearly,
  and do not use it on code you are not allowed to share.
- **"Offline" claim.** TinyASR runs speech recognition locally. Question generation
  and grading follow the configured agent or API's data path.

## How to tell if it works

- It asks about something that actually changed.
- A correct spoken answer passes and a vague one fails.
- A typical viva takes under two minutes.
