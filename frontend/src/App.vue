<script setup lang="ts">
import { computed, onMounted, onScopeDispose, ref, watch } from 'vue'
import { BaseButton, BaseCard, BaseSelect, BaseSegmented, BaseTable, BaseTag, BaseIconButton } from '@codex-proxy/ui'
import type { BaseTableColumn } from '@codex-proxy/ui'
import { Play, Pause, Square, RefreshCw, FlaskConical, ArrowLeft, ArrowRight, Check, Fingerprint, ShieldCheck } from '@lucide/vue'
import { api } from './api'
import type { Bootstrap, Run, RunReply, History, HistoryPage, Method } from './api'
import { accountDisplayName } from './accountDisplay'
import { formatTime, methodText, statusText, verdict, tone, reasonText } from './presentation'
import SourceUpdates from './SourceUpdates.vue'
import TraceDecision from './TraceDecision.vue'
import SchedulePanel from './SchedulePanel.vue'
import ModelSelect from './ModelSelect.vue'
import { requestModels } from './requestModels'

const preview = import.meta.env.DEV && new URLSearchParams(location.search).get('preview') === '1'
const bootstrap = ref<Bootstrap | null>(null), history = ref<History[]>([]), run = ref<Run | null>(null)
const historyLoading = ref(false), historyError = ref('')
const historyPage = ref(1), historyTotal = ref<number | null>(null), historyPageSize = ref(16)
const historyPages = computed(() => Math.ceil((historyTotal.value ?? 0) / historyPageSize.value))
const archived = ref(false)
const loading = ref(true), error = ref(''), action = ref(false), pumping = ref(false), modelsLoading = ref(false), starting = ref(false)
const account = ref(''), model = ref(''), claimed = ref(''), models = ref<string[]>([])
const method = ref<Method>('meow')
const catalog = computed(() => bootstrap.value?.catalog.methods.find(c => c.method === method.value))
const methodOptions = computed(() => bootstrap.value?.catalog.methods.map(c => ({value:c.method,label:c.label})) ?? [])
watch(method, value => { claimed.value = value === 'modeltrace' ? 'unified' : '' })
const tier = computed(() => method.value === 'modeltrace' ? 'fixed' : 'low')
const panel = ref('new')
const panels = [
  { value: 'new', label: '新建检测' },
  { value: 'history', label: '检测历史' },
  { value: 'schedule', label: '定时计划' },
  { value: 'help', label: '检测说明' },
]
const scheduleVisited = ref(false)
const reportOpen = ref(false)
function switchPanel(value: string) {
  panel.value = value
  reportOpen.value = false
  if (value === 'schedule') scheduleVisited.value = true
  if (value === 'history') void loadHistory()
}
const reportView = ref('fingerprint')
let disposed = false
let pollTimer: ReturnType<typeof setTimeout> | undefined
let polling = false, runSequence = 0, lastHistoryRefresh = 0
const count = computed(() => catalog.value?.tiers.find(t => t.id === tier.value)?.count ?? 0)
const finished = computed(() => archived.value || run.value?.status === 'completed' || run.value?.status === 'stopped')
const valid = computed(() => run.value?.attempts.filter(a => a.status === 'ok').length ?? 0)
const failures = computed(() => run.value?.attempts.filter(a => a.status === 'error').length ?? 0)
const canStart = computed(() => account.value && model.value && claimed.value && count.value > 0 && !loading.value && !modelsLoading.value && !action.value && !pumping.value && !error.value && bootstrap.value?.background_supported === true)
const lastError = computed(() => [...(run.value?.attempts ?? [])].reverse().find(a => a.status === 'error')?.error)
const traceReport = computed(() => run.value?.report.method === 'modeltrace' ? run.value.report : null)
const candidates = computed<[string, number][]>(() => {
  const report = run.value?.report
  return report?.method === 'modeltrace' ? (report.analysis?.results.slice(0,5).map(r => [r.display_name,r.probability] as [string,number]) ?? []) : Object.entries(report?.matches ?? {}).sort((a,b) => b[1]-a[1])
})
const historyColumns: BaseTableColumn<History>[] = [{key:'updated_at',label:'最近更新',kind:'datetime',format:value=>formatTime(Number(value))},{key:'account_name',label:'账号',kind:'identity',size:'xl'},{key:'method',label:'检测方法',size:'lg',format:value=>methodText(value as Method | undefined)},{key:'request_model',label:'请求模型',kind:'mono',size:'lg'},{key:'result',label:'检测结果',kind:'custom',size:'xl'},{key:'actions',label:'操作',kind:'actions'}]
const attemptColumns = [{key:'number',label:'#',kind:'index'},{key:'job_id',label:'样本',kind:'mono',size:'xl'},{key:'status',label:'状态',kind:'status'},{key:'answer',label:'回答 / 错误',kind:'custom',size:'2xl'},{key:'request_id',label:'请求 ID',kind:'mono',size:'2xl'}] satisfies BaseTableColumn[]
const attemptRows = computed(() => run.value?.attempts.map((attempt, index) => ({ ...attempt, number: index + 1, id: index })) ?? [])
const historyResult = (row: History) => row.status === 'completed' || row.status === 'stopped' ? verdict(row.report, row.status) : statusText[row.status]
const attemptStatus = (status: string) => status === 'ok' ? '有效' : status === 'pending' ? '进行中' : '异常'
const attemptTone = (status: string) => status === 'ok' ? 'success' : status === 'pending' ? 'primary' : 'warning'
const accountOptions = computed(() => bootstrap.value?.accounts.map(a => ({value:a.id,label:accountDisplayName(a)})) ?? [])

function message(cause: unknown) { return cause instanceof Error ? cause.message : String(cause) }
async function loadHistory(page = historyPage.value) {
  if (historyLoading.value) return
  historyLoading.value = true
  try {
    const result = await api<HistoryPage>('runs', undefined, page === 1 ? undefined : `page=${page}`)
    if (!disposed) {
      history.value = result.runs
      historyPage.value = result.page
      historyTotal.value = result.total
      historyPageSize.value = result.page_size
      historyError.value = ''
    }
  } catch (cause) {
    if (!disposed) historyError.value = message(cause)
  } finally {
    lastHistoryRefresh = Date.now()
    historyLoading.value = false
  }
}
async function load() {
  loading.value = true; error.value = ''
  try { bootstrap.value = await api<Bootstrap>('bootstrap'); models.value = requestModels(bootstrap.value.catalog.methods.flatMap(c => c.models.map(m => m.id))) }
  catch (cause) { error.value = message(cause) }
  finally { loading.value = false }
}
async function operate(fn: () => Promise<void>) {
  if (action.value) return
  action.value = true; runSequence++; error.value = ''
  try { await fn() } catch (cause) { error.value = message(cause) }
  finally { action.value = false }
}
async function refreshRun(id: string) {
  const sequence = runSequence
  const result = await api<RunReply>('runs/get', {id})
  if (!disposed && !action.value && sequence === runSequence && run.value?.id === id) applyRun(result)
}
function applyRun(result: RunReply) {
  run.value = result.run
  archived.value = result.archived === true
  pumping.value = result.background_running && !archived.value
}
async function poll() {
  if (disposed || polling) return
  polling = true
  try {
    if (document.visibilityState === 'visible' && !action.value && !loading.value) {
      if (panel.value === 'history' && !reportOpen.value) {
        if (historyPage.value === 1 && Date.now() - lastHistoryRefresh >= 15000) await loadHistory()
      } else if (run.value && (pumping.value || (reportOpen.value && !finished.value))) {
        await refreshRun(run.value.id)
      }
    }
  } catch (cause) { if (!disposed) error.value = `状态刷新失败：${message(cause)}；后台任务不会因此重发` }
  finally { polling = false; if (!disposed) pollTimer = setTimeout(() => { void poll() }, 3000) }
}
async function start() {
  if (!canStart.value) return
  starting.value = true
  await operate(async () => {
    applyRun(await api<RunReply>('runs/start', {method:method.value,account_id:account.value,request_model:model.value,claimed_model:claimed.value,tier:tier.value}))
    reportView.value = 'fingerprint'
    reportOpen.value = true
    await loadHistory(1)
  })
  starting.value = false
}
async function control(command: string) {
  if (!run.value || archived.value) return
  await operate(async () => { applyRun(await api<RunReply>('runs/control', {id:run.value!.id,action:command})); await loadHistory() })
}
async function openRun(id: string) {
  await operate(async () => {
    const result = await api<RunReply>('runs/get', {id})
    if (result.run.id !== run.value?.id) reportView.value = 'fingerprint'
    applyRun(result)
    reportOpen.value = true
  })
}
onMounted(() => { void load().then(() => poll()) })
onScopeDispose(() => { disposed = true; clearTimeout(pollTimer) })
</script>

<template>
  <main class="flex min-w-0 flex-col gap-5 font-sans text-cp-text">
    <div v-if="preview" class="preview-note" role="note">独立模拟预览 · 不代表真实账号的检测结果</div>
    <div class="health-toolbar">
      <BaseSegmented :model-value="panel" label="模型体检分区" :options="panels" class="health-navigation" @update:model-value="switchPanel" />
      <BaseButton v-if="run && !reportOpen && !finished" size="sm" @click="reportOpen = true">返回当前检测</BaseButton>
      <BaseIconButton v-if="panel === 'history' && !reportOpen" label="刷新检测历史" :disabled="historyLoading" @click="loadHistory()"><RefreshCw class="size-4" /></BaseIconButton>
      <BaseIconButton v-else label="刷新账号" :disabled="loading || action" @click="load"><RefreshCw class="size-4" /></BaseIconButton>
    </div>
    <div v-if="error" class="error-panel" role="alert"><strong>操作未完成</strong><p>{{ error }}</p><BaseButton size="sm" @click="error=''; run ? openRun(run.id) : load()">重新读取状态</BaseButton></div>
    <p v-if="bootstrap && !bootstrap.background_supported" class="error-panel" role="alert">此宿主不支持后台检测 v1，请先升级配套宿主。未发送任何检测请求。</p>
    <BaseCard v-show="panel === 'new' && !reportOpen">
        <template #header><div class="flex items-center gap-3"><span class="section-icon"><FlaskConical class="size-5" /></span><div><h2>新建检测</h2><p class="subtitle">使用已有账号，无需填写 API 地址或密钥</p></div></div></template>
        <template #body>
          <p v-if="loading" role="status" class="muted">正在读取宿主账号与检测基线…</p>
          <p v-else-if="bootstrap && !bootstrap.accounts.length" role="status" class="muted">请先在主项目启用 OpenAI 账号，然后刷新。</p>
          <div class="form-grid">
            <div class="field col-span-full"><label id="method-label">检测方法</label><BaseSegmented v-model="method" aria-labelledby="method-label" label="检测方法" :options="methodOptions" :disabled="loading || pumping || action" /></div>
            <div class="field"><label id="account-label">检测账号</label><BaseSelect v-model="account" aria-labelledby="account-label" :options="accountOptions" :disabled="loading || pumping" placeholder="选择已有账号" filterable /></div>
            <div class="field">
              <label id="model-label">请求模型</label>
              <ModelSelect v-model="model" label="请求模型" :models="models" :catalog="catalog" :disabled="loading || pumping" />
              <p class="muted text-cp-xs m-0">优先列出 Codex 模型。请选择账号支持的型号，也可自定义。</p>
            </div>
            <div v-if="method === 'meow'" class="field"><label id="claimed-label">对照基线</label><BaseSelect v-model="claimed" aria-labelledby="claimed-label" :options="catalog?.models.map(m=>({value:m.id,label:m.label || m.id})) ?? []" :disabled="loading || pumping" placeholder="选择要核对的模型" /></div>
          </div>
          <div class="start-row"><p class="muted text-cp-xs">{{ count }} 个样本 · 最多 {{ count + Math.ceil(count/2) }} 次请求（含重试）<br>使用账号的真实上游额度，不扣用户 Key 额度；每次仅检测一个请求。</p><BaseButton variant="primary" :disabled="!canStart" :loading="starting" @click="start"><Play class="size-4" />开始检测</BaseButton></div>
        </template>
    </BaseCard>
    <BaseCard v-if="panel === 'help' && !reportOpen">
        <template #header><div class="flex items-center gap-2"><Fingerprint class="size-5 text-cp-text-secondary" /><h2>如何理解结果</h2></div></template>
        <template #body>
          <div class="explanation"><p>这里比较的是<span class="text-cp-text font-emphasis">模型行为指纹</span>，不是智商分数，也不是模型身份认证</p><ul><li><Check class="size-4" /><span>锁定所选账号，由主服务使用其原有代理和凭据发送</span></li><li><Check class="size-4" /><span>错误、拒答和截断不算模型答错，失败后自动暂停</span></li><li><Check class="size-4" /><span>切换菜单或关闭浏览器后仍由宿主持续检测；失败暂停，手动继续</span></li></ul><div class="baseline-meta"><span>检测引擎</span><strong>{{ methodText(method) }} {{ catalog?.engine_version ?? '—' }}</strong><span>基线版本</span><strong>{{ catalog?.version ?? '—' }}</strong></div><p v-if="method === 'modeltrace'" class="text-cp-xs mb-0">ModelTrace 在有效样本齐全后判断模型归属。候选优势不足时，报告会显示未归因</p><p v-else class="text-cp-xs mb-0">Meow 使用 GPT 行为基线，检测不会自动调整账号、路由或额度</p></div>
          <SourceUpdates v-if="bootstrap" :sources="bootstrap.sources" />
        </template>
    </BaseCard>

    <SchedulePanel v-if="bootstrap && scheduleVisited" v-show="panel === 'schedule' && !reportOpen" :accounts="bootstrap.accounts" :models="models" :methods="bootstrap.catalog.methods" :scheduled-detection-supported="bootstrap.scheduled_detection_supported" :maximum-concurrent-accounts="bootstrap.maximum_concurrent_accounts" @view-report="openRun" />
    <div v-if="reportOpen && run" class="grid min-w-0 gap-3">
      <BaseButton class="justify-self-start" variant="ghost" size="sm" @click="switchPanel(panel)">
        <ArrowLeft class="size-4" />返回{{ panels.find(option => option.value === panel)?.label }}
      </BaseButton>
      <BaseCard>
      <template #header><div class="flex flex-wrap items-center justify-between gap-3"><div><div class="flex flex-wrap items-center gap-2"><h2>{{ run.account_name }}</h2><BaseTag :type="tone(run.report,run.status)">{{ pumping && run.status === 'ready' ? '后台排队中' : statusText[run.status] }}</BaseTag><BaseTag>{{ methodText(run.plan.method) }}</BaseTag><BaseTag v-if="run.scheduled">定时检测</BaseTag></div><p class="subtitle">{{ run.plan.request_model }} <span class="mx-1">→</span> {{ run.plan.method === 'modeltrace' ? '统一候选库' : run.plan.claimed_model }}</p></div><div class="flex flex-wrap gap-2"><BaseIconButton label="刷新当前任务" :disabled="action" @click="openRun(run.id)"><RefreshCw class="size-4" /></BaseIconButton><template v-if="!finished"><BaseButton v-if="pumping" size="sm" :disabled="action" @click="control('pause')"><Pause class="size-4" />当前题完成后暂停</BaseButton><BaseButton v-else-if="!run.scheduled" size="sm" variant="primary" :disabled="action" @click="control('resume')"><Play class="size-4" />继续检测</BaseButton><BaseButton size="sm" :disabled="action" @click="control('stop')"><Square class="size-3" />结束检测</BaseButton></template></div></div></template>
      <template #body>
        <div class="progress-facts"><div><span>有效样本</span><strong>{{ valid }} <small>/ {{ run.plan.jobs.length }}</small></strong></div><div><span>尝试（含中断）</span><strong>{{ run.attempts.length }} <small v-if="run.scheduled">每题最多 3 次</small><small v-else>/ {{ run.plan.jobs.length + run.plan.retry_budget }}</small></strong></div><div><span>失败 / 中断</span><strong>{{ failures }}</strong></div><div><span>检测结论</span><strong class="verdict-text">{{ verdict(run.report,run.status) }}</strong></div></div>
        <progress class="sample-progress" :value="valid" :max="run.plan.jobs.length" aria-label="有效样本进度" />
        <p v-if="archived && run.status === 'paused'" class="muted text-cp-sm">此检测已归档，可查看报告和请求明细。</p>
        <p v-else-if="pumping" role="status" class="muted text-cp-sm">宿主后台检测中，可切换菜单或关闭浏览器；暂停/结束将保留当前题的用量与结果。</p>
        <p v-else-if="!finished && run.scheduled" class="muted text-cp-sm">定时检测由后台逐题执行；暂停后请在定时计划中勾选恢复并保存。</p><p v-else-if="!finished" class="muted text-cp-sm">后台检测已暂停或中断。点击“继续检测”后由宿主续测；未知结果会计入尝试预算。</p>
        <p v-if="lastError" class="sample-error" role="status">最近一次异常：{{ lastError }}</p>
        <div class="flex flex-wrap justify-between items-center gap-3 mt-5 mb-4"><BaseSegmented v-model="reportView" label="报告视图" :options="[{value:'fingerprint',label:'指纹报告'},{value:'samples',label:'请求明细'}]" /><span class="muted text-cp-xs">{{ formatTime(run.updated_at) }} 更新 · {{ run.key_name }}</span></div>
        <div v-if="reportView === 'fingerprint'" class="report-grid">
          <div><p class="text-cp-sm font-emphasis mt-0">{{ traceReport ? '前 5 候选 · 模型归因概率' : '候选相对匹配度' }} <span class="muted font-normal">（不是正确率）</span></p><p v-if="!candidates.length" class="muted">还没有有效样本</p><div v-for="[name,value] in candidates" :key="name" class="candidate"><div class="flex justify-between gap-3 text-cp-sm"><span class="break-all">{{ name === 'other_known_external' ? '其他 / 未建模行为' : name }}</span><span class="font-mono">{{ (value*100).toFixed(1) }}%</span></div><div class="candidate-track"><div :style="{width:`${Math.max(0,Math.min(100,value*100))}%`}" /></div><p v-if="run.report.method !== 'modeltrace'" class="muted text-cp-xs mt-1 mb-0">判定阈值 {{ ((run.report.thresholds[name] ?? 0)*100).toFixed(1) }}%</p></div><div v-if="traceReport?.analysis" class="baseline-meta"><template v-if="traceReport.analysis.unknown_probability != null"><span>库外概率</span><strong>{{ (traceReport.analysis.unknown_probability * 100).toFixed(1) }}%</strong></template><template v-for="family in traceReport.analysis.family_probabilities" :key="family.family"><span>{{ family.display_name }} 家族</span><strong>{{ (family.probability*100).toFixed(1) }}%</strong></template></div></div>
          <div class="report-note"><ShieldCheck class="size-5 mb-3 text-cp-text-secondary" /><strong>{{ verdict(run.report,run.status) }}</strong><p v-if="run.report.reasons.length">{{ run.report.reasons.map(r=>reasonText[r] || r).join('，') }}</p><p v-if="traceReport?.verdict === 'rejected'">{{ traceReport.analysis?.reject_reason_zh || '候选优势未达到归因阈值' }}</p><TraceDecision v-if="finished && traceReport" :key="run.id" :report="traceReport" /><p v-if="traceReport">报告基于本次回答及冻结的候选库，供比较模型行为</p><p v-else-if="!run.report.reasons.length">结果仅针对本次账号、请求模型与冻结的基线，建议同条件复测后再判断是否存在持续偏移</p><p>请求模型可能经过主项目的模型映射或中间件，报告反映这条实际链路的行为</p><p class="text-cp-xs mb-1">{{ methodText(run.plan.method) }} · {{ run.plan.version }} · 冻结基线 SHA-256</p><code class="baseline-hash">{{ run.plan.hash }}</code></div>
        </div>
        <template v-else>
          <div class="desktop-records">
            <BaseTable :columns="attemptColumns" :rows="attemptRows" empty-text="尚未发起检测请求">
              <template #status="{ row }"><BaseTag :type="attemptTone(row.status)">{{ attemptStatus(row.status) }}</BaseTag></template>
              <template #answer="{ row }"><span class="sample-answer">{{ row.error || row.answer || '—' }}{{ row.answer_truncated ? '（展示已截短，评分使用完整回答）' : '' }}</span></template>
            </BaseTable>
          </div>
          <div class="mobile-records">
            <p v-if="!attemptRows.length" class="muted">尚未发起检测请求</p>
            <article v-for="row in attemptRows" :key="row.id" class="health-record">
              <header><strong>样本 {{ row.number }}</strong><BaseTag :type="attemptTone(row.status)">{{ attemptStatus(row.status) }}</BaseTag></header>
              <dl>
                <div><dt>样本 ID</dt><dd class="font-mono">{{ row.job_id }}</dd></div>
                <div v-if="row.request_id"><dt>请求 ID</dt><dd class="font-mono">{{ row.request_id }}</dd></div>
                <div v-if="row.error || row.answer" class="health-record-wide"><dt>{{ row.error ? '错误' : '回答' }}</dt><dd class="sample-answer">{{ row.error || row.answer }}{{ row.answer_truncated ? '（展示已截短）' : '' }}</dd></div>
              </dl>
            </article>
          </div>
        </template>
      </template>
      </BaseCard>
    </div>
    <BaseCard v-if="panel === 'history' && !reportOpen">
      <template #header>
        <div class="flex flex-wrap items-center justify-between gap-2">
          <h2>检测历史</h2>
          <span v-if="historyTotal !== null" class="muted text-cp-sm" role="status">共 {{ historyTotal }} 条</span>
        </div>
      </template>
      <template #body>
        <p v-if="historyError" class="sample-error" role="alert">读取检测历史失败：{{ historyError }}</p>
        <div v-if="!historyError || history.length" class="desktop-records history-records">
          <BaseTable :columns="historyColumns" :rows="history" :loading="historyLoading && !history.length" density="compact" empty-text="还没有检测记录">
            <template #result="{ row }"><BaseTag :type="tone(row.report,row.status)">{{ historyResult(row) }}</BaseTag></template>
            <template #actions="{ row }"><BaseIconButton :label="'查看 ' + row.account_name + ' 的检测报告'" :disabled="action" @click="openRun(row.id)"><ArrowRight class="size-4" /></BaseIconButton></template>
          </BaseTable>
        </div>
        <div class="mobile-records" :aria-busy="historyLoading">
          <p v-if="!history.length && !historyError" class="muted">{{ historyLoading ? '正在读取检测记录…' : '还没有检测记录' }}</p>
          <article v-for="row in history" :key="row.id" class="health-record">
            <header><strong>{{ row.account_name }}</strong><BaseTag :type="tone(row.report,row.status)">{{ historyResult(row) }}</BaseTag></header>
            <dl>
              <div><dt>请求模型</dt><dd class="font-mono">{{ row.request_model }}</dd></div>
              <div><dt>检测方法</dt><dd>{{ methodText(row.method) }}</dd></div>
              <div><dt>最近更新</dt><dd>{{ formatTime(row.updated_at) }}</dd></div>
            </dl>
            <footer><BaseButton size="sm" :disabled="action" :aria-label="'查看 ' + row.account_name + ' 的检测报告'" @click="openRun(row.id)">查看报告 <ArrowRight class="size-4" /></BaseButton></footer>
          </article>
        </div>
        <nav v-if="historyPages > 1" class="flex flex-wrap items-center justify-end gap-2 pt-3" aria-label="检测历史分页">
          <BaseButton size="sm" :disabled="historyLoading || historyPage === 1" @click="loadHistory(historyPage - 1)">上一页</BaseButton>
          <span class="muted text-cp-sm" aria-live="polite">{{ historyPage }} / {{ historyPages }}</span>
          <BaseButton size="sm" :disabled="historyLoading || historyPage >= historyPages" @click="loadHistory(historyPage + 1)">下一页</BaseButton>
        </nav>
      </template>
    </BaseCard>
  </main>
</template>
