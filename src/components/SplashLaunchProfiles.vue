<script setup lang="ts">
import { useSplashLaunch } from "../stores/splashLaunch";
import LaunchProfileControls from "./LaunchProfileControls.vue";
import SplashLaunchCommand from "./SplashLaunchCommand.vue";

defineProps<{ executable?: string | null; version?: string | null }>();
const store = useSplashLaunch();
</script>

<template>
  <section class="extension-panel splash-profiles" aria-labelledby="splash-launch-title">
    <header class="extension-heading">
      <h2 id="splash-launch-title">启动配置</h2>
    </header>
    <LaunchProfileControls prefix="splash" :store="store" />
    <SplashLaunchCommand :key="store.activeProfile.id" :profile="store.activeProfile" :disabled="!!store.deletingId"
      :executable="executable" :version="version" />
  </section>
</template>

<style scoped>
.splash-profiles { min-width: 0; gap: 16px; }
</style>
