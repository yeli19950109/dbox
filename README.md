# DBox

DBox is a local manager for discovering, inspecting, and updating command-line tools.

Built-in providers: npm global, Homebrew, mise, Pi Extensions, GitHub Releases,
and Splash M1. Command-line providers are discovered from PATH;
an executable path override can be configured in Settings.

The mise provider lists every installed version and marks globally enabled versions.
Updates follow the selected global version request and preserve older installations.
Inactive versions, linked installations, and special requests such as `path:` remain
read-only. Custom target versions and project configuration updates are not supported.
See [mise provider details](docs/tasks/23-mise-provider.md).

Pi Extensions discovers the personal npm packages declared in
`~/.pi/agent/settings.json` (or `PI_CODING_AGENT_DIR`) and installed under
`npm/node_modules` in that agent directory. Each package appears as a separate tool
with its own installed version, available version and update action. Checks use the
configured npm version range or dist-tag; exact versions stay pinned. Updating one
package runs `pi update --extension <source> --no-approve`, preserving Pi's package
management and excluding project settings. Pi Core keeps its own update strategies.
Git/local packages, project packages, legacy npm-global installations and custom Pi
`npmCommand` wrappers are outside this provider's scope; lookup failures remain visible
instead of being reported as up to date. Legacy global packages remain visible through
the npm-global provider.

GitHub Releases checks explicitly configured macOS applications and CLI executables.
Each `providers.d/*.toml` file declares a public GitHub repository and either an
application path with its expected bundle identifier, or a `[command]` version probe.
dbox reads the application's `CFBundleShortVersionString` or runs the configured
absolute executable with the single argument `--version`, then compares the version
with GitHub's latest release.
Missing or invalid versions and network failures are reported; these applications
never receive a Provider update action or enter one-click updates. Version commands
have a 15-second timeout, null stdin, and a 1 MiB limit per output stream. No shell
command strings, custom arguments, installers, or update commands are accepted.

For DashBeam, copy [the example configuration](examples/providers/dashbeam.toml) to
`~/Library/Application Support/com.yel.dbox/providers.d/dashbeam.toml`, then refresh
the **GitHub Releases** source. Adjust `app_path` if installed elsewhere. This is a
Provider configuration file, separate from the Catalog editor's `tools.d` manifests.
Checks use the public GitHub API without a token; API rate limits are shown as check
failures. No update commands, downloads of release assets, or application changes are
performed.

For [oMLX](https://github.com/jundot/omlx), copy
[omlx.toml](examples/providers/omlx.toml) into `providers.d`. The application is
identified by `/Applications/oMLX.app` and bundle ID `app.omlx`.
`version_format = "python_prerelease"` additionally accepts `X.Y.ZaN`, `X.Y.ZbN`,
and `X.Y.ZrcN`, preserving the original version text while comparing prerelease
numbers correctly. `allow_prerelease = true` accepts prerelease versions returned
by GitHub's `/releases/latest` endpoint (including oMLX release candidates).
It does not switch to the full release history or nightly builds. Without this
option, prerelease tags are rejected; draft releases are always rejected.
These optional fields leave existing DashBeam configurations unchanged.

On Apple Silicon, **引擎管理 → splash-m1** discovers installations
created by `paperniuk/splash`'s `install-m1.sh`. It reads the active release's
`release.json` and checks the fork's latest public M1 release. The normal update
preview and confirmation flow downloads and verifies the arm64 CLI archive, then
switches the existing launcher's `current` link. Updates require macOS 26.4 or
later and preserve previous releases and model caches. The source manages the CLI.

The **splash-m1** tab saves named launch configurations for a Hub model or local
GGUF/MLX model. It previews and copies the corresponding `splash-m1 serve`
command, including optional DFlash2, vision, context, and cache settings. The
optional API key is masked in the preview and kept only while its configuration
editor is open. Older Splash launch settings are available in **默认配置**.

## 引擎管理

Open **引擎管理 → llama.cpp → 下载版本** to browse releases or download a specific build
by tag, such as `b12644`. DBox selects the official package for your Mac.
Each build has its own directory under `~/.llama-app`, for example
`~/.llama-app/llama-b12644`. DBox recognizes existing `llama-b<number>`
directories containing `llama-server` and can remove each build individually.
Llama.app owns the binaries and libraries directly under `~/.llama-app/`.

Under **启动配置**, choose a saved profile or click **新建配置** to name a new one.
Each profile remembers its GGUF model and launch parameters. The model picker
keeps a Hugging Face snapshot's GGUF symlink path. Edits save
automatically. DBox reopens the last selected profile,
and every profile can be used with any installed build. On upgrade, your
previous launch settings and saved API key are available in **默认配置**.

Select a build and a profile, then copy the generated `llama-server` command
into your terminal. Click **保存密钥** to store or replace the selected profile's
API key in macOS Keychain. The preview masks the key by default, and the copied
command includes its full value. Renaming a profile keeps its key. Deleting a
profile removes its saved key along with its parameters.

Under **更多参数**, set the K and V cache types independently. Quantizing the V
cache enables Flash Attention. Select MTP to use the model's built-in MTP head
or choose a separate draft GGUF. DFlash requires a compatible draft GGUF. For
image input, choose the vision projector (`mmproj`) that matches the main model.

Under **引擎管理 → 性能测试**, click **开始测试** to run the selected build's `llama-bench`
with the active profile's GGUF model. By default DBox runs `pp512` (prefill)
and `tg128` (decoding from an empty context) three times each with Flash
Attention enabled and a micro-batch size of 512. You can change the token
counts, Flash Attention and micro-batch size before running. The results show
mean throughput and standard deviation in tokens per second.

The **OpenAI 兼容接口测试** card sends a streaming chat request to an already-running
`llama-server` or `splash-m1` on `127.0.0.1`. Leave the model ID blank to select
the first entry from `/v1/models`. It reports client-observed time to first
output and total time, along with the engine's token counts and prefill/decode
rates when returned. API keys entered here stay in the current session.

In browser development mode, the key is stored in the browser origin's
IndexedDB using Web Crypto. The desktop app uses its own Keychain entry.

The [optional GitHub Releases provider](examples/providers/llama-cpp.toml) can
still check the semantic version of a separately installed CLI. Homebrew tracks
the Llama.app application when installed as the `llama-app` cask.

## Codex usage

The **用量** page reads Codex session logs under `$CODEX_HOME` (default `~/.codex`) and
shows exact per-request token usage by model and by day. Model names are normalized
(`openai/GPT-5.4-2026-03-05` → `gpt-5.4`), sub-agent replays of parent history and
duplicate archived copies are not counted twice, and compressed `*.jsonl.zst` sessions
are read too. Counted requests are kept in `usage/codex-requests.jsonl` under dbox's data
directory, so only new or changed session files are parsed and usage survives deleted
session logs. Nothing is written to the Codex directory. Costs are not computed. See
[ADR 0005](docs/adr/0005-codex-usage-statistics.md).

## Validation

```sh
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run build
```

## Application version

Use the root `package.json` version as the source of truth. After editing it, run:

```sh
npm run version:sync
npm run version:check
```

The sync command updates `package-lock.json` (both root version fields),
`src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, and the application entry in
`src-tauri/Cargo.lock`. Dependency versions are preserved. The check command exits
with a nonzero status if any version is out of sync, without modifying files.

Tauri has no application version bump command in its [official CLI](https://v2.tauri.app/reference/cli/).
Its [version config](https://v2.tauri.app/reference/config/#version) can reference
`package.json`, but that does not synchronize the Cargo manifest or lockfiles.

## Local macOS package

Build a DMG for the current Mac architecture with Tauri's bundler:

```sh
npm run tauri -- build --bundles dmg --ci --config '{"bundle":{"macOS":{"signingIdentity":"-"}}}'
```

The DMG is written to `src-tauri/target/release/bundle/dmg/`. This local build uses
ad-hoc signing; it has no Developer ID signature or Apple notarization. Public
distribution requires separate Apple signing and notarization credentials.

Development binaries are excluded from default builds. Use `npm run bindings:generate`
to enable the `bindings` feature for the TypeScript exporter, or `npm run dev:http`
to enable the `dev-http` feature for the browser development bridge.

## Skill 与 MCP 管理

支持 Claude Code、Codex、Gemini CLI 的用户级 Skill 安装/导入/启停/更新/备份恢复，以及 MCP 配置导入、编辑、分应用启停和同步。所有写操作先预览确认，结果进入统一运行记录。

使用方式和范围见 [管理说明](docs/skills-mcp-management.md)，实现决策见 [ADR 0004](docs/adr/0004-native-extensions.md)。
