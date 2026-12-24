import type { ModelTraceReport, TraceCondition } from './api'

function formatScore(key: TraceCondition, value: number) {
  if (key === 'tau_abs') return `${Number((value * 100).toFixed(3))}%`
  const ratio = value >= 100000 ? value.toExponential(2) : Number(value.toFixed(3))
  return `${ratio} 倍`
}

// 只展示评分器给出的最终判定。旧报告和部分样本不套用新版阈值。
export function traceDecision(report: ModelTraceReport) {
  const analysis = report.analysis
  if (!analysis || report.verdict === 'insufficient' || report.valid_samples !== report.planned_samples ||
      report.valid_samples !== 3) return null
  const { decision_checks: passed, thresholds, results, unknown_probability } = analysis
  if (!passed || !thresholds || results.length < 2 ||
      typeof unknown_probability !== 'number' || !Number.isFinite(unknown_probability) ||
      results.slice(0, 2).some(r => !Number.isFinite(r.probability))) return null

  const metrics: [TraceCondition, string, number | undefined][] = [
    ['tau_abs', '首选概率', analysis.probability],
    ['dom_rival', '首选与次选之比', analysis.rival_dominance_ratio],
    ['dom_u', '首选与未知来源之比', analysis.unknown_dominance_ratio],
  ]
  const rows = []
  for (const [key, label, value] of metrics) {
    if (typeof value !== 'number' || !Number.isFinite(value) || !Number.isFinite(thresholds[key]) ||
        typeof passed[key] !== 'boolean') return null
    const minimum = formatScore(key, thresholds[key])
    const actual = formatScore(key, value)
    // 舍入可能使略低于门槛的读数与门槛相同。
    const display = !passed[key] && actual === minimum ? `< ${minimum}` : actual
    rows.push({ key, label, display, minimum, passed: passed[key] })
  }

  // 摘要逐项选取候选和统计值，不复制任务、账号、模型请求或原始回答。
  const summary = [
    `ModelTrace · ${report.verdict === 'attributed' ? '已归因' : '未归因'} · 有效样本 ${report.valid_samples}/${report.planned_samples}`,
    ...results.slice(0, 2).map(({model, probability}, index) =>
      `${index === 0 ? '首选' : '次选'} ${model} ${formatScore('tau_abs', probability)}`),
    `未知来源 ${formatScore('tau_abs', unknown_probability)}`,
    ...rows.map(row => `${row.label} ${row.display}（最低 ${row.minimum}，${row.passed ? '达标' : '未达标'}）`),
  ].join('\n')
  return { rows, summary }
}
