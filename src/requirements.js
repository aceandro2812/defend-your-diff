import { createHash } from 'node:crypto';
import { mkdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { isAbsolute, join, relative, resolve } from 'node:path';
import { git } from './git.js';

const maxBytes = 24_000;
const maxSections = 32;

export function requirementPath(path, root) {
  if (typeof path !== 'string' || /[\x00-\x1f\x7f]/.test(path)) {
    throw new Error('Choose a Markdown file inside this repository.');
  }
  const result = relative(root, resolve(root, path)).split(process.platform === 'win32' ? '\\' : '/').join('/');
  if (!/\.md$/i.test(result) || result === '..' || result.startsWith('../') || isAbsolute(result)) {
    throw new Error('Choose a Markdown file inside this repository.');
  }
  return result;
}

function blobOid(commit, path) {
  const entry = git('ls-tree', '-z', commit, '--', ':(literal)' + path);
  const match = /^100(?:644|755) blob ([a-f0-9]{40,64})\t/.exec(entry);
  return match?.[1];
}

function sections(markdown) {
  const result = [{ heading: 'Document', start: 1, end: 1, lines: [] }];
  let fence;
  for (const [offset, line] of markdown.split(/\r?\n/).entries()) {
    const marker = /^ {0,3}(`{3,}|~{3,})/.exec(line)?.[1];
    const heading = !fence && /^ {0,3}#{1,6}\s+(.+)/.exec(line)?.[1];
    if (heading) result.push({ heading, start: offset + 1, end: offset + 1, lines: [] });
    if (marker && !fence) fence = marker;
    else if (marker && marker[0] === fence[0] && marker.length >= fence.length) fence = undefined;
    const section = result.at(-1);
    section.lines.push(line);
    section.end = offset + 1;
  }
  const populated = result.filter(section => section.lines.some(line => line.trim()));
  if (!populated.length || populated.length > maxSections) {
    throw new Error('The requirement file must contain between 1 and 32 sections. Choose a smaller document.');
  }
  return populated.map(({ heading, start, end, lines }) => ({
    id: 'L' + start, heading, start, end, text: lines.join('\n'),
  }));
}

export function withRequirements(snapshot, config, root) {
  if (!snapshot) return null;
  let requirements;
  if (config.requirements) {
    const path = requirementPath(config.requirements, root);
    const oid = blobOid(snapshot.head, path);
    if (!oid) throw new Error(`Commit ${path} as a regular Markdown file before pushing, or choose a different requirements file.`);
    if (Number(git('cat-file', '-s', oid)) > maxBytes) {
      throw new Error(`Requirements file ${path} exceeds 24 KB. Choose a smaller document.`);
    }
    const markdown = git('cat-file', 'blob', oid);
    if (/[\x00\ufffd]/.test(markdown)) throw new Error('Requirements must be UTF-8 Markdown.');
    const parsed = sections(markdown);
    const previous = blobOid(snapshot.base, path);
    const changed = previous !== oid;
    const preview = changed ? git('diff', '--no-ext-diff', '--no-textconv', '--no-color',
      snapshot.base, snapshot.head, '--', ':(literal)' + path).slice(0, 8000) : undefined;
    requirements = { path, oid, changed, sections: parsed, preview };
  }
  const baseKey = snapshot.baseKey ?? snapshot.key;
  const key = createHash('sha256').update(JSON.stringify([
    baseKey, config.mode, requirements?.path, requirements?.oid, requirements?.sections.map(section => section.id),
  ])).digest('hex');
  return { ...snapshot, baseKey, key, requirements };
}

const printable = value => String(value).replace(/[\x00-\x1f\x7f]/g, ' ')
  .replace(/[\\`*_{}\[\]<>!]/g, '\\$&');

export function saveDriftReport(directory, current, findings) {
  if (!findings.length) return;
  const folder = join(directory, 'reports');
  mkdirSync(folder, { recursive: true, mode: 0o700 });
  const output = join(folder, current.key + '.md');
  const spec = current.requirements;
  const header = [
    '# Defend Your Diff review report', '',
    `- Destination: ${printable(current.ref)}`,
    `- Outgoing commit: ${current.head}`,
    `- Base commit: ${current.base}`,
    `- Requirements: ${spec ? printable(spec.path) + ' (' + spec.sections.length + ' sections)' : 'None selected'}`,
    `- Evidence: ${current.excerpts.length} of ${current.totalHunks} changed hunks reviewed`, '',
    'Findings are limited to the requirements and diff evidence reviewed.', '',
  ];
  for (const finding of findings) {
    const section = spec?.sections.find(section => section.id === finding.requirement);
    const hunk = current.excerpts.find(hunk => hunk.id === finding.excerpt);
    header.push(`## ${finding.title}`, '');
    if (section) header.push(`- Requirement: ${printable(spec.path)}:${section.start}–${section.end} · ${printable(section.heading)}`);
    if (hunk) header.push(`- Changed evidence: ${printable(hunk.file.trimStart().replace(/^diff --git /, ''))} · ${printable(hunk.text.split('\n')[0])}`);
    if (finding.expected) header.push(`- Expected: ${printable(finding.expected)}`);
    header.push(`- Finding: ${printable(finding.detail)}`, `- Next step: ${printable(finding.next)}`, '');
  }
  const temporary = output + '.' + process.pid;
  try {
    writeFileSync(temporary, header.join('\n'), { mode: 0o600 });
    renameSync(temporary, output);
  } finally {
    rmSync(temporary, { force: true });
  }
  return output;
}
