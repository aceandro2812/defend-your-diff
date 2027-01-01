<h1 align="center">Defend Your Diff</h1>

<p align="center"><strong>Explain what your change does before you push it.</strong></p>

![A Git diff and its requirements pass through a voice review checkpoint before the branch continues.](docs/images/readme-hero.png)

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#try-the-port-example">Try the demo</a> ·
  <a href="#developer-setup">Developer setup</a> ·
  <a href="ARCHITECTURE.md">Architecture</a>
</p>

AI coding agents can produce changes faster than developers can work through their behavior. Defend Your Diff gives the person shipping a change a short review at `git push`. It asks what should happen in concrete scenarios, accepts plain-language answers, and can flag drift from a committed Markdown spec.

**Windows desktop preview** · **Rust and egui** · **Local TinyASR transcription** · **Antigravity reviewer**

## What happens on push

| Git hook | Human review | Push decision |
| :--- | :--- | :--- |
| Collects the outgoing diff and selected spec from Git. | Opens the desktop window. Explain the expected behavior by voice or text. | Continue after passing. Review a Markdown report if there are findings. |

The manager can stay closed during pushes. In **block mode**, review findings stop the push. In **warn mode**, you can explicitly continue after seeing the findings. The Git hook is a local guardrail, and Git’s hook bypass is still available.

## Quick start

1. Build the preview package using [Developer setup](#developer-setup). Extract `dist/DefendYourDiff-Windows.zip` and double-click `Install.cmd`. It installs for your Windows user and adds a Start menu shortcut. You’ll need Git and a signed-in Antigravity CLI. The package bundles its Node runtime and English TinyASR models.
2. Open **Defend Your Diff** and choose a project folder. Select the Git repositories to configure, choose a push policy, and click **Enable hooks**. Existing unmanaged hooks are preserved.
3. Choose a **Reply mode**, make a commit in a configured repo, and run `git push`. Answer the questions and click **Continue push** after passing.

| Reply mode | What you’ll see |
| :--- | :--- |
| **Record** | The microphone starts when a new question appears. Stop to review and edit the transcript, or choose **Type instead**. |
| **Hybrid** | Start recording manually or type your answer. This is the default. |
| **Text only** | Type your answer with the microphone off. |

Reply mode changes apply to the next review window. TinyASR uses the question as a recognition hint. You confirm the transcript before grading. If a phrase makes the intended behavior unclear, the grader can ask for one clarification per question without using an attempt.

## Try the port example

In a disposable repo, commit a `requirements.md` file and push the baseline to a local test remote before enabling the hook. Then choose that spec next to the repo in setup or in the first review window.

```markdown
# Port configuration

- If PORT is absent, start on port 8080.
- If PORT is present but empty, exit with a configuration error.
```

Commit an implementation that defaults both cases to `8080` and push again. The review can ask whether an omitted setting and an explicitly empty one should behave the same. A correct answer can still leave an implementation finding if the code diverges from the requirement.

**Open report** shows the requirement, the sampled diff hunk, and a next step. Findings distinguish implementation drift, answer mismatches, and unresolved evidence. Reports live under `defend-your-diff/reports` in Git metadata, outside the working tree. A push that also edits the spec shows the requirement diff for confirmation.

> [!NOTE]
> Speech recognition runs locally. The configured reviewer may send selected requirements, diff excerpts, and confirmed answers to its model provider. Assessments are limited to the evidence reviewed.

<details>
<summary><strong>Requirements file setup and limits</strong></summary>

Select a repo-relative Markdown file committed in the outgoing tree. The preview supports up to 24 KB and 32 sections. **Use no spec** clears the configured file when you apply the hook. CLI users can set `--requirements requirements.md` or `--no-requirements` during installation.

</details>

## Developer setup

The Windows build uses Rust with the MSVC toolchain. Install Node 22+ and Git to build and test from source.

```powershell
npm.cmd test
cargo +stable-x86_64-pc-windows-msvc test --locked --manifest-path desktop/Cargo.toml
powershell -NoProfile -File desktop/Package.ps1
```

The package is written to `dist/DefendYourDiff-Windows.zip`. The Node tests use disposable Git repositories and a bare remote. They cover grading responses, requirement scope, warn and block policies, and receipt invalidation.

<details>
<summary><strong>Test the CLI and agent handoff</strong></summary>

Use a disposable clone with an existing branch on a test remote. Replace `DYD` with the absolute path to this checkout. Use a small change in a file such as `counter.js` for the deterministic fixture.

```text
node DYD/src/cli.js install --mode block --adapter DYD/test/fixture-reviewer.js
node DYD/src/cli.js doctor
node DYD/src/cli.js push --head HEAD --remote origin --ref refs/heads/main
```

The agent-facing push command returns exit code 11 and a review ID when a human answer is needed. From an interactive terminal, run `node DYD/src/cli.js answer <review-id>`. The fixture accepts **Returns zero** and **A count**. Retry the push after passing, then amend the commit to exercise receipt invalidation.

For the terminal hook flow, commit another change and run `git push origin main`. Use `/cancel` to verify the remote ref stays put. Remove the managed hook with `node DYD/src/cli.js uninstall`.

If a new branch has no remote default-branch tracking ref, set `--base refs/remotes/origin/main` when installing. If the destination moved and its advertised commit is absent locally, fetch that branch and retry.

</details>

<details>
<summary><strong>Reviewer adapters</strong></summary>

| Adapter | Setup |
| :--- | :--- |
| **Antigravity** | Pass `--agy <absolute-path-to-agy.exe>`. The experimental adapter uses sandboxed print mode, a structured schema, and a temporary review file. Antigravity controls provider routing and session retention. |
| **Codex** | Pass `--codex <absolute-path-to-codex-executable>`. The experimental adapter runs `codex exec` with a read-only sandbox and structured output. Validate the installed version, authentication, and effective tool permissions on sample code. |
| **Custom** | Pass `--adapter <trusted-module.js>`. The module receives one JSON object on stdin with `task`, `instruction`, and `data`. See [reviewer.js](src/reviewer.js) for the output schemas for `generate`, `requirements`, and `grade`. |

</details>

## Project notes

- [Technical specification](SPEC.md)
- [Architecture](ARCHITECTURE.md)
- [Desktop test findings and benchmark plan](NEXT_ITERATION.md)
