<script setup lang="ts">
import { computed, ref } from 'vue'
import { BaseInput, BaseSelect } from '@codex-proxy/ui'
import type { MethodCatalog } from './api'
const props = defineProps<{ models: string[]; label: string; catalog?: MethodCatalog; disabled?: boolean }>()
const model = defineModel<string>({ required: true })
const missingBaseline = computed(() => model.value.trim() && props.catalog &&
  !props.catalog.models.some(entry => entry.id === model.value.trim()))
const custom = ref(false)
const customValue = '__custom_model__'
const options = computed(() => [
  ...[...new Set(props.models)].map(value => ({ value, label: value })),
  { value: customValue, label: '自定义模型…' },
])
const selection = computed({
  get: () => (!model.value && custom.value) || (model.value && !props.models.includes(model.value)) ? customValue : model.value,
  set: (value: string) => { custom.value = value === customValue; model.value = custom.value ? '' : value },
})
</script>
<template>
  <div class="field">
    <BaseSelect v-model="selection" :aria-label="label" :options="options" :disabled="disabled" filterable placeholder="选择请求模型" />
    <BaseInput v-if="selection === customValue" v-model="model" :aria-label="`${label}（自定义）`" :disabled="disabled" maxlength="128" placeholder="填写完整模型 ID" />
    <p v-if="missingBaseline" role="status" class="muted text-cp-xs m-0">
      {{ catalog?.method === 'modeltrace'
        ? 'ModelTrace 暂无该模型的指纹，只能与现有候选对比，无法直接确认该型号。'
        : 'Meow 暂无同名基线，请选择要对比的已有基线。' }}
    </p>
  </div>
</template>
