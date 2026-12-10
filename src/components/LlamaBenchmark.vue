<script setup lang="ts">
import { computed, ref } from "vue";
import { useLlamaStore } from "../stores/llama";
import type { LlamaBenchmarkRate } from "../bindings";

const props = defineProps<{ modelPath: string }>();
const store = useLlamaStore();
const promptTokens = ref<number | "">(512);
const generationTokens = ref<number | "">(128);
const microBatch = ref<number | "">(512);
const flashAttention = ref<boolean | null>(true);
const maxTokens = 2147483647;
const maxMicroBatch = 2048;

const unavailable = computed(() => {
  if (!store.selected) return "请先在「llama.cpp」中选择已安装版本。";
  if (!store.selected.benchAvailable) return `${store.selected.tag} 缺少可执行的 llama-bench。`;
  if (!props.modelPath) return "请先在「llama.cpp」的启动配置中选择 GGUF 模型。";
  return "";
});

const valid = computed(() =>
  isPositiveInteger(promptTokens.value, maxTokens) &&
  isPositiveInteger(generationTokens.value, maxTokens) &&
  isPositiveInteger(microBatch.value, maxMicroBatch),
);

function isPositiveInteger(value: number | "", max: number) {
  return typeof value === "number" && Number.isInteger(value) && value >= 1 && value <= max;
}

function modelName(path: string) {
  return path.split("/").at(-1);
}

function flashLabel(value: boolean | null) {
  if (value === null) return "版本默认";
  return value ? "开启" : "关闭";
}

function formatRate(rate: LlamaBenchmarkRate) {
  return `${rate.tokensPerSecond.toFixed(2)} ± ${rate.stddev.toFixed(2)} token/s`;
}

function run() {
  if (!store.selected || unavailable.value || !valid.value || store.busy) return;
  void store.runBenchmark({
    tag: store.selected.tag,
    modelPath: props.modelPath,
    promptTokens: Number(promptTokens.value),
    generationTokens: Number(generationTokens.value),
    microBatch: Number(microBatch.value),
    flashAttention: flashAttention.value,
  });
}
</script>

<template>
  <section class="extension-panel benchmark-panel" aria-labelledby="llama-benchmark-title">
    <header class="extension-heading">
      <h2 id="llama-benchmark-title">llama-bench</h2>
      <code v-if="store.selected" class="muted">{{ store.selected.tag }}</code>
    </header>
    <p v-if="unavailable" class="muted">{{ unavailable }}</p>
    <p v-else class="benchmark-model muted" :title="modelPath">{{ modelName(modelPath) }}</p>
    <form @submit.prevent="run">
      <fieldset class="extension-fieldset" :disabled="!!unavailable || store.busy">
        <legend class="sr-only">llama-bench 参数</legend>
        <div class="benchmark-fields">
          <label>预填充 token 数
            <input id="llama-bench-prompt" v-model="promptTokens" type="number" min="1" :max="maxTokens" required />
          </label>
          <label>解码 token 数
            <input id="llama-bench-generation" v-model="generationTokens" type="number" min="1" :max="maxTokens" required />
          </label>
          <label>Flash Attention
            <select id="llama-bench-flash" v-model="flashAttention">
              <option :value="true">开启</option>
              <option :value="false">关闭</option>
              <option :value="null">版本默认</option>
            </select>
          </label>
          <label>微批大小
            <input id="llama-bench-micro-batch" v-model="microBatch" type="number" min="1" :max="maxMicroBatch" required />
          </label>
        </div>
        <div class="extension-heading">
          <small class="muted">每项重复 3 次，解码从空上下文开始。</small>
          <button class="button primary compact" :disabled="!!unavailable || store.busy || !valid">开始测试</button>
        </div>
      </fieldset>
    </form>
    <p v-if="store.benchmarking" class="muted" role="status">正在运行 llama-bench…</p>
    <p v-if="store.benchmarkError" class="inline-error benchmark-error" role="alert">{{ store.benchmarkError }}</p>
    <div aria-live="polite">
      <div v-if="store.benchmarkResult" class="benchmark-result">
        <small class="muted" :title="store.benchmarkResult.request.modelPath">
          {{ store.benchmarkResult.request.tag }} · {{ modelName(store.benchmarkResult.request.modelPath) }} ·
          FA {{ flashLabel(store.benchmarkResult.request.flashAttention) }} · 微批 {{ store.benchmarkResult.request.microBatch }}
        </small>
        <dl>
          <div>
            <dt>预填充 <code>pp{{ store.benchmarkResult.request.promptTokens }}</code></dt>
            <dd>{{ formatRate(store.benchmarkResult.rates.prefill) }}</dd>
          </div>
          <div>
            <dt>解码 <code>tg{{ store.benchmarkResult.request.generationTokens }}</code></dt>
            <dd>{{ formatRate(store.benchmarkResult.rates.decode) }}</dd>
          </div>
        </dl>
      </div>
    </div>
  </section>
</template>

<style scoped>
.benchmark-panel { min-width: 0; }
.benchmark-model, .benchmark-error, .benchmark-result { overflow-wrap: anywhere; }
.benchmark-model, .benchmark-result { font-size: 13px; }
.benchmark-fields { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; }
.extension-fieldset { gap: 10px; }
.extension-fieldset .button { margin-inline-start: auto; }
.benchmark-error { white-space: pre-wrap; }
.benchmark-result { border-top: 1px solid var(--line); padding-top: 12px; }
.benchmark-result dl { margin: 8px 0 0; display: grid; gap: 8px; }
.benchmark-result dl > div { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 4px 12px; }
.benchmark-result dd { margin: 0; font-weight: 600; font-variant-numeric: tabular-nums; }
@media (max-width: 760px) {
  .benchmark-fields { grid-template-columns: repeat(2, minmax(0, 1fr)); }
}
</style>
