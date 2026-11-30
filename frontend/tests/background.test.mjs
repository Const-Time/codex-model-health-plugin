import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'
import ts from 'typescript'
import { requestModels } from '../src/requestModels.ts'

function view(request) {
  let dispose, scheduled, cleared = false
  const calls = []
  const document = { visibilityState: 'visible' }
  const activeRun = { id: '0-1', status: 'ready', attempts: [], plan: {}, report: {} }
  const api = async (path, data, query) => {
    calls.push({path, data, query})
    if (request) return request(path, data, query)
    if (path === 'runs') return historyPage([])
    assert.notEqual(path, 'runs/step', 'the page must never drive paid requests')
    return {run: activeRun, background_running: path !== 'runs/control'}
  }
  const modules = {
    vue: { ref: value => ({value}), computed: read => ({get value() {return read()}}), watch: () => {}, onMounted: () => {}, onScopeDispose: fn => {dispose = fn} },
    './requestModels': {requestModels}, './api': {api}, '@codex-proxy/ui': {}, '@lucide/vue': {}, './accountDisplay': {}, './presentation': {}, './SourceUpdates.vue': {},
  }
  let source = readFileSync(new URL('../src/App.vue', import.meta.url), 'utf8').split('<script setup lang="ts">')[1].split('</script>')[0]
  source = source.replace('import.meta.env.DEV', 'false') + '\nexport {poll, start, control, openRun, run, loading, pumping, account, model, claimed, bootstrap, reportOpen, switchPanel, history, historyError, historyTotal, loadHistory}'
  const context = { exports: {}, document, Error, require: name => {assert(name in modules, name);return modules[name]}, setTimeout: fn => {scheduled = fn; return 1}, clearTimeout: () => {cleared = true} }
  runInNewContext(ts.transpileModule(source, {compilerOptions: {module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022}}).outputText, context)
  return { ...context.exports, calls, document, activeRun, dispose: () => dispose(), scheduled: () => scheduled, cleared: () => cleared }
}

function historyPage(runs, total = runs.length, page = 1) {
  return { runs, total, page, page_size: 16 }
}

test('start enqueues once; polling and disposal never issue step/pause requests', async () => {
  const v = view()
  v.loading.value = false
  await v.start()
  assert.equal(v.calls.length, 0)
  v.bootstrap.value = { background_supported: true, catalog: { methods: [{ method: 'meow', tiers: [{ id: 'low', count: 32 }] }] } }
  v.account.value = 'account-1'
  v.model.value = 'gpt-6-astra'
  v.claimed.value = 'gpt-6-astra'
  await v.start()
  assert.equal(v.calls.filter(c => c.path === 'runs/start').length, 1)
  assert.equal(v.calls.find(c => c.path === 'runs/start').data.tier, 'low')
  assert.equal(v.reportOpen.value, true)
  assert.equal(v.pumping.value, true)
  await v.poll()
  assert(v.calls.some(c => c.path === 'runs/get'))
  const count = v.calls.length
  v.dispose()
  await v.poll()
  assert.equal(v.calls.length, count)
  assert(v.cleared())
  assert(!v.calls.some(c => c.path === 'runs/control'))
})

test('entering history immediately lists scheduled runs independently of a stale report', async () => {
  let pending
  const saved = Array.from({length: 5}, (_, index) => ({id: `${index}-1`, status: 'completed'}))
  const v = view(path => {
    assert.equal(path, 'runs')
    return new Promise(resolve => { pending = resolve })
  })
  v.loading.value = false
  v.run.value = { id: 'expired-id' }
  v.pumping.value = true
  v.switchPanel('history')
  assert.equal(v.calls.length, 1)
  await v.poll()
  assert.equal(v.calls.length, 1, 'do not duplicate the pending history read or request the stale report')
  pending(historyPage(saved))
  await new Promise(setImmediate)
  assert.deepEqual(v.history.value, saved)
  v.dispose()
})

test('a failed history refresh retains the previously loaded rows and clears the error on retry', async () => {
  let fails = false
  const saved = [{id: '0-1', status: 'completed'}]
  const v = view(async path => {
    assert.equal(path, 'runs')
    if (fails) throw new Error('history unavailable')
    return historyPage(saved)
  })
  await v.loadHistory()
  fails = true
  await v.loadHistory()
  assert.deepEqual(v.history.value, saved)
  assert.equal(v.historyError.value, 'history unavailable')
  fails = false
  await v.loadHistory()
  assert.equal(v.historyError.value, '')
  v.dispose()
})

test('the history count spans pages and returning from an archived report keeps the selected page', async () => {
  const recent = Array.from({length: 16}, (_, index) => ({id: `${index}-2`, status: 'completed'}))
  const older = [{id: '0-1', status: 'paused', scheduled: true}]
  const v = view(async (path, data, query) => {
    if (path === 'runs') return query === 'page=2' ? historyPage(older, 17, 2) : historyPage(recent, 17)
    assert.equal(path, 'runs/get')
    assert.equal(data.id, older[0].id)
    return {run: older[0], background_running: false, archived: true}
  })
  await v.loadHistory()
  assert.equal(v.historyTotal.value, 17)
  assert.deepEqual(v.history.value, recent)
  await v.loadHistory(2)
  assert.deepEqual(v.history.value, older)
  await v.openRun(older[0].id)
  await v.control('stop')
  v.switchPanel('history')
  await new Promise(setImmediate)
  assert.equal(v.calls.at(-1).query, 'page=2')
  assert.deepEqual(v.history.value, older)
  v.dispose()
})

test('hidden pages stop reads, not jobs; pause is explicit and never retried', async () => {
  const v = view()
  v.loading.value = false
  await v.openRun('0-1')
  v.document.visibilityState = 'hidden'
  const count = v.calls.length
  await v.poll()
  assert.equal(v.calls.length, count)
  await v.control('pause')
  assert.equal(v.calls.filter(c => c.path === 'runs/control').length, 1)
  assert.equal(v.calls.find(c => c.path === 'runs/control').data.action, 'pause')
  v.dispose()
})
