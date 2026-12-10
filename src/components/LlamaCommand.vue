<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import type { LlamaInstalledVersion } from "../bindings";
import { errorMessage, getTransport, unwrapCommand } from "../api/transport";
import { useLlamaApiKey } from "../stores/llamaApiKey";
import type { LlamaLaunchProfile } from "../stores/llamaProfiles";
import LlamaModelField from "./LlamaModelField.vue";

type ModelField = "model" | "mtpModel" | "dflashModel" | "visionProjector";

const props = defineProps<{ version?: LlamaInstalledVersion; profile: LlamaLaunchProfile; disabled: boolean }>();
const config = computed(() => props.profile.config);
const {
  key: apiKey, ready: keyReady, canSave: canSaveKey, readError: keyReadError,
  saveError: keySaveError, status: keyStatus, read: readKey, save: saveKey,
} = useLlamaApiKey(props.profile.id);
const reveal = ref(false);
const choosing = ref<ModelField | null>(null);
const pickerError = ref<{ field: ModelField; message: string } | null>(null);
const copyStatus = ref("");
let disposed = false;
onBeforeUnmount(() => { disposed = true; });

const numericOptions = [
  { key: "context", flag: "--ctx-size", label: "上下文长度", min: 0 },
  { key: "threads", flag: "--threads", label: "CPU 线程数", min: 1 },
  { key: "gpuLayers", flag: "--n-gpu-layers", label: "GPU 层数", min: 0 },
] as const;

const cacheOptions = [
  { key: "cacheTypeK", flag: "--cache-type-k", label: "K 缓存类型" },
  { key: "cacheTypeV", flag: "--cache-type-v", label: "V 缓存类型" },
] as const;
const fullPrecisionCacheTypes = ["f16", "bf16", "f32"];
const quantizedCacheTypes = ["q8_0", "q5_0", "q5_1", "q4_0", "q4_1", "iq4_nl", "f8_e4m3"];
const cacheTypes = [...fullPrecisionCacheTypes, ...quantizedCacheTypes];

const speculativeModes = [
  { mode: "draft-mtp", label: "MTP", model: "mtpModel", tokens: "mtpDraftTokens", placeholder: "留空时使用主模型的内置 MTP 头" },
  { mode: "draft-dflash", label: "DFlash", model: "dflashModel", tokens: "dflashDraftTokens", placeholder: "选择与主模型匹配的 DFlash 草稿" },
] as const;
const speculative = computed(() => speculativeModes.find(option => option.mode === config.value.speculativeMode));
const requiresFlashAttention = computed(() => quantizedCacheTypes.includes(config.value.cacheTypeV));

function integerInRange(value: string, min: number, max: number) {
  return /^\d+$/.test(value) && Number(value) >= min && Number(value) <= max;
}

const validation = computed(() => {
  if (!config.value.host.trim()) return "请输入监听地址。";
  if (!integerInRange(config.value.port, 1, 65535)) return "端口必须是 1 到 65535 之间的整数。";
  for (const option of numericOptions) {
    const value = config.value[option.key];
    if (value && !integerInRange(value, option.min, 2147483647)) {
      return `${option.label}请输入 ${option.min} 到 2147483647 之间的整数，或留空以使用版本默认值。`;
    }
  }
  const draft = speculative.value;
  if (draft) {
    if (draft.mode === "draft-dflash" && !config.value[draft.model]) return "请选择 DFlash 草稿模型。";
    const tokens = config.value[draft.tokens];
    if (tokens && !integerInRange(tokens, 1, 2147483647)) return "草稿 token 上限必须是正整数，或留空以使用版本默认值。";
  }
  return "";
});

function shellWord(value: string) {
  if (/^[a-zA-Z0-9_./:-]+$/.test(value)) return value;
  return "'" + value.replaceAll("'", "'\\''") + "'";
}

function command(key: string) {
  if (!props.version || !config.value.model || validation.value || !keyReady.value) return "";
  const args = [
    props.version.serverPath, "-m", config.value.model,
    "--host", config.value.host.trim(), "--port", config.value.port,
  ];
  if (key) args.push("--api-key", key);
  for (const { key, flag } of numericOptions) {
    if (config.value[key]) args.push(flag, config.value[key]);
  }
  for (const { key, flag } of cacheOptions) {
    if (cacheTypes.includes(config.value[key])) args.push(flag, config.value[key]);
  }
  if (requiresFlashAttention.value) args.push("--flash-attn", "on");
  const draft = speculative.value;
  if (draft) {
    args.push("--spec-type", draft.mode);
    if (config.value[draft.model]) args.push("--model-draft", config.value[draft.model]);
    if (config.value[draft.tokens]) args.push("--spec-draft-n-max", config.value[draft.tokens]);
  }
  if (config.value.visionProjector) args.push("--mmproj", config.value.visionProjector);
  return args.map(shellWord).join(" ");
}

const fullCommand = computed(() => command(apiKey.value));
const preview = computed(() => command(apiKey.value && !reveal.value ? "••••••••" : apiKey.value));
watch(fullCommand, () => { copyStatus.value = ""; });

function modelError(field: ModelField) {
  return pickerError.value?.field === field ? pickerError.value.message : undefined;
}

async function chooseModel(field: ModelField) {
  if (choosing.value || props.disabled) return;
  choosing.value = field;
  pickerError.value = null;
  try {
    const path = await unwrapCommand(getTransport().commands.llamaChooseModel());
    if (path && !disposed && !props.disabled) config.value[field] = path;
  } catch (reason) {
    pickerError.value = { field, message: errorMessage(reason, "无法打开模型文件选择窗口。") };
  } finally {
    choosing.value = null;
  }
}

async function copyCommand() {
  const text = fullCommand.value;
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
    if (text === fullCommand.value) copyStatus.value = "已复制，可在终端粘贴执行。";
  } catch {
    copyStatus.value = apiKey.value && !reveal.value
      ? "无法写入剪贴板。请显示密钥，再选中并复制运行命令。"
      : "无法写入剪贴板。请选中并复制运行命令。";
  }
}
</script>

<template>
  <fieldset class="extension-fieldset command-panel" :disabled="disabled">
    <legend class="sr-only">{{ profile.name }} 的启动参数</legend>
    <LlamaModelField label="GGUF 模型" :path="config.model" placeholder="尚未选择模型文件"
      :choosing="choosing === 'model'" :disabled="!!choosing" :error="modelError('model')" @choose="chooseModel('model')" />
    <div class="field-grid">
      <label>监听地址<input v-model="config.host" type="text" spellcheck="false" /></label>
      <label>端口<input v-model.trim="config.port" inputmode="numeric" type="text" /></label>
    </div>
    <label for="llama-api-key">API Key（可选）</label>
    <div class="key-field">
      <input id="llama-api-key" v-model="apiKey" :type="reveal ? 'text' : 'password'" autocomplete="off" spellcheck="false" placeholder="输入 API Key" />
      <button class="text-button" :aria-pressed="reveal" @click="reveal = !reveal">{{ reveal ? "隐藏密钥" : "显示密钥" }}</button>
      <button class="button secondary compact" :disabled="!canSaveKey" @click="saveKey">
        {{ !apiKey && canSaveKey ? "清除已保存密钥" : "保存密钥" }}
      </button>
    </div>
    <p v-if="keyStatus" class="key-status muted" role="status">{{ keyStatus }}</p>
    <div v-if="keyReadError" class="inline-error key-error" role="alert">
      <span>读取密钥失败。{{ keyReadError }}</span>
      <div class="extension-actions">
        <button class="text-button" @click="readKey">重试读取</button>
        <button v-if="!keyReady" class="text-button" @click="apiKey = ''">本次不使用密钥</button>
      </div>
    </div>
    <p v-if="keySaveError" class="inline-error" role="alert">保存密钥失败。{{ keySaveError }}</p>
    <details>
      <summary>更多参数</summary>
      <div class="field-grid three advanced-fields">
        <div v-for="option in numericOptions" :key="option.key" class="advanced-field">
          <div>
            <label :for="'llama-' + option.key">{{ option.label }}</label>
            <button v-if="option.key === 'gpuLayers'" class="text-button" title="最多卸载 999 层，兼容旧版 llama.cpp" @click="config.gpuLayers = '999'">全量（999）</button>
          </div>
          <input :id="'llama-' + option.key" v-model.trim="config[option.key]" type="text" inputmode="numeric" placeholder="版本默认值" />
        </div>
      </div>
      <section class="option-group" aria-labelledby="llama-kv-title">
        <h3 id="llama-kv-title">KV 缓存量化</h3>
        <div class="field-grid">
          <label v-for="option in cacheOptions" :key="option.key">
            {{ option.label }}
            <select :id="'llama-' + option.key" v-model="config[option.key]">
              <option value="">版本默认值</option>
              <option v-for="type in cacheTypes" :key="type">{{ type }}</option>
            </select>
          </label>
        </div>
        <small v-if="requiresFlashAttention" class="muted">V 缓存量化会开启 Flash Attention。</small>
      </section>
      <section class="option-group" aria-labelledby="llama-spec-title">
        <h3 id="llama-spec-title">推测解码</h3>
        <div class="field-grid">
          <label>解码方式
            <select id="llama-speculative-mode" v-model="config.speculativeMode">
              <option value="">版本默认值</option>
              <option v-for="option in speculativeModes" :key="option.mode" :value="option.mode">{{ option.label }}</option>
            </select>
          </label>
          <label v-if="speculative">草稿 token 上限
            <input id="llama-draft-tokens" v-model.trim="config[speculative.tokens]" type="text" inputmode="numeric" placeholder="版本默认值" />
          </label>
        </div>
        <LlamaModelField v-if="speculative" :key="speculative.mode" :label="`${speculative.label} 草稿模型`"
          :path="config[speculative.model]" :placeholder="speculative.placeholder" clearable
          :choosing="choosing === speculative.model" :disabled="!!choosing" :error="modelError(speculative.model)"
          @choose="chooseModel(speculative.model)" @clear="config[speculative.model] = ''" />
      </section>
      <section class="option-group" aria-labelledby="llama-vision-title">
        <h3 id="llama-vision-title">视觉</h3>
        <LlamaModelField label="视觉投影模型（mmproj）" :path="config.visionProjector" placeholder="选择与主模型匹配的 mmproj 文件" clearable
          :choosing="choosing === 'visionProjector'" :disabled="!!choosing" :error="modelError('visionProjector')"
          @choose="chooseModel('visionProjector')" @clear="config.visionProjector = ''" />
      </section>
    </details>
    <section class="command-output" aria-labelledby="command-title">
      <header class="extension-heading">
        <h3 id="command-title">运行命令 <code v-if="version" class="selected-version">{{ version.tag }}</code></h3>
        <button class="button primary compact" :disabled="!fullCommand" @click="copyCommand">复制命令</button>
      </header>
      <p v-if="validation" class="inline-warning" role="alert">{{ validation }}</p>
      <template v-if="preview">
        <pre tabindex="0" aria-label="运行命令预览">{{ preview }}</pre>
        <p class="muted">在终端粘贴并执行。{{ apiKey && !reveal ? "复制的命令包含完整密钥。" : "" }}</p>
      </template>
      <p v-else-if="!version || !config.model" class="muted">
        {{ !version ? "请选择一个已安装版本。" : "请选择模型文件以生成命令。" }}
      </p>
      <p v-if="copyStatus" role="status">{{ copyStatus }}</p>
    </section>
  </fieldset>
</template>

<style scoped>
.command-panel { min-width: 0; gap: 16px; }
.selected-version { color: var(--accent); }
.key-field { display: flex; align-items: center; gap: 12px; margin-top: -9px; }
.key-field button { flex-shrink: 0; }
.key-field input { flex: 1; }
.key-status { font-size: 12px; }
.key-error { flex-wrap: wrap; }
.advanced-fields { margin-top: 10px; }
.advanced-field { display: grid; gap: 7px; }
.advanced-field > div { display: flex; justify-content: space-between; flex-wrap: wrap; gap: 4px; }
.advanced-field button { padding: 0; }
.option-group { display: grid; gap: 8px; margin-top: 14px; padding-top: 12px; border-top: 1px solid var(--line); }
.option-group h3 { margin: 0; }
.command-output { border-top: 1px solid var(--line); padding-top: 16px; }
.command-output h3 { margin: 0; }
.command-output .muted { font-size: 13px; }
.command-output pre { user-select: text; line-height: 1.65; }
</style>
