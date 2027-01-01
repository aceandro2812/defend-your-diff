import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { generate, grade, planReview } from '../src/reviewer.js';
import { snapshot } from '../src/git.js';
import { requirementPath, saveDriftReport, withRequirements } from '../src/requirements.js';

const cli = fileURLToPath(new URL('../src/cli.js', import.meta.url));
const script = fileURLToPath(new URL('./fixture-reviewer.js', import.meta.url));

test('structured reviewer adapter accepts and rejects answers', () => {
  const reviewer = { kind: 'script', script };
  const excerpt = { id: 1, file: 'counter.js', text: '+return 0;' };
  const [question] = generate(reviewer, [excerpt]);
  assert.equal(grade(reviewer, excerpt, question, 'Returns zero').passed, true);
  assert.equal(grade(reviewer, excerpt, question, 'Probably fine').passed, false);
});

test('one behavior question is valid and the verdict requires both port outcomes', () => {
  const reviewer = { kind: 'script', script };
  const excerpt = {
    id: 1, file: 'port.md', text: '+Absent PORT defaults to 8080. Empty PORT is a configuration error.',
  };
  const questions = generate(reviewer, [excerpt]);
  assert.equal(questions.length, 1);
  const [question] = questions;
  assert.equal(grade(reviewer, excerpt, question, 'If absent, it starts on 8080. If blank, it rejects the configuration.').passed, true);
  assert.equal(grade(reviewer, excerpt, question, 'Missing settings use 8080.').passed, false);
});

test('spoken grading distinguishes a clarification from a behavioral error', () => {
  const reviewer = { kind: 'script', script };
  const excerpt = {
    id: 1, file: 'port.md', text: '+Absent PORT defaults to 8080. Empty PORT is a configuration error.',
  };
  const [question] = generate(reviewer, [excerpt]);
  const ambiguous = 'Missing uses 8080 and implicitly blank. It has to exit.';
  const corrected = 'Missing uses 8080. If someone sets it blank, it gives a configuration error.';
  assert.deepEqual(grade(reviewer, excerpt, question, ambiguous, undefined, true), {
    passed: false, clarify: true, feedback: 'What happens if someone supplies a blank value?',
  });
  assert.equal(grade(reviewer, excerpt, question, ambiguous).clarify, false);
  assert.equal(grade(reviewer, excerpt, question, corrected, undefined, true).passed, true);
  assert.deepEqual(grade(reviewer, excerpt, question, 'Both missing and empty use 8080.', undefined, true), {
    passed: false, clarify: false, feedback: 'Explain the missing outcome.',
  });
});

test('requirements are read from the outgoing commit and cited in the drift report', t => {
  const work = mkdtempSync(join(tmpdir(), 'dyd-req-test-'));
  t.after(() => rmSync(work, { recursive: true, force: true }));
  const git = (...args) => {
    const result = spawnSync('git', args, { cwd: work, encoding: 'utf8' });
    assert.equal(result.status, 0, result.stderr);
    return result.stdout.trim();
  };
  git('init', '-b', 'main');
  git('config', 'user.email', 'test@example.invalid');
  git('config', 'user.name', 'Test');
  writeFileSync(join(work, 'port.js'), 'export function port(value) { if (value === "") throw Error("Empty"); return Number(value ?? 8080); }\n');
  writeFileSync(join(work, 'requirements.md'), '# Port behavior\nREQ-17: An empty setting causes a configuration error. A missing setting uses port 8080.\n');
  git('add', '.');
  git('commit', '-m', 'Baseline');
  const old = git('rev-parse', 'HEAD');
  writeFileSync(join(work, 'port.js'), 'export function port(value) { return 8080; }\n');
  git('commit', '-am', 'Add drift');
  const head = git('rev-parse', 'HEAD');
  writeFileSync(join(work, 'requirements.md'), '# Uncommitted changes are not reviewed\n');
  const reviewer = { kind: 'script', script };
  const cliResult = spawnSync(process.execPath, ['--input-type=module', '-e', `
    import { snapshot } from ${JSON.stringify(new URL('../src/git.js', import.meta.url).href)};
    import { withRequirements, saveDriftReport } from ${JSON.stringify(new URL('../src/requirements.js', import.meta.url).href)};
    import { planReview, grade } from ${JSON.stringify(new URL('../src/reviewer.js', import.meta.url).href)};
    const reviewer = ${JSON.stringify(reviewer)};
    const raw = snapshot(${JSON.stringify([{ head, old, ref: 'refs/heads/main' }])}, 'local', '', reviewer);
    const config = { requirements: 'requirements.md', mode: 'block' };
    const current = withRequirements(raw, config, process.cwd());
    const warn = withRequirements(raw, { ...config, mode: 'warn' }, process.cwd());
    const { questions, findings } = planReview(reviewer, current);
    const wrong = grade(reviewer, current.excerpts[0], questions[0], 'Missing or empty both use 8080.', current.requirements.sections[0]);
    console.log(JSON.stringify({ current, warnKey: warn.key, findings, wrong, path: saveDriftReport('.git/defend-your-diff', current, findings) }));
  `], { cwd: work, encoding: 'utf8' });
  assert.equal(cliResult.status, 0, cliResult.stderr);
  const result = JSON.parse(cliResult.stdout);
  assert.notEqual(result.current.key, result.warnKey);
  assert.match(result.current.requirements.sections[0].text, /REQ-17/);
  assert.equal(result.current.requirements.changed, false);
  assert.equal(result.findings[0].kind, 'drift');
  assert.equal(result.wrong.passed, false);
  const report = readFileSync(join(work, result.path), 'utf8');
  assert.match(report, /requirements\.md:1–2/);
  assert.match(report, /Implementation drift/);
  assert.doesNotMatch(report, /Uncommitted/);
  assert.throws(() => requirementPath('../outside.md', work), /inside this repository/);
});

test('Git hook blocks, accepts a matching receipt, rejects it after an amend, and uninstalls', t => {
  const root = mkdtempSync(join(tmpdir(), 'dyd-test-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const remote = join(root, 'remote.git');
  const work = join(root, 'work tree');
  const run = (command, args, cwd = work) => spawnSync(command, args, {
    cwd, encoding: 'utf8', env: { ...process.env, DYD_NONINTERACTIVE: '1' },
  });
  const success = (result) => {
    assert.equal(result.status, 0, result.stderr || result.error?.message);
    return result.stdout.trim();
  };
  const git = (...args) => success(run('git', args));
  const dyd = (...args) => success(run(process.execPath, [cli, ...args]));
  success(run('git', ['init', '--bare', remote], root));
  success(run('git', ['init', '-b', 'main', work], root));
  git('config', 'user.email', 'test@example.invalid');
  git('config', 'user.name', 'Test');
  git('remote', 'add', 'origin', remote);
  const file = join(work, 'counter.js');
  writeFileSync(file, 'export const count = list => list.length;\n');
  git('add', 'counter.js');
  git('commit', '-m', 'Initial counter');
  git('push', 'origin', 'main');
  writeFileSync(file, 'export const count = list => list?.length ?? 0;\n');
  git('commit', '-am', 'Handle empty input');
  dyd('install', '--mode', 'block', '--adapter', script);
  const push = () => run('git', ['push', 'origin', 'main']);
  assert.match(push().stderr, /requires a human review/);
  const agentArgs = ['push', '--head', 'HEAD', '--remote', 'origin', '--ref', 'refs/heads/main'];
  const pendingResult = run(process.execPath, [cli, ...agentArgs]);
  assert.equal(pendingResult.status, 11);
  const pending = JSON.parse(pendingResult.stdout);
  assert.equal(pending.state, 'awaiting_human');
  const path = join(work, '.git', 'defend-your-diff', pending.review_id + '.json');
  const record = JSON.parse(readFileSync(path, 'utf8'));
  // Fixture the terminal verdict to exercise the real hook in a headless test.
  writeFileSync(path + '.receipt', JSON.stringify({ state: 'passed', expires: Date.now() + 60000 }));
  git('commit', '--amend', '-m', 'Handle missing input');
  assert.match(push().stderr, /requires a human review/);
  git('reset', '--hard', record.update.head);
  assert.equal(JSON.parse(dyd(...agentArgs)).state, 'pushed');
  writeFileSync(file, 'export const count = list => list?.length ?? 1;\n');
  git('commit', '-am', 'Change fallback');
  dyd('install', '--mode', 'warn', '--adapter', script);
  const mismatch = spawnSync('git', ['push', 'origin', 'main'], {
    cwd: work, encoding: 'utf8',
    env: { ...process.env, DYD_NONINTERACTIVE: '1', DYD_EXPECTED_REVIEW: pending.review_id },
  });
  assert.notEqual(mismatch.status, 0);
  assert.match(mismatch.stderr, /moved after preparation/);
  success(push());
  const other = join(root, 'other');
  success(run('git', ['clone', '--branch', 'main', remote, other], root));
  writeFileSync(join(other, 'remote-only.txt'), 'A commit absent from the reviewed clone.\n');
  success(run('git', ['add', 'remote-only.txt'], other));
  success(run('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.invalid',
    'commit', '-m', 'Move destination'], other));
  success(run('git', ['push', 'origin', 'main'], other));
  const unfetched = run(process.execPath, [cli, ...agentArgs]);
  assert.equal(unfetched.status, 12);
  assert.match(unfetched.stderr, /Remote commit [a-f0-9]+ for refs\/heads\/main is unavailable locally\. Fetch the destination branch/);
  git('fetch', 'origin', 'main');
  assert.equal(run(process.execPath, [cli, ...agentArgs]).status, 11);
  dyd('uninstall');
  assert.equal(JSON.parse(dyd('doctor')).hook, false);
});
