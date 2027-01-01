#!/usr/bin/env node
import { closeSync, existsSync, mkdirSync, openSync, readFileSync, renameSync, unlinkSync, writeFileSync } from 'node:fs';
import { basename, isAbsolute, join, resolve } from 'node:path';
import { randomUUID } from 'node:crypto';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { createInterface as readLines } from 'node:readline';
import { createInterface } from 'node:readline/promises';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { stdin, stderr } from 'node:process';
import { ReadStream } from 'node:tty';
import { advertisedOld, commit, git, parseUpdates, pushUrl, snapshot } from './git.js';
import { grade, planReview } from './reviewer.js';
import { requirementPath, saveDriftReport, withRequirements } from './requirements.js';

const marker = '# defend-your-diff managed hook v1';
const receiptTtl = 10 * 60 * 1000;
const safeDisplay = text => text.replace(/[\x00-\x1f\x7f-\x9f]/g, ' ');
const shellQuote = value => "'" + value.replaceAll("'", "'\"'\"'") + "'";
const shellPath = value => process.platform === 'win32' ? value.replaceAll('\\', '/') : value;
const cli = fileURLToPath(import.meta.url);

function readJson(path) {
  return JSON.parse(readFileSync(path, 'utf8'));
}

function atomicJson(path, value) {
  const temporary = path + '.' + randomUUID();
  try {
    writeFileSync(temporary, JSON.stringify(value), { flag: 'wx', mode: 0o600 });
    renameSync(temporary, path);
  } finally {
    if (existsSync(temporary)) unlinkSync(temporary);
  }
}

function reviewFile(directory, key) {
  if (!/^[a-f0-9]{64}$/.test(key ?? '')) throw new Error('Invalid review ID.');
  return join(directory, key + '.json');
}

function passed(path) {
  const receipt = path + '.receipt';
  if (!existsSync(receipt)) return false;
  const record = readJson(receipt);
  return record.state === 'passed' && Date.now() < record.expires;
}

function saveReceipt(path) {
  atomicJson(path + '.receipt', { state: 'passed', expires: Date.now() + receiptTtl });
}

function assertDefaultHookLocation() {
  try {
    const custom = git('config', '--get', 'core.hooksPath');
    if (custom) throw new Error('This prototype requires the default Git hooks directory.');
  } catch (error) {
    if (error.status !== 1) throw error;
  }
}

function managedHook(hook) {
  return existsSync(hook) && readFileSync(hook, 'utf8').split(/\r?\n/)[1] === marker;
}

function openTerminal() {
  const fd = openSync(process.platform === 'win32' ? '\\\\.\\CONIN$' : '/dev/tty', 'r+');
  try {
    return new ReadStream(fd);
  } catch (error) {
    closeSync(fd);
    throw error;
  }
}

function startReview(current, config, directory) {
  const { questions, findings } = planReview(config.reviewer, current);
  if (!questions.length && !findings.length) {
    throw new Error('The selected evidence did not support a behavior review.');
  }
  return {
    questions,
    grade(excerpt, question, response, spoken) {
      const section = current.requirements?.sections.find(section => section.id === question.requirement);
      return grade(config.reviewer, excerpt, question, response, section, spoken);
    },
    finish(question, feedback, speechUnclear = false) {
      if (question) findings.push({
        title: speechUnclear ? 'Spoken answer still unclear'
          : question.requirement ? 'Answer mismatch with requirement' : 'Behavior answer needs review',
        requirement: question.requirement, excerpt: question.excerpt,
        detail: feedback ?? 'No complete answer was submitted.',
        next: speechUnclear ? 'Retry with a typed answer or correct the unclear phrase in the transcript.'
          : 'Check the intended outcome against the evidence and explain both the condition and the outcome.',
      });
      const report = current.requirements && saveDriftReport(directory, current, findings);
      if (report) stderr.write(`Defend Your Diff report: ${report}\n`);
      return { code: findings.length ? 10 : 0, report: report || undefined };
    },
  };
}

async function answer(input, current, config, directory) {
  const terminal = createInterface({ input, output: stderr, terminal: Boolean(input.isTTY && stderr.isTTY) });
  const cancel = new AbortController();
  terminal.on('close', () => cancel.abort());
  terminal.on('SIGINT', () => cancel.abort());
  try {
    stderr.write(`Reviewing ${current.ref} at ${current.head.slice(0, 12)}. Showing ${current.excerpts.length}/${current.totalHunks} hunks.\n`);
    if (current.requirements) {
      stderr.write(`Requirements: ${safeDisplay(current.requirements.path)} (${current.requirements.sections.length} sections). The backend may send the selected text to its provider.\n`);
      if (current.requirements.changed) {
        stderr.write(current.requirements.preview.split('\n').map(safeDisplay).join('\n') + '\n');
        const confirm = await terminal.question('Requirements changed in this push. Review the outgoing version? [y/N] ', { signal: cancel.signal });
        if (!/^y(?:es)?$/i.test(confirm.trim())) return 130;
      }
    }
    const review = startReview(current, config, directory);
    for (const question of review.questions) {
      const excerpt = current.excerpts.find(hunk => hunk.id === question.excerpt);
      stderr.write(`\n${safeDisplay(excerpt.file)}\n${excerpt.text.split('\n').map(safeDisplay).join('\n')}\n${question.prompt}\n`);
      let passedQuestion = false;
      let feedback;
      for (let attempt = 0; attempt < 2; attempt++) {
        const response = await terminal.question('Your answer (or /cancel): ', { signal: cancel.signal });
        if (response.trim() === '/cancel') return 130;
        if (!response.trim() || response.length > 4000) {
          stderr.write('Enter an answer between 1 and 4000 characters.\n');
          continue;
        }
        const result = review.grade(excerpt, question, response);
        stderr.write(result.feedback + '\n');
        feedback = result.feedback;
        if (result.passed) {
          passedQuestion = true;
          break;
        }
      }
      if (!passedQuestion) return review.finish(question, feedback).code;
    }
    return review.finish().code;
  } catch (error) {
    if (cancel.signal.aborted) return 130;
    throw error;
  } finally {
    terminal.close();
    if (input !== stdin) input.destroy();
  }
}

async function desktopReview(current, config, directory, configPath, root) {
  const child = spawn(config.desktop, ['--review'], { stdio: ['pipe', 'pipe', 'ignore'] });
  const closed = once(child, 'close');
  // Attach rejection handling before waiting for the first UI event.
  closed.catch(() => {});
  child.stdin.on('error', () => {});
  const lines = readLines({ input: child.stdout })[Symbol.asyncIterator]();
  const send = message => child.stdin.write(JSON.stringify(message) + '\n');
  const receive = async () => {
    const reply = await lines.next();
    return reply.done ? {} : JSON.parse(reply.value);
  };
  const finish = async ({ code, report }, feedback) => {
    const warning = code !== 0 && config.mode === 'warn';
    send({ kind: 'finished', passed: code === 0, warning, report,
      message: code === 0 ? 'Review passed. Confirm to continue the push.'
        : feedback ?? (warning ? 'Review found issues. Warn mode allows you to continue.'
          : 'Review found issues. Open the report before retrying.') });
    if (code === 0 || warning) return (await receive()).confirm === true ? code : 130;
    await closed;
    return code;
  };
  try {
    await once(child, 'spawn');
    const context = { workspace: basename(root), ref: current.ref, head: current.head.slice(0, 8),
      shown: current.excerpts.length, total: current.totalHunks };
    if (config.requirements === undefined || current.requirements?.changed) {
      let selectionError;
      for (;;) {
        send({ kind: 'requirements', ...context, path: current.requirements?.path,
          preview: current.requirements?.preview, error: selectionError, root });
        const choice = await receive();
        if (choice.selection === 'keep' && current.requirements) break;
        if (choice.selection === 'skip' && config.requirements === undefined) {
          config.requirements = null;
          atomicJson(configPath, config);
          break;
        }
        if (choice.selection !== 'file') return 130;
        try {
          const selected = requirementPath(choice.path, root);
          const updated = { ...config, requirements: selected };
          const resolved = withRequirements(current, updated, root);
          atomicJson(configPath, updated);
          Object.assign(config, updated);
          Object.assign(current, resolved);
          selectionError = undefined;
          if (!current.requirements.changed) break;
        } catch (error) {
          selectionError = safeDisplay(error.message);
        }
      }
    }
    send({ kind: 'loading', ...context, requirements: current.requirements?.path });
    const review = startReview(current, config, directory);
    for (const [index, question] of review.questions.entries()) {
      const excerpt = current.excerpts.find(hunk => hunk.id === question.excerpt);
      let feedback;
      let clarificationUsed = false;
      let speechUnclear = false;
      let passedQuestion = false;
      for (let attempt = 0; attempt < 2; attempt++) {
        send({ kind: 'question', index: index + 1, total: review.questions.length, prompt: question.prompt,
          file: safeDisplay(excerpt.file), diff: excerpt.text, feedback, requirement: question.requirement });
        const { answer: response, spoken } = await receive();
        if (typeof response !== 'string') return 130;
        if (!response.trim() || response.length > 4000) {
          feedback = 'Enter between 1 and 4,000 characters.';
          continue;
        }
        const result = review.grade(excerpt, question, response, spoken === true);
        speechUnclear = result.clarify;
        if (result.passed) {
          passedQuestion = true;
          break;
        }
        feedback = result.feedback;
        if (result.clarify && !clarificationUsed) {
          clarificationUsed = true;
          feedback = 'Check the transcript. ' + feedback + ' This uses no attempt.';
          attempt--;
        }
      }
      if (!passedQuestion) {
        return await finish(review.finish(question, feedback, speechUnclear), feedback);
      }
    }
    return await finish(review.finish());
  } catch (error) {
    if (!child.killed && child.exitCode === null) {
      send({ kind: 'finished', passed: false, message: safeDisplay(error.message) });
      await closed.catch(() => {});
    }
    throw error;
  } finally {
    child.stdin.end();
    if (child.exitCode === null) child.kill();
  }
}

async function main() {
  if (process.env.DYD_REVIEW_WORKER) throw new Error('Recursive review invocation.');
  const [command, ...args] = process.argv.slice(2);
  if (!command || command === '--help') {
    console.log('dyd install --mode warn|block [--requirements <file.md> | --no-requirements] --adapter <module.js> | --codex <absolute-executable> | --agy <absolute-executable>\ndyd doctor | uninstall\ndyd prepare-push|push --head <commit> --remote <name> --ref <ref>\ndyd answer <review-id> | status <review-id>');
    return 0;
  }
  const commonDir = git('rev-parse', '--path-format=absolute', '--git-common-dir');
  const root = git('rev-parse', '--show-toplevel');
  const directory = join(commonDir, 'defend-your-diff');
  const configPath = join(directory, 'config.json');
  const hook = join(commonDir, 'hooks', 'pre-push');
  if (command === 'install' || command === 'uninstall') {
    assertDefaultHookLocation();
    if (existsSync(hook) && !managedHook(hook)) {
      throw new Error('A different pre-push hook is installed.');
    }
    if (command === 'uninstall') {
      if (existsSync(hook)) unlinkSync(hook);
      return 0;
    }
    const { values } = parseArgs({ args, options: {
      mode: { type: 'string', default: 'warn' }, base: { type: 'string', default: 'refs/remotes/origin/HEAD' },
      adapter: { type: 'string' }, codex: { type: 'string' }, agy: { type: 'string' },
      desktop: { type: 'string' }, requirements: { type: 'string' }, 'no-requirements': { type: 'boolean' },
    } });
    const backends = ['adapter', 'codex', 'agy'].filter(name => values[name]);
    if (!['warn', 'block'].includes(values.mode) || backends.length !== 1) {
      throw new Error('Choose warn or block and exactly one reviewer: --adapter, --codex, or --agy.');
    }
    const [backend] = backends;
    if (backend !== 'adapter' && !isAbsolute(values[backend])) {
      throw new Error('Use the absolute path to the coding agent executable.');
    }
    const reviewer = backend === 'adapter' ? { kind: 'script', script: resolve(values.adapter) }
      : { kind: backend, executable: values[backend] };
    if (!existsSync(reviewer.executable ?? reviewer.script)) throw new Error('Reviewer path does not exist.');
    if (values.desktop && (!isAbsolute(values.desktop) || !existsSync(values.desktop))) {
      throw new Error('Use an existing absolute path to the desktop app.');
    }
    if (backend !== 'adapter') {
      stderr.write('The coding agent may send selected code excerpts and confirmed answers to its configured model provider.\n');
    }
    mkdirSync(directory, { recursive: true });
    mkdirSync(join(commonDir, 'hooks'), { recursive: true });
    if (values.requirements && values['no-requirements']) throw new Error('Choose one requirements option.');
    const previous = existsSync(configPath) ? readJson(configPath) : {};
    const requirements = values.requirements ? requirementPath(values.requirements, root)
      : values['no-requirements'] ? null : previous.requirements;
    atomicJson(configPath, { mode: values.mode, base: values.base, reviewer, desktop: values.desktop, requirements });
    const shim = '#!/bin/sh\n' + marker + '\nexec ' + shellQuote(shellPath(process.execPath)) + ' '
      + shellQuote(shellPath(cli)) + ' pre-push "$@"\n';
    writeFileSync(hook, shim, { mode: 0o755 });
    stderr.write(`Installed Defend Your Diff (${values.mode}).\n`);
    return 0;
  }
  const config = readJson(configPath);
  const scopedSnapshot = (updates, url) =>
    withRequirements(snapshot(updates, url, config.base, config.reviewer), config, root);
  if (command === 'doctor') {
    console.log(JSON.stringify({ hook: existsSync(hook), mode: config.mode, reviewer: config.reviewer.kind,
      reviewerAvailable: existsSync(config.reviewer.executable ?? config.reviewer.script), requirements: config.requirements }));
    return 0;
  }
  if (command === 'status') {
    const path = reviewFile(directory, args[0]);
    const pending = existsSync(path) ? readJson(path) : null;
    const state = passed(path) ? 'passed'
      : pending && Date.now() < pending.created + 86400000 ? 'awaiting_human' : 'unknown';
    console.log(JSON.stringify({ schema_version: 1, review_id: args[0], state }));
    return 0;
  }
  if (command === 'answer') {
    if (!config.desktop && !stdin.isTTY) throw new Error('Run answer in an interactive terminal.');
    const path = reviewFile(directory, args[0]);
    const record = readJson(path);
    if (!Number.isFinite(record.created) || Date.now() >= record.created + 86400000) {
      throw new Error('Review expired. Prepare another push.');
    }
    const url = pushUrl(record.remote);
    if (advertisedOld(url, record.update.ref, record.update.head) !== record.update.old) {
      throw new Error('The remote branch moved. Prepare another push.');
    }
    const current = scopedSnapshot([record.update], url);
    if (current?.key !== args[0]) throw new Error('Review changed. Prepare another push.');
    const result = config.desktop ? await desktopReview(current, config, directory, configPath, root)
      : await answer(stdin, current, config, directory);
    if (result === 0) {
      saveReceipt(reviewFile(directory, current.key));
      if (current.key !== args[0]) stderr.write('Requirements selection changed the review ID. Prepare the push again to use the new receipt.\n');
    }
    return result;
  }
  if (command === 'prepare-push' || command === 'push') {
    const { values } = parseArgs({ args, options: {
      head: { type: 'string' }, remote: { type: 'string' }, ref: { type: 'string' },
    } });
    if (!values.head || !values.remote || !values.ref?.startsWith('refs/heads/')) {
      throw new Error('Specify a commit, named remote, and full destination branch ref.');
    }
    git('check-ref-format', values.ref);
    const head = commit(values.head);
    const url = pushUrl(values.remote);
    const old = advertisedOld(url, values.ref, head);
    const update = { head, old, ref: values.ref };
    const current = scopedSnapshot([update], url);
    const path = current && reviewFile(directory, current.key);
    const state = !current ? 'skipped' : passed(path) ? 'passed' : 'awaiting_human';
    if (state === 'awaiting_human') {
      atomicJson(path, { state, update, remote: values.remote, created: Date.now() });
    }
    if (command === 'push' && state !== 'awaiting_human') {
      assertDefaultHookLocation();
      if (!managedHook(hook)) throw new Error('Install the managed Git hook before using dyd push.');
      process.env.DYD_NONINTERACTIVE = '1';
      process.env.DYD_EXPECTED_REVIEW = current?.key ?? 'skipped';
      git('push', '--', values.remote, head + ':' + values.ref);
      console.log(JSON.stringify({ schema_version: 1, review_id: current?.key, state: 'pushed' }));
      return 0;
    }
    console.log(JSON.stringify({ schema_version: 1, review_id: current?.key, state }));
    if (command === 'push') return 11;
    return 0;
  }
  if (command !== 'pre-push') throw new Error('Unknown command.');
  const expected = process.env.DYD_EXPECTED_REVIEW;
  try {
    const current = scopedSnapshot(parseUpdates(readFileSync(0, 'utf8')), args[1]);
    if (expected && expected !== (current?.key ?? 'skipped')) {
      stderr.write('The outgoing change or destination moved after preparation. Prepare a fresh review.\n');
      return 11;
    }
    if (!current) return 0;
    if (passed(reviewFile(directory, current.key))) {
      stderr.write('Defend Your Diff: reusing a passed review. Git can continue the push.\n');
      return 0;
    }
    if (process.env.DYD_NONINTERACTIVE || (!config.desktop && !stderr.isTTY)) {
      stderr.write('Defend Your Diff requires a human review. Use prepare-push and answer in an interactive terminal.\n');
      return expected || config.mode === 'block' ? 11 : 0;
    }
    const result = config.desktop ? await desktopReview(current, config, directory, configPath, root)
      : await answer(openTerminal(), current, config, directory);
    if (result === 0) {
      saveReceipt(reviewFile(directory, current.key));
      stderr.write('Defend Your Diff: review passed. Git can continue the push.\n');
    }
    return result === 130 || config.mode === 'block' ? result : 0;
  } catch (error) {
    stderr.write(`Defend Your Diff: ${safeDisplay(error.message)}\n`);
    return expected || config.mode === 'block' ? 12 : 0;
  }
}

main().then(code => { process.exitCode = code; }).catch(error => {
  stderr.write(`Defend Your Diff: ${safeDisplay(error.message)}\n`);
  process.exitCode = 12;
});
