import assert from 'node:assert/strict'
import test from 'node:test'
import { requestModels } from '../src/requestModels.ts'

test('visible Codex models are requestable even if a detector has no matching baseline', () => {
  const choices = requestModels([])
  assert.deepEqual(choices.slice(0, 3), ['gpt-6.3-astra', 'gpt-6.2-sol', 'gpt-6.2-astra'])
  assert.ok(choices.includes('gpt-6.1-terra'))
  assert.equal(choices.length, 12)
  assert.ok(!choices.includes('codex-auto-review'))
})

test('both selectors retain additional models without changing or duplicating detector baselines', () => {
  const baselines = Object.freeze(['gpt-6-astra', 'gpt-6.2-sol', 'gpt-5.4', 'claude-sonnet-5', 'gpt-5.4'])
  assert.deepEqual(requestModels(baselines), [...requestModels([]), 'gpt-5.4', 'claude-sonnet-5'])
  assert.ok(!baselines.includes('gpt-6.3-astra'))
})
