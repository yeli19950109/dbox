use std::convert::Infallible;
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Serialize;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

use super::dto::*;
use super::engine_api_test::{self, EngineApiTestRequest, EngineApiTestResult};
use super::events::{ApiEvent, ApiEventEmitter};
use super::llama_commands::{self, llama_error, LlamaReleaseRequest, LlamaVersionRequest};
use super::service::ApiService;
use crate::llama::{
    self, LlamaBenchmarkRequest, LlamaBenchmarkResult, LlamaInstalledVersion, LlamaInventory,
    LlamaReleasePage,
};

pub const DEV_HTTP_PORT: u16 = 1430;
pub const DEV_HTTP_ADDR: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::LOCALHOST, DEV_HTTP_PORT);
const EVENT_BUFFER_CAPACITY: usize = 256;

#[derive(Clone)]
pub struct DevHttpEventBus {
    sender: broadcast::Sender<ApiEvent>,
}

impl DevHttpEventBus {
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(EVENT_BUFFER_CAPACITY);
        Self { sender }
    }

    fn subscribe(&self) -> broadcast::Receiver<ApiEvent> {
        self.sender.subscribe()
    }
}

impl Default for DevHttpEventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl ApiEventEmitter for DevHttpEventBus {
    fn emit(&self, event: ApiEvent) -> Result<(), String> {
        // A broadcast channel without subscribers is a normal idle state.
        let _ = self.sender.send(event);
        Ok(())
    }
}

#[derive(Clone)]
struct DevHttpState {
    service: Arc<ApiService>,
    events: DevHttpEventBus,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum CommandResponse<T> {
    Ok { data: T },
    Error { error: ApiErrorDto },
}

impl<T> From<Result<T, ApiErrorDto>> for CommandResponse<T> {
    fn from(result: Result<T, ApiErrorDto>) -> Self {
        match result {
            Ok(data) => Self::Ok { data },
            Err(error) => Self::Error { error },
        }
    }
}

pub fn dev_http_router(service: Arc<ApiService>, event_bus: DevHttpEventBus) -> Router {
    Router::new()
        .route("/__dbox_http/health", get(health))
        .route("/__dbox_http/commands/snapshot", post(snapshot))
        .route("/__dbox_http/commands/refresh", post(refresh))
        .route("/__dbox_http/commands/preview", post(preview))
        .route("/__dbox_http/commands/confirm", post(confirm))
        .route("/__dbox_http/commands/confirm_batch", post(confirm_batch))
        .route("/__dbox_http/commands/cancel", post(cancel))
        .route("/__dbox_http/commands/run_history", post(run_history))
        .route("/__dbox_http/commands/run_log", post(run_log))
        .route("/__dbox_http/commands/settings", post(settings))
        .route("/__dbox_http/commands/save_settings", post(save_settings))
        .route(
            "/__dbox_http/commands/validate_manifest",
            post(validate_manifest),
        )
        .route("/__dbox_http/commands/read_manifest", post(read_manifest))
        .route("/__dbox_http/commands/save_manifest", post(save_manifest))
        .route(
            "/__dbox_http/commands/list_agent_targets",
            post(list_agent_targets),
        )
        .route(
            "/__dbox_http/commands/save_agent_targets",
            post(save_agent_targets),
        )
        .route("/__dbox_http/commands/list_skills", post(list_skills))
        .route(
            "/__dbox_http/commands/list_skill_sources",
            post(list_skill_sources),
        )
        .route(
            "/__dbox_http/commands/save_skill_source",
            post(save_skill_source),
        )
        .route(
            "/__dbox_http/commands/delete_skill_source",
            post(delete_skill_source),
        )
        .route(
            "/__dbox_http/commands/discover_skills",
            post(discover_skills),
        )
        .route("/__dbox_http/commands/search_skills", post(search_skills))
        .route(
            "/__dbox_http/commands/scan_skill_imports",
            post(scan_skill_imports),
        )
        .route(
            "/__dbox_http/commands/check_skill_updates",
            post(check_skill_updates),
        )
        .route(
            "/__dbox_http/commands/list_skill_backups",
            post(list_skill_backups),
        )
        .route(
            "/__dbox_http/commands/preview_skill_operation",
            post(preview_skill_operation),
        )
        .route(
            "/__dbox_http/commands/list_mcp_servers",
            post(list_mcp_servers),
        )
        .route(
            "/__dbox_http/commands/scan_mcp_imports",
            post(scan_mcp_imports),
        )
        .route(
            "/__dbox_http/commands/validate_mcp_server",
            post(validate_mcp_server),
        )
        .route(
            "/__dbox_http/commands/preview_mcp_operation",
            post(preview_mcp_operation),
        )
        .route(
            "/__dbox_http/commands/confirm_extension_operation",
            post(confirm_extension_operation),
        )
        .route(
            "/__dbox_http/commands/extension_operation_result",
            post(extension_operation_result),
        )
        .route("/__dbox_http/commands/codex_usage", post(codex_usage))
        .route(
            "/__dbox_http/commands/llama_inventory",
            post(llama_inventory),
        )
        .route("/__dbox_http/commands/llama_releases", post(llama_releases))
        .route("/__dbox_http/commands/llama_install", post(llama_install))
        .route("/__dbox_http/commands/llama_remove", post(llama_remove))
        .route(
            "/__dbox_http/commands/llama_benchmark",
            post(llama_benchmark),
        )
        .route(
            "/__dbox_http/commands/engine_api_test",
            post(engine_api_test),
        )
        .route(
            "/__dbox_http/commands/llama_choose_model",
            post(llama_choose_model),
        )
        .route("/__dbox_http/events", get(event_stream))
        .with_state(DevHttpState {
            service,
            events: event_bus,
        })
}

pub async fn serve_dev_http(service: Arc<ApiService>, events: DevHttpEventBus) -> io::Result<()> {
    serve_dev_http_on_port(service, events, DEV_HTTP_PORT).await
}

pub async fn serve_dev_http_on_port(
    service: Arc<ApiService>,
    events: DevHttpEventBus,
    port: u16,
) -> io::Result<()> {
    let listener = bind_dev_http_listener(port)?;
    let address = listener.local_addr()?;
    let router = dev_http_router(service, events);
    let listener = tokio::net::TcpListener::from_std(listener)?;
    eprintln!("dbox Dev HTTP listening on http://{address}");
    axum::serve(listener, router).await
}

fn bind_dev_http_listener(port: u16) -> io::Result<std::net::TcpListener> {
    let listener = std::net::TcpListener::bind(dev_http_address(port)).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("cannot bind dbox Dev HTTP to 127.0.0.1:{port}: {error}"),
        )
    })?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

fn dev_http_address(port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok" }))
}

async fn llama_inventory(
    State(state): State<DevHttpState>,
) -> Json<CommandResponse<LlamaInventory>> {
    Json(
        llama::inventory(&state.service.llama_root)
            .await
            .map_err(llama_error)
            .into(),
    )
}

async fn llama_releases(
    Json(request): Json<LlamaReleaseRequest>,
) -> Json<CommandResponse<LlamaReleasePage>> {
    Json(llama_commands::llama_releases(request).await.into())
}

async fn llama_install(
    State(state): State<DevHttpState>,
    Json(request): Json<LlamaVersionRequest>,
) -> Json<CommandResponse<LlamaInstalledVersion>> {
    Json(
        llama::install(&state.service.llama_root, &request.tag)
            .await
            .map_err(llama_error)
            .into(),
    )
}

async fn llama_remove(
    State(state): State<DevHttpState>,
    Json(request): Json<LlamaVersionRequest>,
) -> Json<CommandResponse<()>> {
    Json(
        llama::remove(&state.service.llama_root, &request.tag)
            .await
            .map_err(llama_error)
            .into(),
    )
}

async fn llama_benchmark(
    State(state): State<DevHttpState>,
    Json(request): Json<LlamaBenchmarkRequest>,
) -> Json<CommandResponse<LlamaBenchmarkResult>> {
    Json(
        llama::benchmark(&state.service.llama_root, request)
            .await
            .map_err(llama_error)
            .into(),
    )
}

async fn engine_api_test(
    Json(request): Json<EngineApiTestRequest>,
) -> Json<CommandResponse<EngineApiTestResult>> {
    Json(engine_api_test::engine_api_test(request).await.into())
}

async fn llama_choose_model(
    Json(_): Json<serde_json::Value>,
) -> Json<CommandResponse<Option<String>>> {
    Json(choose_dev_model().await.into())
}

#[cfg(target_os = "macos")]
async fn choose_dev_model() -> Result<Option<String>, ApiErrorDto> {
    let _guard = llama_commands::lock_model_picker()?;
    // The headless HTTP bridge needs a separate AppKit event loop to show a system panel.
    const PICK_GGUF: &str = r#"
        ObjC.import('AppKit');
        const app = $.NSApplication.sharedApplication;
        app.setActivationPolicy($.NSApplicationActivationPolicyAccessory);
        app.activateIgnoringOtherApps(true);
        const panel = $.NSOpenPanel.openPanel;
        panel.title = '选择 GGUF 模型';
        panel.resolvesAliases = false;
        const accepted = Number(panel.runModal) === Number($.NSModalResponseOK);
        JSON.stringify(accepted ? ObjC.unwrap(panel.URL.path) : null);
    "#;
    let output = tokio::process::Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e", PICK_GGUF])
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| llama_error(format!("无法打开模型选择窗口：{error}")))?;
    if !output.status.success() {
        return Err(llama_error(format!(
            "模型选择窗口出错：{}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let path: Option<String> = serde_json::from_slice(&output.stdout)
        .map_err(|error| llama_error(format!("无法读取所选模型的路径：{error}")))?;
    path.map(llama_commands::validate_selected_model)
        .transpose()
}

#[cfg(not(target_os = "macos"))]
async fn choose_dev_model() -> Result<Option<String>, ApiErrorDto> {
    Err(ApiErrorDto::new(
        ApiErrorCode::Unavailable,
        "模型文件选择器需要 macOS",
        false,
    ))
}

async fn snapshot(State(state): State<DevHttpState>) -> Json<CommandResponse<SnapshotDto>> {
    Json(state.service.snapshot().await.into())
}

async fn refresh(
    State(state): State<DevHttpState>,
    Json(request): Json<RefreshRequestDto>,
) -> Json<CommandResponse<SnapshotDto>> {
    Json(state.service.refresh(request).await.into())
}

async fn preview(
    State(state): State<DevHttpState>,
    Json(request): Json<PreviewRequestDto>,
) -> Json<CommandResponse<Vec<UpdatePlanDto>>> {
    Json(state.service.preview(request).await.into())
}

async fn confirm(
    State(state): State<DevHttpState>,
    Json(request): Json<ConfirmRequestDto>,
) -> Json<CommandResponse<ConfirmResponseDto>> {
    Json(state.service.confirm(request).await.into())
}

async fn confirm_batch(
    State(state): State<DevHttpState>,
    Json(request): Json<ConfirmBatchRequestDto>,
) -> Json<CommandResponse<ConfirmBatchResponseDto>> {
    Json(state.service.confirm_batch(request).await.into())
}

async fn cancel(
    State(state): State<DevHttpState>,
    Json(request): Json<CancelRequestDto>,
) -> Json<CommandResponse<CancelResponseDto>> {
    Json(state.service.cancel(request).await.into())
}

async fn run_history(State(state): State<DevHttpState>) -> Json<CommandResponse<RunHistoryDto>> {
    Json(state.service.run_history().into())
}

async fn run_log(
    State(state): State<DevHttpState>,
    Json(request): Json<RunLogRequestDto>,
) -> Json<CommandResponse<RunLogDto>> {
    Json(state.service.run_log(request).await.into())
}

async fn settings(State(state): State<DevHttpState>) -> Json<CommandResponse<SettingsDocumentDto>> {
    Json(state.service.settings().into())
}

async fn save_settings(
    State(state): State<DevHttpState>,
    Json(request): Json<SaveSettingsRequestDto>,
) -> Json<CommandResponse<SettingsDocumentDto>> {
    Json(state.service.save_settings(request).await.into())
}

async fn validate_manifest(
    State(state): State<DevHttpState>,
    Json(request): Json<ManifestInputDto>,
) -> Json<CommandResponse<ManifestValidationDto>> {
    Json(state.service.validate_manifest(request).into())
}

async fn read_manifest(
    State(state): State<DevHttpState>,
    Json(request): Json<ManifestReadRequestDto>,
) -> Json<CommandResponse<ManifestDocumentDto>> {
    Json(state.service.read_manifest(request).into())
}

async fn save_manifest(
    State(state): State<DevHttpState>,
    Json(request): Json<SaveManifestRequestDto>,
) -> Json<CommandResponse<SavedManifestDto>> {
    Json(state.service.save_manifest(request).await.into())
}

async fn event_stream(
    State(state): State<DevHttpState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = BroadcastStream::new(state.events.subscribe()).filter_map(|result| match result {
        Ok(event) => Some(Ok(sse_event(event))),
        // A lagging browser can recover by requesting a fresh snapshot.
        Err(_) => None,
    });
    // Send a body frame immediately so browsers/proxies finish opening the stream
    // before a command starts, even when there are no other events yet.
    let connected = tokio_stream::once(Ok(Event::default().comment("connected")));
    Sse::new(connected.chain(stream)).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    )
}

fn sse_event(event: ApiEvent) -> Event {
    match event {
        ApiEvent::RefreshProgress(payload) => Event::default()
            .event("refresh-progress")
            .json_data(payload),
        ApiEvent::RunState(payload) => Event::default().event("run-state").json_data(payload),
        ApiEvent::RunOutput(payload) => Event::default().event("run-output").json_data(payload),
        ApiEvent::SkillsChanged(payload) => {
            Event::default().event("skills-changed").json_data(payload)
        }
        ApiEvent::McpChanged(payload) => Event::default().event("mcp-changed").json_data(payload),
        ApiEvent::ToolState(payload) => Event::default().event("tool-state").json_data(payload),
    }
    .expect("API event DTOs are serializable")
}

use crate::{agents::AgentTarget, extensions::*};
async fn list_agent_targets(
    State(state): State<DevHttpState>,
) -> Json<CommandResponse<Vec<AgentTarget>>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.targets())
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}
async fn save_agent_targets(
    State(state): State<DevHttpState>,
    Json(request): Json<SaveAgentsRequest>,
) -> Json<CommandResponse<Vec<AgentTarget>>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.save_agents(request))
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}
async fn list_skills(State(state): State<DevHttpState>) -> Json<CommandResponse<SkillsSnapshot>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.list_skills())
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}
async fn list_skill_sources(
    State(state): State<DevHttpState>,
) -> Json<CommandResponse<SkillsSnapshot>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.list_skills())
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}
async fn save_skill_source(
    State(state): State<DevHttpState>,
    Json(request): Json<SaveSourceRequest>,
) -> Json<CommandResponse<SkillsSnapshot>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.save_source(request))
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}
async fn delete_skill_source(
    State(state): State<DevHttpState>,
    Json(request): Json<DeleteSourceRequest>,
) -> Json<CommandResponse<SkillsSnapshot>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.delete_source(request))
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}
async fn discover_skills(
    State(state): State<DevHttpState>,
    Json(request): Json<DiscoverRequest>,
) -> Json<CommandResponse<SkillDiscovery>> {
    Json(state.service.extensions.discover(request).await.into())
}
async fn search_skills(
    State(state): State<DevHttpState>,
    Json(request): Json<SearchRequest>,
) -> Json<CommandResponse<Vec<SearchSkill>>> {
    Json(state.service.extensions.search(request).await.into())
}
async fn scan_skill_imports(
    State(state): State<DevHttpState>,
) -> Json<CommandResponse<SkillDiscovery>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.scan_skill_imports())
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}
async fn check_skill_updates(
    State(state): State<DevHttpState>,
    Json(request): Json<CheckUpdatesRequest>,
) -> Json<CommandResponse<Vec<SkillUpdate>>> {
    Json(state.service.extensions.check_updates(request).await.into())
}
async fn list_skill_backups(
    State(state): State<DevHttpState>,
) -> Json<CommandResponse<Vec<ExtensionBackup>>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.list_backups())
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}
async fn preview_skill_operation(
    State(state): State<DevHttpState>,
    Json(request): Json<SkillOperationRequest>,
) -> Json<CommandResponse<ExtensionPlan>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.preview_skill(request))
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}
async fn list_mcp_servers(State(state): State<DevHttpState>) -> Json<CommandResponse<McpSnapshot>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.list_mcp())
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}
async fn scan_mcp_imports(State(state): State<DevHttpState>) -> Json<CommandResponse<McpScan>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.scan_mcp_imports())
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}
async fn validate_mcp_server(
    State(state): State<DevHttpState>,
    Json(request): Json<McpEdit>,
) -> Json<CommandResponse<Vec<Diagnostic>>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.validate_mcp(request))
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}
async fn preview_mcp_operation(
    State(state): State<DevHttpState>,
    Json(request): Json<McpOperationRequest>,
) -> Json<CommandResponse<ExtensionPlan>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.preview_mcp(request))
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}
async fn confirm_extension_operation(
    State(state): State<DevHttpState>,
    Json(request): Json<ConfirmExtensionRequest>,
) -> Json<CommandResponse<ExtensionStarted>> {
    Json(state.service.extensions.confirm(request).into())
}
async fn extension_operation_result(
    State(state): State<DevHttpState>,
    Json(request): Json<IdRequest>,
) -> Json<CommandResponse<ExtensionResult>> {
    let service = std::sync::Arc::clone(&state.service.extensions);
    Json(
        tokio::task::spawn_blocking(move || service.result(&request.id))
            .await
            .unwrap_or_else(|_| Err(err("failed", "操作执行任务失败")))
            .into(),
    )
}

async fn codex_usage(
    State(state): State<DevHttpState>,
    Json(request): Json<crate::usage::CodexUsageRequest>,
) -> Json<CommandResponse<crate::usage::CodexUsageReport>> {
    let service = std::sync::Arc::clone(&state.service.usage);
    Json(
        tokio::task::spawn_blocking(move || service.codex_usage(request))
            .await
            .unwrap_or_else(|_| Err(err("failed", "读取 Codex 用量失败")))
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use chrono::Utc;
    use serde_json::{json, Value};
    use tempfile::TempDir;
    use tokio_stream::StreamExt as _;
    use tower::ServiceExt;

    use crate::application::{
        ApplicationEnvironment, ApplicationService, ApplicationServiceOptions,
    };
    use crate::catalog::Catalog;
    use crate::executor::CommandExecutor;
    use crate::persistence::{AppPaths, PersistenceStore};
    use crate::providers::ProviderRegistry;

    use super::super::events::{
        BufferedExecutionEventSink, RefreshPhaseDto, RefreshProgressEventDto, RunOutputChunkDto,
        RunOutputEventDto, RunOutputStreamDto, RunStateEventDto, RunStateKindDto,
        ToolStateEventDto,
    };
    use super::*;

    #[derive(Default)]
    struct FakeEnvironment;

    impl ApplicationEnvironment for FakeEnvironment {
        fn resolve_program(
            &self,
            name: &str,
            user_override: Option<&Path>,
            _now: chrono::DateTime<Utc>,
        ) -> Result<PathBuf, String> {
            user_override
                .map(Path::to_path_buf)
                .ok_or_else(|| format!("{name} is unavailable"))
        }

        fn revision(&self) -> String {
            "environment-revision".into()
        }
    }

    struct Fixture {
        _temporary: TempDir,
        service: Arc<ApiService>,
        events: DevHttpEventBus,
        router: Router,
    }

    impl Fixture {
        fn new() -> Self {
            let temporary = TempDir::new().unwrap();
            let store = Arc::new(PersistenceStore::new(AppPaths::new(
                temporary.path().join("config"),
                temporary.path().join("data"),
                temporary.path().join("logs"),
            )));
            let events = DevHttpEventBus::new();
            let emitter: Arc<dyn ApiEventEmitter> = Arc::new(events.clone());
            let event_sink = Arc::new(BufferedExecutionEventSink::new(
                Arc::clone(&emitter),
                32,
                Duration::from_millis(50),
            ));
            let application = Arc::new(
                ApplicationService::new(
                    Arc::new(ProviderRegistry::new()),
                    Catalog::default(),
                    Arc::clone(&store),
                    CommandExecutor::new(Some(Arc::clone(&store)), event_sink, 4096),
                    Arc::new(FakeEnvironment),
                    ApplicationServiceOptions::default(),
                )
                .unwrap(),
            );
            let service = Arc::new(ApiService::new(application, store, emitter));
            let router = dev_http_router(Arc::clone(&service), events.clone());
            Self {
                _temporary: temporary,
                service,
                events,
                router,
            }
        }
    }

    async fn post(router: &Router, path: &str, body: Value) -> axum::response::Response {
        router
            .clone()
            .oneshot(
                Request::post(path)
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    async fn response_json(response: axum::response::Response) -> Value {
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn engine_api_test_reads_local_streaming_chat_from_both_engines() {
        let mock = Router::new()
            .route(
                "/v1/models",
                get(|| async { Json(json!({ "data": [{ "id": "splash-m1" }] })) }),
            )
            .route("/v1/chat/completions", post_mock_chat());
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });
        let fixture = Fixture::new();

        for model in [Some("llama-server"), None] {
            let response = post(&fixture.router, "/__dbox_http/commands/engine_api_test", json!({
                "port": port, "model": model, "apiKey": "fixture-only", "prompt": "你好", "maxTokens": 128,
            })).await;
            let result = response_json(response).await;
            assert_eq!(result["status"], "ok", "{result}");
            let data = &result["data"];
            assert_eq!(data["model"], model.unwrap_or("splash-m1"));
            assert_eq!(data["responsePreview"], "你好");
            assert_eq!(data["promptTokens"], 12);
            assert_eq!(data["completionTokens"], 2);
            assert_eq!(data["decodeTokensPerSecond"], 59.5);
            assert_eq!(data["prefillTokensPerSecond"], 812.25);
            assert_eq!(data["finishReason"], "stop");
            assert!(data["elapsedMs"].as_u64() >= data["firstTokenMs"].as_u64());
            if model.is_none() {
                assert_eq!(data["acceptedDraftTokens"], 4);
            }
        }
        let unauthorized = post(&fixture.router, "/__dbox_http/commands/engine_api_test", json!({
            "port": port, "model": "llama-server", "apiKey": null, "prompt": "你好", "maxTokens": 128,
        })).await;
        let error = response_json(unauthorized).await;
        assert_eq!(error["status"], "error");
        assert!(error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("HTTP 401"));
        task.abort();
    }

    fn post_mock_chat() -> axum::routing::MethodRouter {
        use axum::http::{header, HeaderMap, StatusCode};
        use axum::response::IntoResponse;

        axum::routing::post(
            |headers: HeaderMap, Json(request): Json<Value>| async move {
                if headers
                    .get(header::AUTHORIZATION)
                    .and_then(|value| value.to_str().ok())
                    != Some("Bearer fixture-only")
                {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                assert_eq!(headers[header::ACCEPT], "text/event-stream");
                assert_eq!(request["stream"], true);
                assert_eq!(request["stream_options"]["include_usage"], true);
                assert_eq!(
                    request["messages"][0],
                    json!({ "role": "user", "content": "你好" })
                );
                assert_eq!(request["max_tokens"], 128);

                let text = ": keepalive\r\n\r\ndata: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\r\n\r\n\
                        data: {\"choices\":[{\"delta\":{\"content\":\"你好\"}}]}\r\n\r\n";
                let timings = json!({"prompt_n":12,"predicted_n":2,"cache_n":0,
                                 "prompt_per_second":812.25,"predicted_per_second":59.5,
                                 "draft_n":5,"draft_n_accepted":4});
                let usage = json!({"prompt_tokens": 12, "completion_tokens": 2});
                let finish = if request["model"] == "splash-m1" {
                    format!(
                        "data: {}\n\ndata: {}\n\n",
                        json!({"choices":[{"finish_reason":"stop"}],"timings":timings}),
                        json!({"choices":[],"usage":usage})
                    )
                } else {
                    assert_eq!(request["model"], "llama-server");
                    format!(
                        "data: {}\n\n",
                        json!({"choices":[{"finish_reason":"stop"}],"usage":usage,"timings":timings})
                    )
                };
                let split = text.find('你').unwrap() + 1;
                let parts = [
                    text.as_bytes()[..split].to_vec(),
                    text.as_bytes()[split..].to_vec(),
                    finish.into_bytes(),
                    b"data: [DONE]\n\n".to_vec(),
                ];
                let stream = tokio_stream::iter(parts.into_iter().map(Ok::<_, Infallible>));
                (
                    [(header::CONTENT_TYPE, "text/event-stream; charset=utf-8")],
                    Body::from_stream(stream),
                )
                    .into_response()
            },
        )
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn llama_benchmark_runs_the_installed_binary_and_returns_both_rates() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let fixture = Fixture::new();
        let bin = fixture.service.llama_root.join("llama-b13132/bin");
        fs::create_dir_all(&bin).unwrap();
        let model = fixture._temporary.path().join("Qwen4 (Q4_K_M).gguf");
        fs::write(&model, "model fixture").unwrap();
        let bench = bin.join("llama-bench");
        fs::write(&bench, r#"#!/bin/sh
set -eu
test "$1" = -m
test -f "$2"
shift 2
test "$*" = '-p 2048 -n 128 -b 2048 -ub 1024 -r 3 -o json -fa 0'
printf '%s\n' '[{"n_prompt":0,"n_gen":128,"avg_ts":58.5,"stddev_ts":0.04},{"n_prompt":2048,"n_gen":0,"avg_ts":1049.15,"stddev_ts":6.1}]'
"#).unwrap();
        let server = bin.join("llama-server");
        fs::write(&server, "server fixture").unwrap();
        for binary in [bench, server] {
            fs::set_permissions(binary, fs::Permissions::from_mode(0o755)).unwrap();
        }

        let inventory = post(
            &fixture.router,
            "/__dbox_http/commands/llama_inventory",
            json!({}),
        )
        .await;
        assert_eq!(
            response_json(inventory).await["data"]["versions"][0]["benchAvailable"],
            true
        );
        let result = post(
            &fixture.router,
            "/__dbox_http/commands/llama_benchmark",
            json!({ "tag": "b13132", "modelPath": model, "promptTokens": 2048,
                    "generationTokens": 128, "microBatch": 1024, "flashAttention": false }),
        )
        .await;
        assert_eq!(
            response_json(result).await,
            json!({ "status": "ok", "data": {
            "prefill": { "tokensPerSecond": 1049.15, "stddev": 6.1 },
            "decode": { "tokensPerSecond": 58.5, "stddev": 0.04 },
        } })
        );
    }

    #[test]
    fn listener_is_always_bound_to_ipv4_loopback() {
        assert_eq!(*dev_http_address(DEV_HTTP_PORT).ip(), Ipv4Addr::LOCALHOST);
        assert_eq!(dev_http_address(DEV_HTTP_PORT), DEV_HTTP_ADDR);
    }

    #[test]
    fn no_sse_subscribers_is_not_an_emitter_error() {
        let events = DevHttpEventBus::new();
        assert!(events
            .emit(ApiEvent::ToolState(ToolStateEventDto {
                sequence: "1".into(),
                state_revision: "state".into(),
                tool_ids: vec![],
            }))
            .is_ok());
    }

    #[tokio::test]
    async fn router_exposes_every_typed_command_with_the_shared_envelope() {
        let fixture = Fixture::new();
        let settings = fixture.service.settings().unwrap();
        let manifest =
            "schema_version = 1\nid = \"dev-http-test\"\ndisplay_name = \"Dev HTTP Test\"\n";
        let cases = [
            ("snapshot", json!({}), "ok"),
            ("llama_inventory", json!({}), "ok"),
            ("llama_releases", json!({ "page": 0 }), "error"),
            ("llama_install", json!({ "tag": "../invalid" }), "error"),
            ("llama_remove", json!({ "tag": "../invalid" }), "error"),
            (
                "llama_benchmark",
                json!({ "tag": "../invalid", "modelPath": "", "promptTokens": 512,
                        "generationTokens": 128, "microBatch": 512, "flashAttention": true }),
                "error",
            ),
            (
                "refresh",
                json!({ "scope": { "scope": "all" }, "force": true }),
                "ok",
            ),
            ("preview", json!({ "selections": [] }), "error"),
            (
                "confirm",
                json!({ "planId": "invalid", "planHash": "invalid" }),
                "error",
            ),
            ("confirm_batch", json!({ "plans": [] }), "error"),
            (
                "confirm_batch",
                json!({ "plans": [{ "planId": "invalid", "planHash": "invalid" }] }),
                "error",
            ),
            ("cancel", json!({ "runId": "invalid run" }), "error"),
            ("run_history", json!({}), "ok"),
            ("run_log", json!({ "runId": "invalid run" }), "error"),
            ("settings", json!({}), "ok"),
            (
                "save_settings",
                serde_json::to_value(SaveSettingsRequestDto {
                    expected_revision: settings.revision,
                    settings: settings.settings,
                })
                .unwrap(),
                "ok",
            ),
            (
                "validate_manifest",
                json!({ "fileName": "dev-http-test.toml", "contents": manifest }),
                "ok",
            ),
            ("read_manifest", json!({ "fileName": "missing.toml" }), "ok"),
            (
                "save_manifest",
                json!({
                    "fileName": "dev-http-test.toml",
                    "contents": manifest,
                    "expectedRevision": null
                }),
                "ok",
            ),
        ];

        for (name, request, expected_status) in cases {
            let response = post(
                &fixture.router,
                &format!("/__dbox_http/commands/{name}"),
                request,
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK, "route {name}");
            let envelope = response_json(response).await;
            assert_eq!(envelope["status"], expected_status, "route {name}");
            assert!(
                envelope
                    .get(if expected_status == "ok" {
                        "data"
                    } else {
                        "error"
                    })
                    .is_some(),
                "route {name}"
            );
        }
    }

    #[tokio::test]
    async fn extension_http_contract_and_native_history_match_shared_service() {
        let fixture = Fixture::new();
        for (command, expected) in [
            (
                "list_skills",
                serde_json::to_value(fixture.service.extensions.list_skills().unwrap()).unwrap(),
            ),
            (
                "list_agent_targets",
                serde_json::to_value(fixture.service.extensions.targets().unwrap()).unwrap(),
            ),
            (
                "list_mcp_servers",
                serde_json::to_value(fixture.service.extensions.list_mcp().unwrap()).unwrap(),
            ),
            (
                "scan_mcp_imports",
                serde_json::to_value(fixture.service.extensions.scan_mcp_imports().unwrap())
                    .unwrap(),
            ),
        ] {
            let value = response_json(
                post(
                    &fixture.router,
                    &format!("/__dbox_http/commands/{command}"),
                    json!({}),
                )
                .await,
            )
            .await;
            assert_eq!(value, json!({"status":"ok", "data":expected}));
        }
        let request = json!({ "action":"import", "serverIds":[], "candidateIds":[], "targetIds":[], "enabled":true, "edit":null, "importJson":"{\"demo\":{\"command\":\"node\"}}", "backupId":null });
        let preview = response_json(
            post(
                &fixture.router,
                "/__dbox_http/commands/preview_mcp_operation",
                request,
            )
            .await,
        )
        .await;
        assert_eq!(preview["status"], "ok");
        let confirmation =
            json!({"planId":preview["data"]["planId"], "planHash":preview["data"]["planHash"]});
        let started = response_json(
            post(
                &fixture.router,
                "/__dbox_http/commands/confirm_extension_operation",
                confirmation,
            )
            .await,
        )
        .await;
        let id = started["data"]["runId"].as_str().unwrap();
        let result = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let result = fixture.service.extensions.result(id).unwrap();
                if result.status != "running" {
                    break result;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(result.status, "succeeded");
        let history = fixture.service.run_history().unwrap();
        assert_eq!(history.runs[0].subject, crate::domain::RunSubject::Mcp);
        assert_eq!(history.runs[0].tool_id, None);
        assert_eq!(history.runs[0].resource_names, vec!["demo"]);
        let wire = response_json(
            post(
                &fixture.router,
                "/__dbox_http/commands/extension_operation_result",
                json!({"id":id}),
            )
            .await,
        )
        .await;
        assert_eq!(wire["data"], serde_json::to_value(result).unwrap());
    }

    #[tokio::test]
    async fn snapshot_http_payload_matches_direct_service_serialization() {
        let fixture = Fixture::new();
        let direct = serde_json::to_value(fixture.service.snapshot().await.unwrap()).unwrap();
        let response = post(&fixture.router, "/__dbox_http/commands/snapshot", json!({})).await;
        let envelope = response_json(response).await;
        assert_eq!(envelope["data"], direct);
    }

    #[tokio::test]
    async fn malformed_json_and_unknown_routes_use_http_errors() {
        let fixture = Fixture::new();
        let health = fixture
            .router
            .clone()
            .oneshot(
                Request::get("/__dbox_http/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(health.status(), StatusCode::OK);
        assert_eq!(response_json(health).await, json!({ "status": "ok" }));

        let malformed = fixture
            .router
            .clone()
            .oneshot(
                Request::post("/__dbox_http/commands/refresh")
                    .header("content-type", "application/json")
                    .body(Body::from("{"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(malformed.status().is_client_error());

        let missing = fixture
            .router
            .clone()
            .oneshot(
                Request::get("/__dbox_http/missing")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn sse_preserves_all_event_names_and_json_payloads() {
        let fixture = Fixture::new();
        let response = fixture
            .router
            .clone()
            .oneshot(
                Request::get("/__dbox_http/events")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], "text/event-stream");
        let mut body = response.into_body().into_data_stream();
        assert_eq!(fixture.events.sender.receiver_count(), 1);
        let connected = tokio::time::timeout(Duration::from_secs(1), body.next())
            .await
            .expect("SSE must open before any application event")
            .unwrap()
            .unwrap();
        assert!(String::from_utf8_lossy(&connected).contains(": connected"));

        let cases = [
            (
                ApiEvent::RefreshProgress(RefreshProgressEventDto {
                    request_id: "request".into(),
                    sequence: "1".into(),
                    phase: RefreshPhaseDto::Progress,
                    message: "checking".into(),
                    provider_id: Some("provider".into()),
                    completed: Some(1),
                    total: Some(2),
                    stage: None,
                    package_name: None,
                    item_completed: None,
                    item_total: None,
                }),
                "refresh-progress",
                "\"requestId\":\"request\"",
            ),
            (
                ApiEvent::RunState(RunStateEventDto {
                    run_id: "run".into(),
                    sequence: "2".into(),
                    timestamp: "2026-08-28T00:00:00Z".into(),
                    state: RunStateKindDto::StateChanged {
                        status: "running".into(),
                    },
                }),
                "run-state",
                "\"runId\":\"run\"",
            ),
            (
                ApiEvent::RunOutput(RunOutputEventDto {
                    run_id: "run".into(),
                    first_sequence: "3".into(),
                    last_sequence: "3".into(),
                    timestamp: "2026-08-28T00:00:00Z".into(),
                    chunks: vec![RunOutputChunkDto {
                        sequence: "3".into(),
                        stream: RunOutputStreamDto::Stdout,
                        message: "hello".into(),
                    }],
                }),
                "run-output",
                "\"message\":\"hello\"",
            ),
            (
                ApiEvent::ToolState(ToolStateEventDto {
                    sequence: "4".into(),
                    state_revision: "state".into(),
                    tool_ids: vec!["tool".into()],
                }),
                "tool-state",
                "\"stateRevision\":\"state\"",
            ),
        ];

        for (event, name, payload_fragment) in cases {
            fixture.events.emit(event).unwrap();
            let chunk = tokio::time::timeout(Duration::from_secs(1), body.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let chunk = std::str::from_utf8(&chunk).unwrap();
            assert!(chunk.contains(&format!("event: {name}")), "{chunk}");
            assert!(chunk.contains(payload_fragment), "{chunk}");
        }

        drop(body);
        assert_eq!(fixture.events.sender.receiver_count(), 0);
        assert!(fixture
            .events
            .emit(ApiEvent::ToolState(ToolStateEventDto {
                sequence: "5".into(),
                state_revision: "state".into(),
                tool_ids: vec![],
            }))
            .is_ok());
    }
}
