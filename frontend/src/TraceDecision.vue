<script setup lang="ts">
import { computed, ref } from 'vue'
import { BaseButton, BaseTag } from '@codex-proxy/ui'
import { Copy } from '@lucide/vue'
import type { ModelTraceReport } from './api'
import { traceDecision } from './traceDiagnostics'

const props = defineProps<{ report: ModelTraceReport }>()
const decision = computed(() => traceDecision(props.report))
const text = ref<HTMLTextAreaElement>()
const copyState = ref<'idle' | 'copied' | 'manual'>('idle')

function copySummary() {
  if (!text.value) return
  const previous = document.activeElement
  text.value.focus({ preventScroll: true })
  text.value.select()
  // 与来源地址复制保持一致，兼容宿主限制剪贴板权限的 iframe。
  try { copyState.value = document.execCommand('copy') ? 'copied' : 'manual' }
  catch { copyState.value = 'manual' }
  if (copyState.value === 'copied' && previous instanceof HTMLElement) previous.focus({ preventScroll: true })
}
</script>

<template>
  <section v-if="decision" class="trace-decision" aria-label="归因条件">
    <div class="decision-heading">
      <strong>归因条件</strong>
      <BaseButton variant="ghost" size="sm" @click="copySummary">
        <template #icon><Copy class="size-3.5" /></template>复制诊断摘要
      </BaseButton>
    </div>
    <p v-if="copyState !== 'idle'" role="status" class="copy-note">
      {{ copyState === 'copied' ? '摘要已复制' : '摘要已选中，请手动复制' }}
    </p>
    <textarea ref="text" aria-label="诊断摘要" :value="decision.summary" readonly spellcheck="false"
      :class="{ 'sr-only': copyState !== 'manual' }" :tabindex="copyState === 'manual' ? 0 : -1"
      @click="text?.select()" />
    <dl>
      <div v-for="row in decision.rows" :key="row.key" class="condition">
        <dt>{{ row.label }}</dt>
        <dd>
          <strong>{{ row.display }}</strong><span>最低 {{ row.minimum }}</span>
          <BaseTag :type="row.passed ? 'success' : 'warning'">{{ row.passed ? '达标' : '未达标' }}</BaseTag>
        </dd>
      </div>
    </dl>
  </section>
</template>

<style scoped>
.trace-decision { container-type: inline-size; margin: .85rem 0 .65rem; font-size: .8125rem; }
.decision-heading, .condition, dd { display: flex; flex-wrap: wrap; align-items: center; gap: .25rem .625rem; }
.decision-heading, .condition { justify-content: space-between; }
strong, dt { color: var(--cp-color-text); }
dl, dd, .copy-note { margin: 0; }
.condition { padding: .55rem 0; border-bottom: 1px solid var(--cp-color-border-secondary); }
dd { font-variant-numeric: tabular-nums; }
dd span { font-size: .75rem; }
dd strong { overflow-wrap: anywhere; }
textarea:not(.sr-only) { box-sizing: border-box; width: 100%; height: 9rem; margin-top: .5rem; padding: .5rem; color: inherit; background: transparent; border: 1px solid var(--cp-color-border-secondary); border-radius: var(--cp-border-radius-sm); }
@container (max-width: 22rem) {
  dt, dd { width: 100%; }
  dd { justify-content: space-between; }
}
</style>
