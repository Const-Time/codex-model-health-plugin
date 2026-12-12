import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import ts from 'typescript'

const source=readFileSync(new URL('../src/presentation.ts',import.meta.url),'utf8')
const {outputText}=ts.transpileModule(source,{compilerOptions:{module:ts.ModuleKind.ESNext,target:ts.ScriptTarget.ES2024}})
const {verdict,tone,methodText}=await import(`data:text/javascript;base64,${Buffer.from(outputText).toString('base64')}`)
test('partial results never claim completed identity verification',()=>{for (const status of ['ready','running','paused']) {assert.equal(verdict({verdict:'match'},status),'检测尚未结束');assert.equal(tone({verdict:'mismatch'},status),'primary')}})
test('insufficient samples are distinct from mismatch',()=>{assert.equal(verdict({verdict:'insufficient'},'completed'),'证据不足');assert.equal(verdict({verdict:'mismatch'},'completed'),'行为偏离所选基线')})
test('legacy reports remain Meow and methods are distinguishable',()=>{assert.equal(methodText(),'Meow');assert.equal(methodText('modeltrace'),'ModelTrace')})
test('ModelTrace reports relative attribution not identity verification',()=>{const r={method:'modeltrace',verdict:'attributed',analysis:{prediction_name:'candidate'}};assert.equal(verdict(r,'completed'),'更接近 candidate');assert.equal(tone(r,'completed'),'primary');assert.equal(verdict(r,'ready'),'检测尚未结束');assert.equal(verdict({...r,verdict:'insufficient'},'stopped'),'证据不足')})
test('ModelTrace v6 only presents an attribution when the engine accepts it', () => {
  const report = {method:'modeltrace', verdict:'rejected', analysis:{prediction_name:'top candidate'}}
  assert.equal(verdict(report, 'completed'), '未归因')
  assert.equal(tone(report, 'completed'), 'warning')
  assert.equal(verdict({...report, verdict:'attributed', analysis:{...report.analysis, accepted_model_name:'accepted'}}, 'completed'), '更接近 accepted')
})
