import { createRouter, createWebHashHistory } from "vue-router";
import ToolsView from "../views/ToolsView.vue";
import RunsView from "../views/RunsView.vue";
import ConfirmView from "../views/ConfirmView.vue";
import SettingsView from "../views/SettingsView.vue";
import McpView from "../views/McpView.vue";
import SkillsView from "../views/SkillsView.vue";
import UsageView from "../views/UsageView.vue";
import EngineView from "../views/EngineView.vue";

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: "/", redirect: "/tools" },
    { path: "/tools", name: "tools", component: ToolsView },
    { path: "/engines", alias: "/llama", name: "engines", component: EngineView },
    { path: "/runs", name: "runs", component: RunsView },
    { path: "/runs/confirm", name: "confirm", component: ConfirmView },
    { path: "/settings", name: "settings", component: SettingsView },
    { path: "/mcp", name: "mcp", component: McpView },
    { path: "/skills", name: "skills", component: SkillsView },
    { path: "/usage", name: "usage", component: UsageView },
    { path: "/:pathMatch(.*)*", redirect: "/tools" },
  ],
});
