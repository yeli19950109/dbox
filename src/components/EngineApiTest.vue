<script setup lang="ts">
import { computed, reactive, ref, watch } from "vue";
import { errorMessage, getTransport, unwrapCommand } from "../api/transport";
import type { EngineApiTestResult } from "../bindings";

const props = defineProps<{ llamaPort: string; splashPort: string }>();
type Engine = "llama-server" | "splash-m1";
type Connection = { port: number | ""; model: string; apiKey: string };
const connections = reactive<Record<Engine, Connection>>({
  "llama-server": { port: "", model: "", apiKey: "" },
  "splash-m1": { port: "", model: "", apiKey: "" },
});
const engine = ref<Engine>("llama-server");
const connection = computed(() => connections[engine.value]);
const defaultPort = computed(() => {
  const splash = engine.value === "splash-m1";
  const configured = Number(splash ? props.splashPort : props.llamaPort);
  return validPort(configured) ? configured : splash ? 8000 : 8080;
});
const port = computed(() => connection.value.port === "" ? defaultPort.value : connection.value.port);
const prompt = ref("请用约 150 字解释为什么天空是蓝色的，分三点回答。");
const maxTokens = ref<number | "">(128);
const running = ref(false);
const error = ref("");
const results = reactive<Partial<Record<Engine, { port: number; response: EngineApiTestResult }>>>({});
const result = computed(() => results[engine.value]);
const valid = computed(() => validPort(port.value) && !!prompt.value.trim() &&
  Number.isInteger(maxTokens.value) && Number(maxTokens.value) >= 1 && Number(maxTokens.value) <= 8192);
watch(engine, () => { error.value = ""; });

function validPort(value: number) {
  return Number.isInteger(value) && value >= 1 && value <= 65535;
}

function rate(value: number | null) {
  return value == null ? "—" : `${value.toFixed(2)} token/s`;
}

const metrics = computed(() => {
  const response = result.value?.response;
  if (!response) return [];
  return [
    { label: "首 token 延迟", value: `${response.firstTokenMs} ms` },
    { label: "总耗时", value: `${response.elapsedMs} ms` },
    { label: "预填充吞吐", value: rate(response.prefillTokensPerSecond) },
    { label: "解码吞吐", value: rate(response.decodeTokensPerSecond) },
    { label: "输入 token", value: response.promptTokens ?? "—" },
    { label: "输出 token", value: response.completionTokens ?? "—" },
  ];
});

async function run() {
  if (running.value || !valid.value) return;
  const selected = engine.value;
  const targetPort = port.value;
  const { model, apiKey } = connection.value;
  running.value = true;
  error.value = "";
  delete results[selected];
  try {
    const response = await unwrapCommand(getTransport().commands.engineApiTest({
      port: targetPort,
      model: model.trim() || null,
      apiKey: apiKey.trim() || null,
      prompt: prompt.value,
      maxTokens: Number(maxTokens.value),
    }));
    results[selected] = { port: targetPort, response };
  } catch (reason) {
    error.value = errorMessage(reason, "接口测试失败。");
  } finally {
    running.value = false;
  }
}
</script>

<template>
  <section class="extension-panel" aria-labelledby="engine-api-test-title">
    <header class="extension-heading">
      <h2 id="engine-api-test-title">OpenAI 兼容接口测试</h2>
    </header>
    <form @submit.prevent="run">
      <fieldset class="extension-fieldset" :disabled="running">
        <legend class="sr-only">接口测试参数</legend>
        <div class="connection-fields">
          <label>引擎<select v-model="engine">
            <option value="llama-server">llama-server</option>
            <option value="splash-m1">splash-m1</option>
          </select></label>
          <label>本机端口
            <input v-model="connection.port" type="number" min="1" max="65535" :placeholder="String(defaultPort)" />
          </label>
          <label>模型 ID
            <input v-model="connection.model" type="text" spellcheck="false" placeholder="留空时使用服务的首个模型" />
          </label>
          <label>输出 token 上限
            <input v-model="maxTokens" type="number" min="1" max="8192" required />
          </label>
        </div>
        <label>API Key（可选）
          <input v-model="connection.apiKey" type="password" autocomplete="off" spellcheck="false" />
        </label>
        <label>测试提示词
          <textarea v-model="prompt" rows="2" maxlength="65536" required />
        </label>
        <div class="extension-heading">
          <small>请先启动引擎。请求地址 <code>http://127.0.0.1:{{ port }}/v1/chat/completions</code></small>
          <button class="button primary compact" :disabled="running || !valid">测试接口</button>
        </div>
      </fieldset>
    </form>
    <p v-if="running" class="muted" role="status">正在等待 {{ engine }} 完成请求…</p>
    <p v-if="error" class="inline-error" role="alert">{{ error }}</p>
    <div aria-live="polite">
      <div v-if="result" class="api-result">
        <p><strong>{{ engine }}</strong> · <code>{{ result.port }} · {{ result.response.model }}</code></p>
        <dl class="api-metrics">
          <div v-for="metric in metrics" :key="metric.label"><dt>{{ metric.label }}</dt><dd>{{ metric.value }}</dd></div>
        </dl>
        <p class="muted" v-if="result.response.cachedTokens !== null || result.response.draftTokens || result.response.finishReason">
          <span v-if="result.response.cachedTokens !== null">缓存 {{ result.response.cachedTokens }} token。 </span>
          <span v-if="result.response.draftTokens && result.response.acceptedDraftTokens !== null">
            草稿采纳 {{ result.response.acceptedDraftTokens }}/{{ result.response.draftTokens }} token。 </span>
          <span v-if="result.response.finishReason">结束原因 {{ result.response.finishReason }}。</span>
        </p>
        <details v-if="result.response.responsePreview">
          <summary>回复预览</summary>
          <pre tabindex="0">{{ result.response.responsePreview }}</pre>
        </details>
      </div>
    </div>
  </section>
</template>

<style scoped>
.connection-fields, .api-metrics { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 12px; }
.api-result { display: grid; gap: 8px; border-top: 1px solid var(--line); padding-top: 12px; overflow-wrap: anywhere; }
.api-metrics { grid-template-columns: repeat(6, minmax(0, 1fr)); margin: 4px 0; }
.api-metrics dt { color: var(--muted); font-size: 13px; }
.api-metrics dd { margin: 4px 0 0; font-weight: 600; font-variant-numeric: tabular-nums; }
@media (max-width: 760px) {
  .connection-fields, .api-metrics { grid-template-columns: repeat(2, minmax(0, 1fr)); }
}
</style>
