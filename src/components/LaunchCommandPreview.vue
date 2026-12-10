<script setup lang="ts">
import { ref, useId, watch } from "vue";

const props = defineProps<{ command: string; preview: string; error: string; hint?: string; masked: boolean; version?: string }>();
const titleId = useId();
const copyStatus = ref("");
watch(() => props.command, () => { copyStatus.value = ""; });

async function copy() {
  const command = props.command;
  if (!command) return;
  try {
    await navigator.clipboard.writeText(command);
    if (command === props.command) copyStatus.value = "已复制，可在终端粘贴执行。";
  } catch {
    copyStatus.value = props.masked
      ? "无法写入剪贴板。请显示密钥，再选中并复制运行命令。"
      : "无法写入剪贴板。请选中并复制运行命令。";
  }
}
</script>

<template>
  <section class="command-output" :aria-labelledby="titleId">
    <header class="extension-heading">
      <h3 :id="titleId">运行命令 <code v-if="version">{{ version }}</code></h3>
      <button class="button primary compact" type="button" :disabled="!command" @click="copy">复制命令</button>
    </header>
    <p v-if="error" class="inline-warning" role="alert">{{ error }}</p>
    <template v-if="preview">
      <pre tabindex="0" aria-label="运行命令预览">{{ preview }}</pre>
      <p class="muted">在终端粘贴并执行。{{ masked ? "复制的命令包含完整密钥。" : "" }}</p>
    </template>
    <p v-else-if="hint" class="muted">{{ hint }}</p>
    <p v-if="copyStatus" role="status">{{ copyStatus }}</p>
  </section>
</template>

<style scoped>
.command-output { border-top: 1px solid var(--line); padding-top: 16px; }
.command-output h3 { margin: 0; }
.command-output h3 code { color: var(--accent); }
.command-output .muted { font-size: 13px; }
.command-output pre { user-select: text; line-height: 1.65; }
</style>
