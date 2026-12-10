<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { errorMessage, getTransport, unwrapCommand } from "../api/transport";
import type { SplashLaunchProfile } from "../stores/splashLaunch";
import { integerInRange, shellCommand } from "../utils/launchCommand";
import LaunchCommandPreview from "./LaunchCommandPreview.vue";
import LlamaModelField from "./LlamaModelField.vue";

const props = defineProps<{ profile: SplashLaunchProfile; disabled: boolean; executable?: string | null; version?: string | null }>();
const config = computed(() => props.profile.config);
const apiKey = ref("");
const reveal = ref(false);
const choosing = ref<"localModel" | "projector" | null>(null);
const pickerError = ref("");
let disposed = false;
onBeforeUnmount(() => { disposed = true; });

const reasoningOptions = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];
const sizePattern = /^(?:auto|[0-9]+|[0-9]+(?:\.[0-9]+)?[kmg](?:i?b)?)$/i;
const idlePattern = /^(?:off|(?:[0-9]+(?:\.[0-9]+)?|\.[0-9]+)[smh]?)$/i;
const modelPattern = /^[a-z0-9_](?:[a-z0-9_.-]*[a-z0-9_])?\/[a-z0-9_](?:[a-z0-9_.-]{0,94}[a-z0-9_])?(?::[a-z0-9][a-z0-9_.-]{0,63})?$/i;
const showProjector = computed(() => !!config.value.localModel && !config.value.languageOnly);

const validation = computed(() => {
  const { config } = props.profile;
  const repo = config.model.split(":", 1)[0] ?? "";
  if (config.model && (!modelPattern.test(config.model) || config.model.includes("..") ||
      repo.includes("--") || repo.endsWith(".git"))) return "模型 ID 应为组织/仓库，可附加 :量化版本。";
  if (!config.host) return "请输入监听地址。";
  if (!integerInRange(config.port, 1, 65535)) return "端口必须是 1 到 65535 之间的整数。";
  if (apiKey.value && !/^[\x21-\x7e]+$/.test(apiKey.value)) return "API Key 只能包含可见的 ASCII 字符。";
  if (config.context && !validContext(config.context)) return "上下文请输入 1 到 1048576 token，例如 32K，或填写 auto。";
  if (config.memory && (!sizePattern.test(config.memory) || Number.parseFloat(config.memory) === 0)) return "Metal 内存上限请输入 auto 或正数大小，例如 28G。";
  if (config.cacheDisk && !sizePattern.test(config.cacheDisk)) return "SSD 缓存上限请输入 auto、0 或大小，例如 16G。";
  if (config.idleRelease && (!idlePattern.test(config.idleRelease) || Number.parseFloat(config.idleRelease) === 0)) return "空闲释放请输入 off 或正数时长，例如 2m。";
  return "";
});

function validContext(value: string) {
  if (value.toLowerCase() === "auto") return true;
  const match = /^(\d+)([KM])?$/i.exec(value);
  if (!match) return false;
  const suffix = match[2]?.toUpperCase();
  const tokens = Number(match[1]) * (suffix === "K" ? 1024 : suffix === "M" ? 1000000 : 1);
  return tokens >= 1 && tokens <= 1048576;
}

function command(key: string) {
  const { config } = props.profile;
  if (!props.executable || !config.model || validation.value) return "";
  const args = [props.executable, "serve", "--model", config.model, "--host", config.host, "--port", config.port];
  const values = [
    ["--model-dir", config.localModel], ["--draft-model", config.draftModel],
    ["--mmproj", showProjector.value ? config.projector : ""], ["--api-key", key],
    ["--max-context", config.context], ["--max-memory", config.memory], ["--weights", config.weights], ["--kv-format", config.kv],
    ["--max-cache-disk", config.cacheDisk], ["--idle-release", config.idleRelease], ["--reasoning-effort", config.reasoning],
  ] as const;
  for (const [flag, value] of values) if (value) args.push(flag, value);
  if (config.offline) args.push("--offline");
  if (config.languageOnly) args.push("--language-only");
  return shellCommand(args);
}

const masked = computed(() => !!apiKey.value && !reveal.value);
const fullCommand = computed(() => command(apiKey.value));
const preview = computed(() => command(masked.value ? "••••••••" : apiKey.value));
const hint = computed(() => !props.executable ? "检测到 splash-m1 后可复制命令。" : !config.value.model ? "请输入模型 ID 以生成命令。" : "");

async function chooseGguf(field: "localModel" | "projector") {
  if (choosing.value || props.disabled) return;
  choosing.value = field;
  pickerError.value = "";
  try {
    const path = await unwrapCommand(getTransport().commands.llamaChooseModel());
    if (path && !disposed && !props.disabled) config.value[field] = path;
  } catch (reason) {
    pickerError.value = errorMessage(reason, "无法打开 GGUF 文件选择窗口。");
  } finally {
    choosing.value = null;
  }
}
</script>

<template>
  <fieldset class="extension-fieldset splash-launch" :disabled="disabled">
    <legend class="sr-only">{{ profile.name }} 的启动参数</legend>
    <label>模型 ID
      <input id="splash-model" v-model.trim="config.model" type="text" spellcheck="false" placeholder="组织/仓库[:量化版本]" />
    </label>
    <div class="splash-file">
      <label>本地模型路径（可选）
        <input id="splash-local-model" v-model="config.localModel" type="text" spellcheck="false" placeholder="GGUF 文件或 MLX 模型目录" />
      </label>
      <button class="button secondary compact" type="button" :disabled="!!choosing" @click="chooseGguf('localModel')">
        {{ choosing === 'localModel' ? "选择中…" : "选择 GGUF" }}
      </button>
    </div>
    <p v-if="pickerError" class="inline-error" role="alert">{{ pickerError }}</p>
    <div class="field-grid">
      <label>监听地址<input v-model.trim="config.host" type="text" spellcheck="false" /></label>
      <label>端口<input id="splash-port" v-model.trim="config.port" type="text" inputmode="numeric" /></label>
    </div>
    <div class="splash-file">
      <label>API Key（可选）
        <input id="splash-api-key" v-model="apiKey" :type="reveal ? 'text' : 'password'" autocomplete="off" spellcheck="false" placeholder="仅用于本次配置" />
      </label>
      <button type="button" class="text-button" :aria-pressed="reveal" @click="reveal = !reveal">{{ reveal ? "隐藏密钥" : "显示密钥" }}</button>
    </div>
    <details>
      <summary>更多参数</summary>
      <div class="splash-advanced">
        <label>DFlash2 草稿模型
          <input id="splash-draft" v-model="config.draftModel" type="text" spellcheck="false" placeholder="草稿仓库 ID 或本地目录" />
        </label>
        <div class="field-grid">
          <label>上下文长度<input id="splash-context" v-model.trim="config.context" type="text" placeholder="例如 32K" /></label>
          <label>Metal 内存上限<input id="splash-memory" v-model.trim="config.memory" type="text" placeholder="例如 28G" /></label>
          <label for="splash-weights">权重加载
            <select id="splash-weights" v-model="config.weights">
              <option value="auto">自动（auto）</option>
              <option value="original">原始（original）</option>
            </select>
          </label>
          <label for="splash-kv">KV 缓存格式
            <select id="splash-kv" v-model="config.kv">
              <option value="">版本默认值</option><option>int8</option><option>bf16</option><option value="nvfp4">nvfp4（Qwen4）</option>
            </select>
          </label>
          <label>SSD 缓存上限<input id="splash-cache-disk" v-model.trim="config.cacheDisk" type="text" placeholder="例如 16G，0 为关闭" /></label>
          <label>空闲释放<input id="splash-idle-release" v-model.trim="config.idleRelease" type="text" placeholder="例如 2m 或 off" /></label>
          <label for="splash-reasoning">推理强度
            <select id="splash-reasoning" v-model="config.reasoning">
              <option value="">版本默认值</option>
              <option v-for="effort in reasoningOptions" :key="effort" :value="effort">{{ effort === 'none' ? '关闭（none）' : effort }}</option>
            </select>
          </label>
        </div>
        <div class="extension-actions splash-flags">
          <label><input v-model="config.offline" type="checkbox" />离线启动</label>
          <label><input v-model="config.languageOnly" type="checkbox" />仅文本</label>
        </div>
        <LlamaModelField v-if="showProjector" label="视觉投影模型（mmproj）" :path="config.projector"
          placeholder="选择与本地模型匹配的 GGUF 投影器" clearable :choosing="choosing === 'projector'"
          :disabled="!!choosing" @choose="chooseGguf('projector')" @clear="config.projector = ''" />
      </div>
    </details>
    <LaunchCommandPreview :command="fullCommand" :preview="preview" :error="validation" :masked="masked"
      :hint="hint" :version="version ?? undefined" />
  </fieldset>
</template>

<style scoped>
.splash-launch { min-width: 0; gap: 14px; }
.splash-file { display: flex; align-items: flex-end; gap: 8px; }
.splash-file label { flex: 1; min-width: 0; }
.splash-file button { flex-shrink: 0; }
.splash-advanced { display: grid; gap: 12px; margin-top: 8px; }
.splash-flags label { flex-direction: row; align-items: center; }
</style>
