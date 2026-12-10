import { useLocalStorage } from "@vueuse/core";
import { defineStore } from "pinia";

export const useSplashLaunch = defineStore("splashLaunch", () => {
  const config = useLocalStorage("dbox.splash-m1.launch", {
    model: "", localModel: "", draftModel: "", projector: "", host: "127.0.0.1", port: "8000",
    context: "", memory: "", kv: "", cacheDisk: "", idleRelease: "", reasoning: "",
    offline: false, languageOnly: false,
  }, { mergeDefaults: true, flush: "sync" });
  return { config };
});
