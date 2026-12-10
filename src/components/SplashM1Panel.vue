<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import { errorMessage } from "../api/transport";
import { useRunsStore } from "../stores/runs";
import { useSnapshotStore } from "../stores/snapshot";
import { updateableComponents } from "../utils/presentation";
import SplashLaunchProfiles from "./SplashLaunchProfiles.vue";

const providerId = "splash-m1";
const store = useSnapshotStore();
const runs = useRunsStore();
const router = useRouter();
const checking = ref(false);
const previewing = ref(false);
const error = ref("");
const provider = computed(() => store.snapshot?.providers.find(item => item.providerId === providerId));
const record = computed(() => store.toolRecords.find(item => item.providerIds.includes(providerId)));
const installation = computed(() => record.value?.installations.find(item => item.providerId === providerId));
const component = computed(() => record.value?.tool.components.find(item => item.id === "core"));
const busy = computed(() => checking.value || previewing.value || runs.startingUpdate || runs.executing);
const available = computed(() => provider.value?.enabled && record.value &&
  updateableComponents(record.value.tool).some(item => item.id === "core"));
const issue = computed(() => error.value || provider.value?.errors.map(item => item.summary).join("。") ||
  (component.value?.status.status === "check_failed" ? component.value.status.reason?.summary : ""));

async function check() {
  if (!provider.value?.enabled || busy.value) return;
  error.value = "";
  checking.value = true;
  try {
    await store.refresh({ scope: "provider", providerId });
  } catch (reason) {
    error.value = errorMessage(reason, "无法检查 Splash M1 更新。");
  } finally {
    checking.value = false;
  }
}

async function preview() {
  if (!available.value || busy.value || !record.value || !component.value) return;
  previewing.value = true;
  error.value = "";
  try {
    const plans = await runs.preview([{
      toolId: record.value.tool.id,
      componentId: component.value.id,
      strategyId: component.value.defaultStrategy,
      targetVersion: component.value.latestVersion,
    }]);
    if (plans.length) await router.push({ name: "confirm" });
  } catch (reason) {
    error.value = errorMessage(reason, "无法预览 Splash M1 更新。");
  } finally {
    previewing.value = false;
  }
}

onMounted(async () => {
  try {
    if (!store.snapshot) await store.initialize();
    if (!provider.value?.status && !record.value) await check();
  } catch (reason) {
    error.value = errorMessage(reason, "无法读取 Splash M1 状态。");
  }
});
</script>

<template>
  <div class="splash-layout">
    <section class="extension-panel splash-status" aria-labelledby="splash-m1-title">
      <header class="extension-heading">
        <h2 id="splash-m1-title">splash-m1</h2>
        <div class="extension-actions">
          <button class="button secondary compact" :disabled="!provider?.enabled || busy" @click="check">
            {{ checking ? "检查中…" : "检查更新" }}
          </button>
          <button v-if="available" class="button primary compact" :disabled="busy" @click="preview">预览更新</button>
        </div>
      </header>
      <p v-if="issue" class="inline-error" role="alert">{{ issue }}</p>
      <template v-if="installation">
        <dl class="splash-versions">
          <div><dt>已安装</dt><dd>{{ component?.installedVersion ?? installation.installedVersion ?? "未知" }}</dd></div>
          <div><dt>最新发布</dt><dd>{{ component?.latestVersion ?? "尚未检查" }}</dd></div>
        </dl>
        <code v-if="installation.installPath" class="muted">{{ installation.installPath }}</code>
        <p v-if="component?.status.status === 'up_to_date'" class="muted" role="status">已是最新。</p>
      </template>
      <p v-else-if="checking || store.loading" class="muted" role="status">正在读取本地版本…</p>
      <p v-else-if="!provider" class="muted">当前后端未提供 Splash M1 管理。</p>
      <p v-else-if="!provider.enabled" class="muted">Splash M1 来源已在设置中停用。</p>
      <p v-else-if="!issue" class="muted">尚未检测到由 install-m1.sh 安装的 splash-m1。</p>
    </section>
    <SplashLaunchProfiles :executable="installation?.installPath" :version="installation?.installedVersion" />
  </div>
</template>

<style scoped>
.splash-layout { display: grid; grid-template-columns: minmax(285px, 0.8fr) minmax(0, 1.2fr); gap: 18px; }
.splash-status { min-width: 0; }
.splash-versions { display: flex; flex-wrap: wrap; gap: 12px 32px; margin: 0; }
.splash-versions dt { color: var(--muted); font-size: 13px; }
.splash-versions dd { margin: 4px 0 0; font-weight: 600; font-variant-numeric: tabular-nums; }
@media (max-width: 860px) {
  .splash-layout { grid-template-columns: minmax(0, 1fr); }
}
</style>
