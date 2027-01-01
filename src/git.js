import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { reviewPolicyVersion } from './reviewer.js';

export function git(...args) {
  const networkCommand = args[0] === 'ls-remote' || args[0] === 'push';
  try {
    return execFileSync('git', args, {
      encoding: 'utf8', timeout: networkCommand ? 120000 : 15000, maxBuffer: 2 * 1024 * 1024,
      stdio: ['ignore', 'pipe', 'pipe'],
      env: { ...process.env, GIT_TERMINAL_PROMPT: '0' },
    }).trimEnd();
  } catch (error) {
    const failure = new Error(`Git ${args[0]} failed. Check the repository, remote access, and hook output.`);
    failure.status = error.status;
    throw failure;
  }
}

export function commit(revision) {
  return git('rev-parse', '--verify', '--end-of-options', revision + '^{commit}');
}

export function snapshot(updates, remoteUrl, baseRef, reviewer) {
  const active = updates.filter(({ head, ref }) => ref.startsWith('refs/heads/') && !/^0+$/.test(head));
  if (updates.some(({ ref }) => !ref.startsWith('refs/heads/') && !ref.startsWith('refs/tags/'))) {
    throw new Error('Unsupported destination ref.');
  }
  if (active.length === 0) return null;
  if (active.length !== 1) throw new Error('Review one outgoing branch at a time.');
  const { head, old, ref } = active[0];
  let base;
  if (/^0+$/.test(old)) {
    base = git('merge-base', head, commit(baseRef));
  } else {
    try {
      base = commit(old);
    } catch {
      throw new Error(`Remote commit ${old.slice(0, 12)} for ${ref} is unavailable locally. Fetch the destination branch, then retry the review.`);
    }
  }
  const patch = git('-c', 'core.quotePath=true', 'diff', '--no-ext-diff', '--no-textconv',
    '--no-color', '--unified=4', base, head, '--');
  const hunks = [];
  let file = '';
  let hunk;
  for (const line of patch.split('\n')) {
    if (line.startsWith('diff --git ')) {
      file = line;
      hunk = undefined;
    } else if (line.startsWith('@@ ')) {
      hunk = { id: hunks.length + 1, file, text: line };
      hunks.push(hunk);
    } else if (hunk) {
      hunk.text += '\n' + line;
    }
  }
  let bytes = 0;
  const excerpts = hunks.filter(hunk => {
    const size = Buffer.byteLength(JSON.stringify(hunk));
    if (size > 6000 || bytes + size > 24000) return false;
    bytes += size;
    return true;
  }).slice(0, 24);
  if (hunks.length === 0) return null;
  if (excerpts.length === 0) throw new Error('Outgoing text exceeds the review budget.');
  const key = createHash('sha256').update(JSON.stringify([reviewPolicyVersion, remoteUrl, ref, old, base, head, reviewer])).digest('hex');
  return { key, head, base, ref, excerpts, totalHunks: hunks.length };
}

export function parseUpdates(input) {
  return input.trim().split(/\r?\n/).filter(Boolean).map(line => {
    const [, head, ref, old, extra] = line.split(' ');
    if (extra !== undefined || !ref || ![head, old].every(oid => /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/.test(oid ?? ''))) {
      throw new Error('Invalid pre-push update.');
    }
    return { head, ref, old };
  });
}

export function pushUrl(remote) {
  const urls = git('remote', 'get-url', '--push', '--all', '--', remote).split(/\r?\n/);
  if (urls.length !== 1 || !urls[0] || urls[0].startsWith('-')) {
    throw new Error('Choose a named remote with exactly one push URL.');
  }
  return urls[0];
}

export function advertisedOld(url, ref, head) {
  const response = git('ls-remote', '--refs', '--', url, ref);
  if (!response) return '0'.repeat(head.length);
  const [oid, matchedRef, extra] = response.split('\t');
  if (matchedRef !== ref || extra !== undefined || oid.length !== head.length || !/^[a-f0-9]+$/.test(oid)) {
    throw new Error('Remote returned an unexpected destination ref.');
  }
  return oid;
}
