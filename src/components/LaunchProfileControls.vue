<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from "vue";
import { errorMessage } from "../api/transport";
import { useNotificationsStore } from "../stores/notifications";

type ProfileName = { id: string; name: string };
const props = defineProps<{
  prefix: string;
  removesKey?: boolean;
  store: {
    profiles: ProfileName[];
    activeProfile: ProfileName;
    deletingId: string | null;
    select: (id: string) => void;
    create: (name: string) => void;
    rename: (id: string, name: string) => void;
    remove: (id: string) => Promise<void>;
  };
}>();
const store = props.store;
const notifications = useNotificationsStore();
const action = ref<"create" | "rename" | "delete" | null>(null);
const name = ref("");
const nameInput = ref<HTMLInputElement | null>(null);
const error = ref("");
let disposed = false;
onBeforeUnmount(() => { disposed = true; });

function cancel() {
  action.value = null;
  error.value = "";
}

watch(() => store.activeProfile.id, cancel);

async function begin(next: "create" | "rename" | "delete") {
  if (store.deletingId) return;
  action.value = next;
  name.value = next === "rename" ? store.activeProfile.name : "";
  error.value = "";
  if (next !== "delete") {
    await nextTick();
    nameInput.value?.focus();
    nameInput.value?.select();
  }
}

function saveName() {
  if (store.deletingId) return;
  try {
    if (action.value === "create") store.create(name.value);
    else if (action.value === "rename") store.rename(store.activeProfile.id, name.value);
    cancel();
  } catch (reason) {
    error.value = errorMessage(reason, "无法保存配置名称。");
  }
}

async function remove() {
  if (action.value !== "delete" || store.deletingId || store.profiles.length < 2) return;
  const { id, name } = store.activeProfile;
  error.value = "";
  try {
    await store.remove(id);
    cancel();
  } catch (reason) {
    const message = errorMessage(reason, props.removesKey ? "无法移除配置及其密钥。" : "无法移除配置。");
    if (disposed) notifications.push("error", `删除配置「${name}」失败`, message);
    else error.value = `删除配置「${name}」失败。${message}`;
  }
}
</script>

<template>
  <fieldset class="extension-fieldset profile-controls" :disabled="!!store.deletingId">
    <legend class="sr-only">配置方案管理</legend>
    <div class="profile-row">
      <label :for="prefix + '-profile'" class="profile-selector">启动配置方案
        <select :id="prefix + '-profile'" :value="store.activeProfile.id" @change="store.select(($event.target as HTMLSelectElement).value)">
          <option v-for="profile in store.profiles" :key="profile.id" :value="profile.id">{{ profile.name }}</option>
        </select>
      </label>
      <div class="profile-actions">
        <button type="button" class="button secondary compact" @click="begin('create')">新建配置</button>
        <button type="button" class="text-button" @click="begin('rename')">重命名</button>
        <button type="button" class="text-button remove-button" :disabled="store.profiles.length === 1"
          :title="store.profiles.length === 1 ? '至少保留一个配置' : undefined" @click="begin('delete')">删除配置</button>
      </div>
    </div>

    <form v-if="action === 'create' || action === 'rename'" class="profile-form" @submit.prevent="saveName" @keydown.esc.prevent="cancel">
      <label :for="prefix + '-profile-name'">{{ action === "create" ? "新配置名称" : "配置名称" }}
        <input :id="prefix + '-profile-name'" ref="nameInput" v-model="name" type="text" autocomplete="off" />
      </label>
      <div class="profile-actions">
        <button class="button primary compact">{{ action === "create" ? "创建配置" : "保存名称" }}</button>
        <button type="button" class="button secondary compact" @click="cancel">取消</button>
      </div>
    </form>

    <div v-if="action === 'delete'" class="delete-confirm" role="group" aria-label="确认删除配置">
      <p>删除「{{ store.activeProfile.name }}」{{ removesKey ? "及其保存的 API Key" : "" }}？</p>
      <div class="profile-actions">
        <button type="button" class="button secondary compact" @click="cancel">取消</button>
        <button type="button" class="button danger compact" @click="remove">确认删除</button>
      </div>
    </div>
  </fieldset>
  <p v-if="store.deletingId" class="muted" role="status">{{ removesKey ? "正在删除配置及其密钥…" : "正在删除配置…" }}</p>
  <p v-if="error" class="inline-error" role="alert">{{ error }}</p>
</template>

<style scoped>
.profile-controls { border-bottom: 1px solid var(--line); padding-bottom: 16px; }
.profile-row, .profile-form, .profile-actions { display: flex; align-items: flex-end; flex-wrap: wrap; gap: 10px; }
.profile-selector, .profile-form > label { flex: 1 1 150px; min-width: 0; }
.profile-actions { align-items: center; }
.remove-button { color: var(--danger); }
.text-button:disabled { opacity: 0.5; cursor: default; }
.profile-form, .delete-confirm { padding: 12px; border-radius: 8px; background: var(--bg); }
.delete-confirm { display: grid; gap: 8px; border: 1px solid var(--danger); font-size: 13px; }
</style>
