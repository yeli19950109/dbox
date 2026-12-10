<script setup lang="ts">
import { computed } from "vue";
import { useRoute, useRouter } from "vue-router";
import EngineApiTest from "../components/EngineApiTest.vue";
import LlamaBenchmark from "../components/LlamaBenchmark.vue";
import SplashM1Panel from "../components/SplashM1Panel.vue";
import { useLlamaProfiles } from "../stores/llamaProfiles";
import { useSplashLaunch } from "../stores/splashLaunch";
import LlamaView from "./LlamaView.vue";

const tabs = [
  { id: "llama", label: "llama.cpp" },
  { id: "splash-m1", label: "splash-m1" },
  { id: "benchmark", label: "性能测试" },
] as const;
const route = useRoute();
const router = useRouter();
const profiles = useLlamaProfiles();
const splash = useSplashLaunch();
const active = computed(() => tabs.find(tab => tab.id === route.query.tab)?.id ?? "llama");

function openTab(id: typeof tabs[number]["id"]) {
  if (active.value !== id) void router.push({ name: "engines", query: id === "llama" ? {} : { tab: id } });
}
</script>

<template>
  <div class="view extension-view engine-view">
    <header class="extension-heading"><h1>引擎管理</h1></header>
    <nav class="extension-tabs" aria-label="引擎管理视图">
      <button v-for="tab in tabs" :key="tab.id" type="button" :class="{ active: active === tab.id }"
        :aria-pressed="active === tab.id" @click="openTab(tab.id)">{{ tab.label }}</button>
    </nav>
    <LlamaView v-show="active === 'llama'" />
    <SplashM1Panel v-if="active === 'splash-m1'" />
    <LlamaBenchmark v-show="active === 'benchmark'" :model-path="profiles.activeProfile.config.model" />
    <EngineApiTest v-show="active === 'benchmark'" :llama-port="profiles.activeProfile.config.port" :splash-port="splash.activeProfile.config.port" />
  </div>
</template>

<style scoped>
.engine-view { height: auto; overflow: visible; }
</style>
