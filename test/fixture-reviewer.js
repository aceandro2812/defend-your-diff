import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';

const { task, data, instruction } = JSON.parse(readFileSync(0, 'utf8'));
if (task === 'generate') {
  assert.match(instruction, /intended behavior for concrete scenarios/);
  assert.match(instruction, /Former behavior|former behavior/);
} else if (task === 'grade') {
  assert.match(instruction, /semantically equivalent answers in ordinary language/);
  assert.match(instruction, /conditions and outcomes/);
}
const portQuestion = 'Should a missing port setting behave the same as one supplied empty?';
const portRubric = ['A missing setting uses port 8080.', 'An explicitly empty setting causes a configuration error.'];
if (task === 'requirements') {
  assert.match(instruction, /intended behavior/);
  const excerpt = data.excerpts[0];
  const section = data.requirements.find(section => section.text.includes('REQ-17'));
  assert.ok(section);
  const drift = /\+[^\n]*return 8080;/.test(excerpt.text);
  console.log(JSON.stringify({
    questions: [{ excerpt: excerpt.id, requirement: section.id, prompt: portQuestion, rubric: portRubric }],
    findings: drift ? [{
      requirement: section.id, excerpt: excerpt.id, kind: 'drift',
      expected: 'An empty setting must cause a configuration error.',
      detail: 'The changed code returns 8080 for an empty setting.',
      next: 'Distinguish empty from missing input.',
    }] : [],
  }));
  process.exit(0);
}
const file = data.excerpts?.[0]?.file ?? '';
const portExample = file === 'port.md' || file.endsWith(' b/port.md');
const questions = [
  portExample
    ? { excerpt: data.excerpts[0].id, prompt: portQuestion, rubric: portRubric }
    : { excerpt: data.excerpts?.[0]?.id, prompt: 'What happens on empty input?', rubric: ['Returns zero'] },
];
if (!portExample) {
  questions.push({ excerpt: data.excerpts?.[0]?.id, prompt: 'What does the caller receive on valid input?', rubric: ['A count'] });
}
const passed = /^(returns zero|a count)$/i.test(data.answer ?? '');
const assessments = data.question?.prompt === portQuestion
  ? [
      /absent|missing/i.test(data.answer) && /8080/.test(data.answer),
      /blank|empty/i.test(data.answer) && /rejects|error/i.test(data.answer),
    ]
  : [passed];
const clarify = data.spoken === true && /implicit(?:ly)?/i.test(data.answer ?? '')
  && !/someone sets it blank/i.test(data.answer ?? '') && assessments.some(value => !value);
if (data.spoken) assert.match(instruction, /plausible recognition slips/);
console.log(JSON.stringify(task === 'generate' ? { questions } : {
  assessments,
  ...(data.spoken ? { clarify } : {}),
  feedback: clarify ? 'What happens if someone supplies a blank value?'
    : assessments.every(Boolean) ? 'Covers the required behavior.' : 'Explain the missing outcome.',
}));
