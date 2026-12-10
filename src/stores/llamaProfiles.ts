import { defineStore } from "pinia";
import { useLaunchProfiles, type LaunchProfile } from "./launchProfiles";
import { clearLlamaProfileApiKey } from "./llamaApiKey";

const defaults = {
  model: "", alias: "", host: "127.0.0.1", port: "8080", context: "", threads: "", gpuLayers: "",
  cacheTypeK: "", cacheTypeV: "", speculativeMode: "", mtpModel: "", mtpDraftTokens: "",
  dflashModel: "", dflashDraftTokens: "", visionProjector: "",
};

export type LlamaLaunchProfile = LaunchProfile<typeof defaults>;

// The default profile ID still resolves the legacy Keychain / IndexedDB credential.
export const useLlamaProfiles = defineStore("llamaProfiles", () =>
  useLaunchProfiles("dbox.llama.profiles", defaults, "dbox.llama.command", clearLlamaProfileApiKey),
);
