# Defend Your Diff

Defend Your Diff asks the developer to explain a committed change before pushing it.
Questions focus on what a user, caller, or downstream system should observe. An answer can pass in ordinary language if it explains the expected outcome and any boundary conditions the question asks about.

## Windows desktop preview

Extract `DefendYourDiff-Windows.zip` and double-click `Install.cmd`. The installer copies the app to your user account and adds a Start menu shortcut. Git and a signed-in Antigravity CLI are needed. The package includes the review engine, its runtime, and English TinyASR models.

1. Open **Defend Your Diff** and choose a project folder. The app discovers Git repositories below it and lets you select which to configure.
2. Confirm the Antigravity executable. Choose whether failed reviews should block a push, then click **Enable selected hooks**. The app reports results per repository and preserves unmanaged hooks.
3. Make and commit a change in a configured repository. Run `git push`. The review window opens while Antigravity generates questions. Type an answer or click **Record answer**, speak, then click **Stop recording**. Check or edit the local transcript before submitting it.
4. Click **Continue push** after passing. Review windows exit when closed. The manager can stay closed during pushes.

Choose **Reply mode** in the main app. **Record** starts the mic when each new question appears. Stop recording to review and edit the transcript, or choose **Type instead**. **Hybrid** offers typing and manual recording. **Text only** keeps the microphone off. Changes apply to the next review window and don't require reinstalling hooks.

TinyASR uses the on-screen question as a speech-recognition hint. If an unclear phrase might change your answer’s meaning, the grader can ask for one clarification per question without using an attempt.

Build the Windows package from source with `powershell -NoProfile -File desktop/Package.ps1`. The preview uses a Rust window rendered with egui and reuses the tested review engine. Antigravity is experimental and can send selected excerpts and confirmed answers to its provider.

### Review against a Markdown spec

Commit a Markdown file such as `requirements.md` in the project. Use **Choose requirements…** next to the repository in setup, then apply the hook. If no preference is saved, the first desktop review offers to choose a file or continue with behavior-only questions. **Use no spec** in setup clears the configured file when you apply the hook.

The review uses the spec from the outgoing commit. If that push changes the spec, the window shows the requirement diff and asks you to confirm the outgoing version. The reviewer checks the sampled changes against the selected requirements and asks questions about the intended behavior.

If the review finds implementation drift, an unresolved rule, or a failed answer, **Open report** shows the Markdown report. Reports are stored in the repository’s Git metadata under `defend-your-diff/reports`. The report cites the spec section and sampled hunk. Block mode stops the push. Warn mode lets you explicitly continue and records no pass receipt. No report is added to your outgoing changes.

A preview spec can contain up to 24 KB and 32 Markdown sections. The check is model-assisted and scoped to the collected evidence. For CLI installation, use `--requirements requirements.md` or `--no-requirements`.

## CLI development

The CLI requires Node 22+ and Git. Its terminal flow and agent-facing push command remain available for testing.

## Run the smoke tests

```sh
npm test
```

The tests create disposable repositories and a local bare remote. They exercise structured reviewer responses, block and warn modes, agent handoff, receipt reuse, and invalidation after an amend.

## Exercise the handoff

Use a disposable clone with an existing branch on a test remote. Run the CLI using its absolute path from the clone. On Windows, substitute the actual workspace path for `DYD` in the examples.

```text
node DYD/src/cli.js install --mode block --adapter DYD/test/fixture-reviewer.js
node DYD/src/cli.js doctor
```

1. Commit a small textual change. Ask the testing agent to run `node DYD/src/cli.js push --head HEAD --remote origin --ref refs/heads/main`. It returns exit code 11 and a JSON review ID. The agent should stop and relay the ID to the developer.
2. In a human terminal run `node DYD/src/cli.js answer <review-id>`. For the deterministic fixture, answer **Returns zero** and **A count**. Try an incorrect response first to verify retry behavior.
3. Ask the agent to rerun the same push command. Amend the commit and run it again to verify that a new review is required.
4. To test the Git-only entry point, create another commit and run `git push origin main` directly in a terminal. Verify the prompt, cancel with `/cancel`, and check the remote branch stays on the prior commit.
5. Run `node DYD/src/cli.js uninstall` to remove the managed hook.

The fixture answers are deterministic and are for disposable repositories. The Git hook preserves existing unmanaged hooks by refusing to overwrite them. For a new branch, pass an explicit `--base refs/remotes/origin/main` at installation if the remote's default-branch tracking ref is unavailable.

If the destination moves and its new commit is absent locally, fetch the destination branch and retry. The review uses the actual advertised remote commit.

## Experimental Antigravity adapter

Use `install --mode block --agy <absolute-path-to-agy.exe>` to use an installed Antigravity CLI. The adapter uses sandboxed print mode with a structured schema and a temporary review file outside the repository. Use sample code while validating it. The sandbox and plan mode still allow tool capabilities. Antigravity controls model data routing and any session retention.

## Experimental Codex adapter

Install with `--codex <absolute-path-to-codex-executable>` in place of `--adapter`. The prototype invokes `codex exec` in an isolated temporary directory with a read-only sandbox and a structured output schema. Use sample code for this experiment. The behavior of the installed Codex version, authentication, model data flow, and tool isolation still require live verification. TinyASR, the native agent lifecycle hook package, and a direct API adapter are planned in the [specification](SPEC.md) and [architecture](ARCHITECTURE.md).

## Try a custom agent adapter

Pass a trusted JavaScript module to `install --adapter <path>`. It is run outside the repository and receives one JSON object on stdin with `task`, `instruction`, and `data`. For `generate`, return `{"questions":[{"excerpt":1,"prompt":"…","rubric":["…"]}]}` with one or two behavior questions and real excerpt IDs. An empty list signals insufficient evidence to review. For `grade`, return `{"assessments":[true],"feedback":"…"}` with one boolean per rubric item. The CLI validates both responses. A third-party adapter owns the permissions, authentication, and data routing of any agent it invokes.
