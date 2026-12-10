<script setup lang="ts">
import type { LlamaInstalledVersion } from "../bindings";
import { useLlamaProfiles } from "../stores/llamaProfiles";
import LaunchProfileControls from "./LaunchProfileControls.vue";
import LlamaCommand from "./LlamaCommand.vue";

defineProps<{ version?: LlamaInstalledVersion }>();
const store = useLlamaProfiles();
</script>

<template>
  <section class="extension-panel profiles-panel" aria-labelledby="llama-config-title">
    <header class="extension-heading">
      <h2 id="llama-config-title">启动配置</h2>
      <small class="muted">所有版本共用</small>
    </header>
    <LaunchProfileControls prefix="llama" :store="store" removes-key />
    <LlamaCommand :key="store.activeProfile.id" :profile="store.activeProfile" :version="version" :disabled="!!store.deletingId" />
  </section>
</template>

<style scoped>
.profiles-panel { min-width: 0; gap: 16px; }
</style>
