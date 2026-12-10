import { defineStore } from "pinia";
import { useLaunchProfiles, type LaunchProfile } from "./launchProfiles";

const defaults = {
  model: "", localModel: "", draftModel: "", projector: "", host: "127.0.0.1", port: "8000",
  context: "", memory: "", weights: "auto", kv: "", cacheDisk: "", idleRelease: "", reasoning: "",
  offline: false, languageOnly: false,
};

export type SplashLaunchProfile = LaunchProfile<typeof defaults>;

export const useSplashLaunch = defineStore("splashLaunch", () =>
  useLaunchProfiles("dbox.splash-m1.profiles", defaults, "dbox.splash-m1.launch"),
);
