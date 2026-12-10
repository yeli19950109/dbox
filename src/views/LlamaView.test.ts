import { createPinia, setActivePinia } from "pinia";
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryHistory, createRouter } from "vue-router";
import { setTransportForTests, type ApiTransport } from "../api/transport";
import { apiError, createMockTransport, ok } from "../test/mockTransport";
import { installation, snapshotWithTools, tool, updatePlan } from "../test/fixtures";
import EngineView from "./EngineView.vue";
import LlamaView from "./LlamaView.vue";

const root = "/Users/test/.llama-app";
function installed(tag: string, benchAvailable = true) {
  const directory = `${root}/llama-${tag}`;
  return { tag, directory, serverPath: `${directory}/llama-server`, benchAvailable };
}
const old = installed("b12644", false);
const current = installed("b12645");
const other = installed("b12646");
const profilesStorage = "dbox.llama.profiles";
function button(wrapper: VueWrapper, text: string) {
  const match = wrapper.findAll("button").find(item => item.text() === text);
  if (!match) throw new Error(`Button missing: ${text}`);
  return match;
}
function deferred<T>() {
  let resolve!: (result: T) => void;
  const promise = new Promise<T>(done => { resolve = done; });
  return { promise, resolve };
}

function fieldValue(wrapper: VueWrapper, selector: string) {
  return (wrapper.get(selector).element as HTMLInputElement | HTMLSelectElement).value;
}

async function submitProfileName(wrapper: VueWrapper, name: string) {
  const form = wrapper.findAll("form").find(item => item.find("#llama-profile-name").exists());
  if (!form) throw new Error("Missing profile name form");
  await form.get("#llama-profile-name").setValue(name);
  await form.trigger("submit");
  await flushPromises();
}

async function createProfile(wrapper: VueWrapper, name: string) {
  await button(wrapper, "新建配置").trigger("click");
  await submitProfileName(wrapper, name);
  return fieldValue(wrapper, "#llama-profile");
}

async function selectProfile(wrapper: VueWrapper, id: string) {
  await wrapper.get("#llama-profile").setValue(id);
  await flushPromises();
}

async function render(overrides: Partial<ApiTransport["commands"]> = {}, legacyApiKey?: string) {
  const mock = createMockTransport({
    llamaInventory: vi.fn(() => ok({ root, versions: [current, old] })),
    ...overrides,
  });
  if (legacyApiKey) {
    await mock.transport.commands.llamaSaveApiKey(legacyApiKey, null);
    vi.mocked(mock.transport.commands.llamaSaveApiKey).mockClear();
  }
  setTransportForTests(mock.transport);
  const router = createRouter({ history: createMemoryHistory(), routes: [
    { name: "engines", path: "/engines", component: EngineView },
    { name: "confirm", path: "/runs/confirm", component: { template: "<div />" } },
  ] });
  await router.push({ name: "engines" });
  const wrapper = mount(EngineView, { global: { plugins: [router] } });
  await flushPromises();
  return { wrapper, commands: mock.transport.commands, router };
}

beforeEach(() => {
  setActivePinia(createPinia());
  window.localStorage.clear();
});

describe("llama.cpp", () => {
  it("tests the selected server independently through its OpenAI-compatible API", async () => {
    const { wrapper, commands } = await render({
      engineApiTest: vi.fn(() => ok({
        model: "qwen4", firstTokenMs: 320, elapsedMs: 1100, promptTokens: 30, completionTokens: 128,
        cachedTokens: 0, prefillTokensPerSecond: 401.25, decodeTokensPerSecond: 105.5,
        draftTokens: 144, acceptedDraftTokens: 95, finishReason: "length", responsePreview: "测试结果",
      })),
    });
    await button(wrapper, "性能测试").trigger("click");
    await flushPromises();
    const panel = wrapper.get('section[aria-labelledby="engine-api-test-title"]');
    await panel.get('input[type="password"]').setValue("server-key");
    await panel.get("select").setValue("splash-m1");
    await panel.get("textarea").setValue("用三点解释天空为什么是蓝色的。");
    await panel.get("form").trigger("submit");
    await flushPromises();
    expect(commands.engineApiTest).toHaveBeenCalledWith({
      port: 8000, apiKey: null, model: null, maxTokens: 128, prompt: "用三点解释天空为什么是蓝色的。",
    });
    expect(panel.text()).toContain("320 ms");
    expect(panel.text()).toContain("105.50 token/s");
    expect(panel.text()).toContain("草稿采纳 95/144 token");
    expect(panel.get("pre").text()).toBe("测试结果");
    wrapper.unmount();
  });

  it("checks Splash M1 and opens its update confirmation from the engine tab", async () => {
    const providerId = "splash-m1";
    const splash = tool(0, providerId);
    splash.components[0]!.installedVersion = "1.7.8-m1";
    splash.components[0]!.latestVersion = "1.8.0-m1";
    const snapshot = snapshotWithTools(0);
    snapshot.tools = [splash];
    snapshot.installations = [installation(0, providerId)];
    snapshot.providers.push({
      providerId, enabled: true, status: null, errors: [], refreshedAt: "2026-12-10T04:00:00Z",
    });
    const { wrapper, commands, router } = await render({
      snapshot: vi.fn(() => ok({ ...snapshot, tools: [], installations: [] })),
      refresh: vi.fn(() => ok(snapshot)),
      preview: vi.fn(() => ok([updatePlan()])),
    });
    await button(wrapper, "splash-m1").trigger("click");
    await flushPromises();
    expect(router.currentRoute.value.query.tab).toBe("splash-m1");
    expect(commands.refresh).toHaveBeenCalledWith({ scope: { scope: "provider", providerId }, force: true });
    expect(wrapper.get('[aria-labelledby="splash-m1-title"]').text()).toContain("1.7.8-m1");
    expect(wrapper.get('[aria-labelledby="splash-m1-title"]').text()).toContain("1.8.0-m1");
    expect(wrapper.get(".llama-view").isVisible()).toBe(false);
    await button(wrapper, "预览更新").trigger("click");
    await flushPromises();
    expect(commands.preview).toHaveBeenCalledWith({ selections: [{
      toolId: splash.id, componentId: "core", strategyId: "provider-default", targetVersion: "1.8.0-m1",
    }] });
    expect(router.currentRoute.value.name).toBe("confirm");
    wrapper.unmount();
  });

  it("saves and copies the Splash M1 launch settings without storing its API key", async () => {
    const providerId = "splash-m1";
    const splash = tool(1, providerId);
    const binary = { ...installation(1, providerId), installPath: "/Apps with spaces/splash-m1", installedVersion: "1.8.0-m1" };
    const snapshot = snapshotWithTools(0);
    snapshot.tools = [splash];
    snapshot.installations = [binary];
    snapshot.providers.push({ providerId, enabled: true, status: null, errors: [], refreshedAt: "2026-12-10T04:00:00Z" });
    const { wrapper, commands } = await render({
      snapshot: vi.fn(() => ok(snapshot)),
      llamaChooseModel: vi.fn()
        .mockImplementationOnce(() => ok("/Models/Qwen's Q4.gguf"))
        .mockImplementationOnce(() => ok("/Models/mmproj Q4.gguf")),
    });
    await button(wrapper, "splash-m1").trigger("click");
    await flushPromises();
    const panel = wrapper.get('[aria-labelledby="splash-launch-title"]');
    expect(panel.get("button.primary").attributes("disabled")).toBeDefined();
    await panel.get("#splash-model").setValue("team/Qwen4:Q4_K_M");
    await button(wrapper, "选择 GGUF").trigger("click");
    await flushPromises();
    await panel.get("#splash-draft").setValue("/Models/DFlash2 draft");
    await panel.get(".model-picker .button").trigger("click");
    await flushPromises();
    await panel.get("#splash-port").setValue("8010");
    await panel.get("#splash-context").setValue("32K");
    await panel.get("#splash-memory").setValue("28G");
    await panel.get("#splash-weights").setValue("original");
    await panel.get("#splash-kv").setValue("nvfp4");
    await panel.get("#splash-cache-disk").setValue("0");
    await panel.get("#splash-idle-release").setValue("2m");
    await panel.get("#splash-reasoning").setValue("none");
    const [offline, textOnly] = panel.findAll('input[type="checkbox"]');
    await offline!.setValue(true);
    await panel.get("#splash-api-key").setValue("splash-secret");
    expect(commands.llamaChooseModel).toHaveBeenCalledTimes(2);
    expect(panel.get("pre").text()).toContain("••••••••");
    expect(panel.get("pre").text()).not.toContain("splash-secret");
    await panel.get("button.primary").trigger("click");
    expect(navigator.clipboard.writeText).toHaveBeenLastCalledWith(
      "'/Apps with spaces/splash-m1' serve --model team/Qwen4:Q4_K_M --host 127.0.0.1 --port 8010 " +
      "--model-dir '/Models/Qwen'\\''s Q4.gguf' --draft-model '/Models/DFlash2 draft' --mmproj '/Models/mmproj Q4.gguf' " +
      "--api-key splash-secret --max-context 32K --max-memory 28G --weights original --kv-format nvfp4 --max-cache-disk 0 --idle-release 2m --reasoning-effort none --offline",
    );
    expect(localStorage.getItem("dbox.splash-m1.profiles")).not.toContain("splash-secret");

    await textOnly!.setValue(true);
    expect(panel.get("pre").text()).toContain("--language-only");
    expect(panel.get("pre").text()).not.toContain("--mmproj");
    await button(wrapper, "性能测试").trigger("click");
    await flushPromises();
    const apiPanel = wrapper.get('[aria-labelledby="engine-api-test-title"]');
    await apiPanel.get("select").setValue("splash-m1");
    expect(apiPanel.get('input[type="number"]').attributes("placeholder")).toBe("8010");
    await button(wrapper, "splash-m1").trigger("click");
    await flushPromises();
    const reopened = wrapper.get('[aria-labelledby="splash-launch-title"]');
    expect(reopened.get("pre").text()).toContain("--max-context 32K");
    expect(fieldValue(wrapper, "#splash-weights")).toBe("original");
    expect(reopened.get("pre").text()).not.toContain("--api-key");
    wrapper.unmount();
  });

  it("migrates the saved Splash command and keeps each named profile independent", async () => {
    localStorage.setItem("dbox.splash-m1.launch", JSON.stringify({
      model: "team/Qwen4:Q4_K_M",
      localModel: "/Models/Qwen4.gguf",
      draftModel: "/Models/Inco Draft",
      port: "8010",
      offline: true,
    }));
    const providerId = "splash-m1";
    const snapshot = snapshotWithTools(0);
    snapshot.tools = [tool(1, providerId)];
    snapshot.installations = [installation(1, providerId)];
    snapshot.providers.push({ providerId, enabled: true, status: null, errors: [], refreshedAt: "2026-12-10T04:00:00Z" });
    const { wrapper } = await render({ snapshot: vi.fn(() => ok(snapshot)) });
    await button(wrapper, "splash-m1").trigger("click");
    await flushPromises();
    const panel = wrapper.get('[aria-labelledby="splash-launch-title"]');
    const click = (label: string) => panel.findAll("button").find(item => item.text() === label)!.trigger("click");
    expect(fieldValue(wrapper, "#splash-profile")).toBe("default");
    expect(fieldValue(wrapper, "#splash-weights")).toBe("auto");
    expect(panel.get("pre").text()).toContain("--weights auto");
    expect(panel.get("pre").text()).toContain("--draft-model '/Models/Inco Draft'");
    expect(panel.get("pre").text()).toContain("--offline");
    await panel.get("#splash-api-key").setValue("first-key");

    await click("新建配置");
    await panel.get("#splash-profile-name").setValue("第二套 Splash");
    await panel.get("form").trigger("submit");
    await flushPromises();
    const secondId = fieldValue(wrapper, "#splash-profile");
    expect(secondId).not.toBe("default");
    expect(fieldValue(wrapper, "#splash-model")).toBe("");
    expect(fieldValue(wrapper, "#splash-api-key")).toBe("");
    expect(fieldValue(wrapper, "#splash-weights")).toBe("auto");
    await panel.get("#splash-model").setValue("team/Qwen2");
    await panel.get("#splash-port").setValue("8020");
    await click("重命名");
    await panel.get("#splash-profile-name").setValue("文本服务");
    await panel.get("form").trigger("submit");
    expect(panel.get(`option[value="${secondId}"]`).text()).toBe("文本服务");

    await button(wrapper, "性能测试").trigger("click");
    await flushPromises();
    const apiPanel = wrapper.get('[aria-labelledby="engine-api-test-title"]');
    await apiPanel.get("select").setValue("splash-m1");
    expect(apiPanel.get('input[type="number"]').attributes("placeholder")).toBe("8020");

    await button(wrapper, "splash-m1").trigger("click");
    await flushPromises();
    const reopened = wrapper.get('[aria-labelledby="splash-launch-title"]');
    expect(fieldValue(wrapper, "#splash-profile")).toBe(secondId);
    const remove = reopened.findAll("button").find(item => item.text() === "删除配置")!;
    await remove.trigger("click");
    await reopened.findAll("button").find(item => item.text() === "确认删除")!.trigger("click");
    await flushPromises();
    expect(fieldValue(wrapper, "#splash-profile")).toBe("default");
    expect(fieldValue(wrapper, "#splash-port")).toBe("8010");
    expect(fieldValue(wrapper, "#splash-api-key")).toBe("");
    expect(reopened.get("pre").text()).toContain("--model-dir /Models/Qwen4.gguf");
    wrapper.unmount();
  });

  it("benchmarks the selected build and active GGUF model and reports separate rates", async () => {
    const bench = deferred<Awaited<ReturnType<ApiTransport["commands"]["llamaBenchmark"]>>>();
    const modelPath = "/Models/Qwen4 (Q4_K_M).gguf";
    const { wrapper, commands, router } = await render({
      llamaChooseModel: vi.fn(() => ok(modelPath)),
      llamaBenchmark: vi.fn(() => bench.promise),
    });
    expect(button(wrapper, "开始测试").isVisible()).toBe(false);
    await button(wrapper, "选择模型").trigger("click");
    await flushPromises();
    await wrapper.get('input[aria-label="选择 b12644"]').setValue(true);
    expect(wrapper.text()).toContain("b12644 缺少可执行的 llama-bench");
    expect(button(wrapper, "开始测试").attributes("disabled")).toBeDefined();
    await wrapper.get('input[aria-label="选择 b12645"]').setValue(true);
    await button(wrapper, "性能测试").trigger("click");
    await flushPromises();
    expect(router.currentRoute.value.query.tab).toBe("benchmark");
    expect(button(wrapper, "性能测试").attributes("aria-pressed")).toBe("true");
    expect(wrapper.get(".benchmark-panel").attributes("style")).not.toBe("display: none;");
    expect(fieldValue(wrapper, "#llama-bench-prompt")).toBe("512");
    expect(fieldValue(wrapper, "#llama-bench-generation")).toBe("128");
    await wrapper.get("#llama-bench-prompt").setValue("2048");
    await wrapper.get("#llama-bench-micro-batch").setValue("1024");
    await wrapper.get("#llama-bench-flash").setValue("false");
    await wrapper.get('section[aria-labelledby="llama-benchmark-title"] form').trigger("submit");
    expect(commands.llamaBenchmark).toHaveBeenCalledWith({
      tag: current.tag, modelPath, promptTokens: 2048, generationTokens: 128, microBatch: 1024,
      flashAttention: false,
    });
    expect(wrapper.text()).toContain("正在运行 llama-bench");
    expect(button(wrapper, "开始测试").attributes("disabled")).toBeDefined();

    bench.resolve({ status: "ok", data: {
      prefill: { tokensPerSecond: 1049.15, stddev: 6.1 },
      decode: { tokensPerSecond: 58.5, stddev: 0.04 },
    } });
    await flushPromises();
    const result = wrapper.get(".benchmark-result");
    expect(result.text()).toContain("pp2048");
    expect(result.text()).toContain("1049.15 ± 6.10 token/s");
    expect(result.text()).toContain("tg128");
    expect(result.text()).toContain("58.50 ± 0.04 token/s");
    expect(button(wrapper, "开始测试").attributes("disabled")).toBeUndefined();
    wrapper.unmount();
  });

  it("uses the selected executable and native picker, masks API keys and copies quoted arguments", async () => {
    const model = "/Models/Wei's $(name).gguf";
    const chooseModel = vi.fn().mockImplementationOnce(() => ok(model)).mockImplementationOnce(() => ok(null));
    const { wrapper } = await render({ llamaChooseModel: chooseModel });
    expect(button(wrapper, "复制命令").attributes("disabled")).toBeDefined();
    await wrapper.get('input[aria-label="选择 b12644"]').setValue(true);
    await button(wrapper, "选择模型").trigger("click");
    await flushPromises();
    await button(wrapper, "更换模型").trigger("click");
    await flushPromises();
    expect(chooseModel).toHaveBeenCalledTimes(2);
    await wrapper.get('input[type="password"]').setValue("k '$HOME");
    await wrapper.get('input[inputmode="numeric"]').setValue("12345");
    await wrapper.findAll('input[inputmode="numeric"]')[1]!.setValue("4096");
    await button(wrapper, "全量（999）").trigger("click");
    expect(wrapper.get("pre").text()).toContain(old.serverPath);
    expect(wrapper.get("pre").text()).not.toContain("$HOME");
    await button(wrapper, "复制命令").trigger("click");
    expect(navigator.clipboard.writeText).toHaveBeenCalledWith(
      `${old.serverPath} -m '/Models/Wei'\\''s $(name).gguf' --host 127.0.0.1 --port 12345 --api-key 'k '\\''$HOME' --ctx-size 4096 --n-gpu-layers 999`,
    );
    const profiles = window.localStorage.getItem(profilesStorage);
    expect(profiles).toContain(model);
    expect(profiles).not.toContain("$HOME");
    await wrapper.get('input[inputmode="numeric"]').setValue("65536");
    expect(wrapper.find("pre").exists()).toBe(false);
    expect(button(wrapper, "复制命令").attributes("disabled")).toBeDefined();
    wrapper.unmount();
  });

  it("persists advanced launch settings and uses the draft settings for the selected mode", async () => {
    window.localStorage.setItem(profilesStorage, JSON.stringify({
      activeId: "default", profiles: [{ id: "default", name: "旧配置", config: {
        model: "/Models/Qwen4.gguf", host: "127.0.0.1", port: "8080",
      } }],
    }));
    const { wrapper } = await render({
      llamaChooseModel: vi.fn()
        .mockImplementationOnce(() => ok("/Models/mtp Qwen4.gguf"))
        .mockImplementationOnce(() => ok("/Models/vision's projector.gguf"))
        .mockImplementationOnce(() => ok("/Models/Qwen4 DFlash.gguf")),
    });
    expect(fieldValue(wrapper, "#llama-cacheTypeK")).toBe("");
    expect(fieldValue(wrapper, "#llama-speculative-mode")).toBe("");
    expect(wrapper.get("pre").text()).toBe(`${current.serverPath} -m /Models/Qwen4.gguf --host 127.0.0.1 --port 8080`);

    await wrapper.get("#llama-cacheTypeK").setValue("q8_0");
    await wrapper.get("#llama-cacheTypeV").setValue("q4_0");
    await wrapper.get("#llama-speculative-mode").setValue("draft-mtp");
    expect(wrapper.get("pre").text()).toContain("--spec-type draft-mtp");
    expect(wrapper.get("pre").text()).not.toContain("--model-draft");
    const spec = wrapper.get('section[aria-labelledby="llama-spec-title"]');
    await spec.get(".model-actions .button").trigger("click");
    await flushPromises();
    await wrapper.get("#llama-draft-tokens").setValue("3");
    const vision = wrapper.get('section[aria-labelledby="llama-vision-title"]');
    await vision.get(".model-actions .button").trigger("click");
    await flushPromises();
    await button(wrapper, "复制命令").trigger("click");
    expect(navigator.clipboard.writeText).toHaveBeenLastCalledWith(
      `${current.serverPath} -m /Models/Qwen4.gguf --host 127.0.0.1 --port 8080 --cache-type-k q8_0 --cache-type-v q4_0 --flash-attn on --spec-type draft-mtp --model-draft '/Models/mtp Qwen4.gguf' --spec-draft-n-max 3 --mmproj '/Models/vision'\\''s projector.gguf'`,
    );

    await wrapper.get("#llama-speculative-mode").setValue("draft-dflash");
    expect(button(wrapper, "复制命令").attributes("disabled")).toBeDefined();
    expect(wrapper.text()).toContain("请选择 DFlash 草稿模型。");
    await spec.get(".model-actions .button").trigger("click");
    await flushPromises();
    await wrapper.get("#llama-draft-tokens").setValue("0");
    expect(button(wrapper, "复制命令").attributes("disabled")).toBeDefined();
    await wrapper.get("#llama-draft-tokens").setValue("8");
    expect(wrapper.get("pre").text()).toContain("--spec-type draft-dflash --model-draft '/Models/Qwen4 DFlash.gguf' --spec-draft-n-max 8");
    expect(wrapper.get("pre").text()).not.toContain("mtp Qwen4.gguf");
    wrapper.unmount();

    setActivePinia(createPinia());
    const reopened = mount(LlamaView);
    await flushPromises();
    expect(fieldValue(reopened, "#llama-speculative-mode")).toBe("draft-dflash");
    expect(fieldValue(reopened, "#llama-cacheTypeV")).toBe("q4_0");
    await reopened.get("#llama-speculative-mode").setValue("draft-mtp");
    expect(reopened.get("pre").text()).toContain("--model-draft '/Models/mtp Qwen4.gguf' --spec-draft-n-max 3");
    expect(reopened.get("pre").text()).toContain("--mmproj");
    reopened.unmount();
  });

  it("installs a browsed release side by side and confirms only the version being removed", async () => {
    const { wrapper, commands } = await render({
      llamaReleases: vi.fn(({ page }) => ok({
        releases: [{ tag: page === 1 ? current.tag : other.tag, publishedAt: "2026-11-24", assetName: "archive.zip" }],
        hasMore: page === 1,
      })),
      llamaInstall: vi.fn(() => ok(other)),
      llamaRemove: vi.fn(() => ok(null)),
    });
    expect(commands.llamaReleases).not.toHaveBeenCalled();
    await button(wrapper, "下载版本").trigger("click");
    await flushPromises();
    expect(wrapper.get('button[aria-label="下载 b12645"]').attributes("disabled")).toBeDefined();
    await button(wrapper, "下一页").trigger("click");
    await flushPromises();
    await wrapper.get('button[aria-label="下载 b12646"]').trigger("click");
    await flushPromises();
    expect(commands.llamaInstall).toHaveBeenCalledWith({ tag: other.tag });
    await button(wrapper, "已安装 · 3").trigger("click");
    expect((wrapper.get('input[aria-label="选择 b12645"]').element as HTMLInputElement).checked).toBe(true);
    await wrapper.get('button[aria-label="移除 b12644"]').trigger("click");
    expect(wrapper.text()).toContain(old.directory);
    await button(wrapper, "取消").trigger("click");
    expect(commands.llamaRemove).not.toHaveBeenCalled();
    await wrapper.get('button[aria-label="移除 b12646"]').trigger("click");
    await button(wrapper, "确认移除").trigger("click");
    await flushPromises();
    expect(commands.llamaRemove).toHaveBeenCalledWith({ tag: other.tag });
    expect(wrapper.find('input[aria-label="选择 b12646"]').exists()).toBe(false);
    expect(wrapper.findAll('input[type="radio"]')).toHaveLength(2);
    wrapper.unmount();
  });

  it("migrates the legacy configuration and key into the default profile and restores it on remount", async () => {
    window.localStorage.setItem("dbox.llama.command", JSON.stringify({
      model: "/Models/existing.gguf", host: "localhost", port: "9310", context: "2048",
    }));
    const { wrapper, commands } = await render({}, "v031-key");
    expect(fieldValue(wrapper, "#llama-profile")).toBe("default");
    expect(wrapper.get('#llama-profile option[value="default"]').text()).toBe("默认配置");
    expect(commands.llamaReadApiKey).toHaveBeenCalledWith("default");
    expect(fieldValue(wrapper, "#llama-api-key")).toBe("v031-key");
    await button(wrapper, "复制命令").trigger("click");
    expect(navigator.clipboard.writeText).toHaveBeenLastCalledWith(
      `${current.serverPath} -m /Models/existing.gguf --host localhost --port 9310 --api-key v031-key --ctx-size 2048`,
    );
    expect(wrapper.text()).toContain("所有版本共用");
    const keyInput = wrapper.get("#llama-api-key");
    await keyInput.setValue("saved-key");
    await button(wrapper, "保存密钥").trigger("click");
    await flushPromises();
    expect(commands.llamaSaveApiKey).toHaveBeenCalledWith("saved-key", "default");
    expect(wrapper.text()).toContain("密钥已保存。");
    await wrapper.get('input[aria-label="选择 b12644"]').setValue(true);
    expect(commands.llamaReadApiKey).toHaveBeenCalledTimes(1);
    expect(wrapper.get("pre").text()).toContain(old.serverPath);
    expect(wrapper.get("pre").text()).not.toContain("saved-key");
    wrapper.unmount();

    setActivePinia(createPinia());
    const reopened = mount(LlamaView);
    await flushPromises();
    expect(commands.llamaReadApiKey).toHaveBeenCalledTimes(2);
    expect((reopened.get("#llama-api-key").element as HTMLInputElement).value).toBe("saved-key");
    await button(reopened, "复制命令").trigger("click");
    expect(navigator.clipboard.writeText).toHaveBeenCalledWith(
      `${old.serverPath} -m /Models/existing.gguf --host localhost --port 9310 --api-key saved-key --ctx-size 2048`,
    );
    const profiles = window.localStorage.getItem(profilesStorage);
    expect(profiles).toContain("/Models/existing.gguf");
    expect(profiles).not.toContain("saved-key");
    expect(profiles).not.toContain("v031-key");
    await reopened.get("#llama-api-key").setValue("");
    await button(reopened, "清除已保存密钥").trigger("click");
    await flushPromises();
    expect(commands.llamaSaveApiKey).toHaveBeenLastCalledWith("", "default");
    expect(reopened.text()).toContain("已清除保存的密钥。");
    expect(reopened.get("pre").text()).not.toContain("--api-key");
    reopened.unmount();
    const cleared = mount(LlamaView);
    await flushPromises();
    expect((cleared.get("#llama-api-key").element as HTMLInputElement).value).toBe("");
    expect(commands.llamaSaveApiKey).toHaveBeenCalledTimes(2);
    cleared.unmount();
  });

  it("keeps each profile's model, alias, port and secret across renaming, version switches and remounts", async () => {
    const { wrapper, commands } = await render({
      llamaChooseModel: vi.fn().mockImplementationOnce(() => ok("/Models/A.gguf"))
        .mockImplementationOnce(() => ok("/Models/B.gguf")),
    });
    await button(wrapper, "选择模型").trigger("click");
    await flushPromises();
    await wrapper.get("#llama-alias").setValue("  Local Qwen A,qwen4-a  ");
    await wrapper.get('input[inputmode="numeric"]').setValue("9101");
    await wrapper.get("#llama-api-key").setValue("secret-for-A");
    await button(wrapper, "保存密钥").trigger("click");
    await flushPromises();

    const secondId = await createProfile(wrapper, "模型 B");
    expect(secondId).toMatch(/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i);
    expect(commands.llamaReadApiKey).toHaveBeenLastCalledWith(secondId);
    expect(fieldValue(wrapper, "#llama-api-key")).toBe("");
    expect(fieldValue(wrapper, "#llama-alias")).toBe("");
    await button(wrapper, "选择模型").trigger("click");
    await flushPromises();
    await wrapper.get("#llama-alias").setValue("qwen4-b");
    await wrapper.get('input[inputmode="numeric"]').setValue("9102");
    await wrapper.get("#llama-api-key").setValue("secret-for-B");
    await button(wrapper, "保存密钥").trigger("click");
    await flushPromises();
    expect(commands.llamaSaveApiKey).toHaveBeenCalledWith("secret-for-A", "default");
    expect(commands.llamaSaveApiKey).toHaveBeenCalledWith("secret-for-B", secondId);

    await button(wrapper, "重命名").trigger("click");
    await submitProfileName(wrapper, "本地聊天");
    expect(fieldValue(wrapper, "#llama-profile")).toBe(secondId);
    expect(wrapper.get(`#llama-profile option[value="${secondId}"]`).text()).toBe("本地聊天");
    expect(commands.llamaSaveApiKey).toHaveBeenCalledTimes(2);
    await selectProfile(wrapper, "default");
    await button(wrapper, "复制命令").trigger("click");
    expect(navigator.clipboard.writeText).toHaveBeenLastCalledWith(
      `${current.serverPath} -m /Models/A.gguf --host 127.0.0.1 --port 9101 --alias 'Local Qwen A,qwen4-a' --api-key secret-for-A`,
    );
    await selectProfile(wrapper, secondId);
    await wrapper.get('input[aria-label="选择 b12644"]').setValue(true);
    await button(wrapper, "复制命令").trigger("click");
    const commandB = `${old.serverPath} -m /Models/B.gguf --host 127.0.0.1 --port 9102 --alias qwen4-b --api-key secret-for-B`;
    expect(navigator.clipboard.writeText).toHaveBeenLastCalledWith(commandB);
    const profiles = window.localStorage.getItem(profilesStorage);
    expect(profiles).toContain("本地聊天");
    expect(profiles).not.toContain("secret-for-A");
    expect(profiles).not.toContain("secret-for-B");
    wrapper.unmount();

    setActivePinia(createPinia());
    const reopened = mount(LlamaView);
    await flushPromises();
    expect(fieldValue(reopened, "#llama-profile")).toBe(secondId);
    expect(fieldValue(reopened, "#llama-api-key")).toBe("secret-for-B");
    expect(fieldValue(reopened, "#llama-alias")).toBe("qwen4-b");
    expect(reopened.get("pre").text()).not.toContain("secret-for-B");
    await button(reopened, "复制命令").trigger("click");
    expect(navigator.clipboard.writeText).toHaveBeenLastCalledWith(commandB);
    reopened.unmount();
  });

  it("confirms deletion, retains the profile when secret cleanup fails and allows a successful retry", async () => {
    const { wrapper, commands } = await render({}, "default-key");
    const secondId = await createProfile(wrapper, "临时服务");
    await wrapper.get("#llama-api-key").setValue("temporary-key");
    await button(wrapper, "保存密钥").trigger("click");
    await flushPromises();
    await button(wrapper, "删除配置").trigger("click");
    await button(wrapper, "取消").trigger("click");
    expect(commands.llamaSaveApiKey).toHaveBeenCalledTimes(1);
    expect(fieldValue(wrapper, "#llama-profile")).toBe(secondId);

    vi.mocked(commands.llamaSaveApiKey).mockImplementationOnce(() => apiError("unavailable", "凭据清理失败"));
    await button(wrapper, "删除配置").trigger("click");
    await button(wrapper, "确认删除").trigger("click");
    await flushPromises();
    expect(commands.llamaSaveApiKey).toHaveBeenLastCalledWith("", secondId);
    expect(fieldValue(wrapper, "#llama-profile")).toBe(secondId);
    expect(window.localStorage.getItem(profilesStorage)).toContain("临时服务");
    expect(wrapper.text()).toContain("凭据清理失败");

    await button(wrapper, "确认删除").trigger("click");
    await flushPromises();
    expect(commands.llamaSaveApiKey).toHaveBeenLastCalledWith("", secondId);
    expect(window.localStorage.getItem(profilesStorage)).not.toContain(secondId);
    expect(fieldValue(wrapper, "#llama-profile")).toBe("default");
    expect(fieldValue(wrapper, "#llama-api-key")).toBe("default-key");
    wrapper.unmount();
    setActivePinia(createPinia());
    const reopened = mount(LlamaView);
    await flushPromises();
    expect(reopened.findAll("#llama-profile option")).toHaveLength(1);
    expect(fieldValue(reopened, "#llama-api-key")).toBe("default-key");
    reopened.unmount();
  });

  it("keeps late key and model-picker results from replacing the newly selected profile's values", async () => {
    const pendingKey = deferred<Awaited<ReturnType<typeof ok<string | null>>>>();
    const pendingModel = deferred<Awaited<ReturnType<typeof ok<string | null>>>>();
    const { wrapper, commands } = await render({
      llamaChooseModel: vi.fn().mockImplementationOnce(() => ok("/Models/second.gguf"))
        .mockReturnValueOnce(pendingModel.promise),
    });
    const secondId = await createProfile(wrapper, "第二套");
    await button(wrapper, "选择模型").trigger("click");
    await flushPromises();
    await wrapper.get("#llama-api-key").setValue("second-secret");
    await button(wrapper, "保存密钥").trigger("click");
    await flushPromises();

    vi.mocked(commands.llamaReadApiKey).mockReturnValueOnce(pendingKey.promise);
    await selectProfile(wrapper, "default");
    await button(wrapper, "选择模型").trigger("click");
    await selectProfile(wrapper, secondId);
    expect(commands.llamaReadApiKey).toHaveBeenLastCalledWith(secondId);
    expect(fieldValue(wrapper, "#llama-api-key")).toBe("second-secret");

    pendingKey.resolve({ status: "ok", data: "first-secret" });
    pendingModel.resolve({ status: "ok", data: "/Models/first.gguf" });
    await flushPromises();
    expect(fieldValue(wrapper, "#llama-api-key")).toBe("second-secret");
    expect(wrapper.get("pre").text()).toContain("/Models/second.gguf");
    expect(wrapper.get("pre").text()).not.toContain("/Models/first.gguf");
    await button(wrapper, "复制命令").trigger("click");
    expect(navigator.clipboard.writeText).toHaveBeenLastCalledWith(
      `${current.serverPath} -m /Models/second.gguf --host 127.0.0.1 --port 8080 --api-key second-secret`,
    );
    wrapper.unmount();
  });

  it("preserves edits on a late read and waits for a pending rotation when returning to the page", async () => {
    const read = deferred<Awaited<ReturnType<typeof ok<string | null>>>>();
    const write = deferred<void>();
    let stored = "old-key";
    const { wrapper, commands } = await render({
      llamaReadApiKey: vi.fn().mockReturnValueOnce(read.promise).mockImplementation(() => ok(stored)),
      llamaSaveApiKey: vi.fn(async (value: string) => {
        await write.promise;
        stored = value;
        return ok(null);
      }),
    });
    await wrapper.get("#llama-api-key").setValue("new-key");
    expect(button(wrapper, "保存密钥").attributes("disabled")).toBeDefined();
    read.resolve({ status: "ok", data: stored });
    await flushPromises();
    expect((wrapper.get("#llama-api-key").element as HTMLInputElement).value).toBe("new-key");
    await button(wrapper, "保存密钥").trigger("click");
    expect(wrapper.text()).toContain("正在保存密钥");
    wrapper.unmount();
    const reopened = mount(LlamaView);
    await flushPromises();
    expect(commands.llamaReadApiKey).toHaveBeenCalledTimes(1);
    write.resolve();
    await flushPromises();
    expect((reopened.get("#llama-api-key").element as HTMLInputElement).value).toBe("new-key");
    expect(commands.llamaReadApiKey).toHaveBeenCalledTimes(2);
    reopened.unmount();
  });

  it("keeps copy opt-in after a failed key read and keeps the editable draft after a failed save", async () => {
    window.localStorage.setItem("dbox.llama.command", JSON.stringify({ model: "/Models/test.gguf" }));
    const { wrapper, commands } = await render({
      llamaReadApiKey: vi.fn(() => apiError("unavailable", "读取被拒绝")),
      llamaSaveApiKey: vi.fn().mockImplementationOnce(() => apiError("unavailable", "写入被拒绝")).mockImplementation(() => ok(null)),
    });
    expect(wrapper.text()).toContain("读取被拒绝");
    expect(button(wrapper, "复制命令").attributes("disabled")).toBeDefined();
    await button(wrapper, "本次不使用密钥").trigger("click");
    expect(wrapper.get("pre").text()).not.toContain("--api-key");
    expect(commands.llamaSaveApiKey).not.toHaveBeenCalled();
    await wrapper.get("#llama-api-key").setValue("draft-for-retry");
    await button(wrapper, "保存密钥").trigger("click");
    await flushPromises();
    expect(wrapper.text()).toContain("写入被拒绝");
    expect((wrapper.get("#llama-api-key").element as HTMLInputElement).value).toBe("draft-for-retry");
    expect(button(wrapper, "保存密钥").attributes("disabled")).toBeUndefined();
    await button(wrapper, "保存密钥").trigger("click");
    await flushPromises();
    expect(wrapper.text()).toContain("密钥已保存。");
    expect(commands.llamaSaveApiKey).toHaveBeenCalledTimes(2);
    wrapper.unmount();
  });

  it("offers an exact tag download when release browsing fails and reports install errors", async () => {
    const { wrapper, commands } = await render({
      llamaReleases: vi.fn(() => apiError("internal", "无法读取列表")),
      llamaInstall: vi.fn(() => apiError("internal", "构建不存在")),
    });
    await button(wrapper, "下载版本").trigger("click");
    await flushPromises();
    for (const invalidTag of ["../bad", "b4294967296", "b00000000001"]) {
      await wrapper.get("#llama-download-tag").setValue(invalidTag);
      expect(button(wrapper, "下载").attributes("disabled")).toBeDefined();
      await wrapper.get("form").trigger("submit");
    }
    expect(commands.llamaInstall).not.toHaveBeenCalled();
    await wrapper.get("#llama-download-tag").setValue("b99");
    await wrapper.get("form").trigger("submit");
    await flushPromises();
    expect(commands.llamaInstall).toHaveBeenCalledWith({ tag: "b99" });
    expect(wrapper.text()).toContain("构建不存在");
    expect(wrapper.text()).toContain("已安装 · 2");
    wrapper.unmount();
  });
});
