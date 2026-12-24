import test from 'node:test'
import assert from 'node:assert/strict'
import { traceDecision } from '../src/traceDiagnostics.ts'

const analysis = {
  probability: .45, unknown_probability: .1, rival_dominance_ratio: 1.5, unknown_dominance_ratio: 4.5,
  thresholds: {tau_abs: .46, dom_rival: 1.65, dom_u: 1.4},
  decision_checks: {tau_abs: false, dom_rival: false, dom_u: true},
  results: [
    {model: 'gpt-6.3-astra', probability: .45},
    {model: 'gpt-6.2-astra', probability: .3},
    {model: 'other', probability: .15},
  ],
}
const report = {method: 'modeltrace', verdict: 'rejected', valid_samples: 3, planned_samples: 3, analysis}

test('explains the original three checks and limits the summary to diagnostic data', () => {
  const result = traceDecision({...report, account_name: 'private@example.com', request_id: 'private-id',
    analysis: {...analysis, diagnostics: [{text: 'private-numbers'}], raw: 'private-token'}})
  assert.deepEqual(result.rows.map(row => [row.key, row.display, row.minimum, row.passed]), [
    ['tau_abs', '45%', '46%', false],
    ['dom_rival', '1.5 倍', '1.65 倍', false],
    ['dom_u', '4.5 倍', '1.4 倍', true],
  ])
  assert.match(result.summary, /未归因.*3\/3/)
  assert.match(result.summary, /gpt-6\.3-astra 45%/)
  assert.match(result.summary, /gpt-6\.2-astra 30%/)
  assert.doesNotMatch(result.summary, /private|other/)
})

test('shows an accepted result only when all three engine conditions are present', () => {
  const result = traceDecision({...report, verdict: 'attributed', analysis: {...analysis,
    thresholds: {tau_abs: .4, dom_rival: 1.5, dom_u: 1.4},
    decision_checks: {tau_abs: true, dom_rival: true, dom_u: true},
  }})
  assert.equal(result.rows.every(row => row.passed), true)
  assert.match(result.summary, /已归因/)
  assert.doesNotMatch(result.summary, /未达标/)
})

test('honors the recorded thresholds, even if a displayed value rounds to the limit', () => {
  const result = traceDecision({...report, analysis: {...analysis, probability: .45999999,
    thresholds: {...analysis.thresholds, dom_rival: 2}}})
  assert.equal(result.rows[0].display, '< 46%')
  assert.equal(result.rows[0].passed, false)
  assert.equal(result.rows[1].minimum, '2 倍')
})

test('omits checks for incomplete samples, old reports, and partial engine output', () => {
  for (const patch of [
    {analysis: null}, {verdict: 'insufficient'}, {valid_samples: 2},
    {analysis: {...analysis, decision_checks: undefined}}, {analysis: {...analysis, thresholds: {}}},
    {analysis: {...analysis, unknown_dominance_ratio: undefined}},
    {analysis: {...analysis, results: [{model: 'a'}, {model: 'b'}]}},
  ]) assert.equal(traceDecision({...report, ...patch}), null)
})
