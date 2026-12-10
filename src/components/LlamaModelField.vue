<script setup lang="ts">
import { useId } from "vue";

defineProps<{
  label: string;
  path: string;
  placeholder: string;
  choosing: boolean;
  disabled: boolean;
  clearable?: boolean;
  error?: string;
}>();
defineEmits<{ choose: []; clear: [] }>();
const labelId = useId();
</script>

<template>
  <div class="model-field" role="group" :aria-labelledby="labelId">
    <span :id="labelId">{{ label }}</span>
    <div class="model-picker">
      <span class="model-path" :title="path">{{ path || placeholder }}</span>
      <div class="model-actions">
        <button v-if="clearable && path" type="button" class="text-button" :disabled="disabled" @click="$emit('clear')">
          清除
        </button>
        <button type="button" class="button secondary compact" :disabled="disabled" @click="$emit('choose')">
          {{ choosing ? "选择中…" : path ? "更换模型" : "选择模型" }}
        </button>
      </div>
    </div>
    <p v-if="error" class="inline-error" role="alert">{{ error }}</p>
  </div>
</template>

<style scoped>
.model-field { display: grid; gap: 7px; color: var(--muted); font-size: 13px; }
.model-picker { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; padding: 8px 9px 8px 12px; border: 1px dashed var(--line-strong); border-radius: 8px; }
.model-path { flex: 1; min-width: min(100%, 11ch); overflow-wrap: anywhere; }
.model-actions { margin-inline-start: auto; display: flex; align-items: center; gap: 8px; }
.model-actions button { flex-shrink: 0; }
</style>
