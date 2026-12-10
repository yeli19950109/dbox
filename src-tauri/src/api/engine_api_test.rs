use std::time::{Duration, Instant};

use reqwest::{header, redirect, Client, RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use specta::Type;
use specta_typescript::Number;

use super::{ApiErrorCode, ApiErrorDto};

const MAX_PROMPT_BYTES: usize = 256 * 1024;
const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const MAX_PREVIEW_BYTES: usize = 4096;

#[derive(Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EngineApiTestRequest {
    pub port: u16,
    pub api_key: Option<String>,
    pub model: Option<String>,
    pub prompt: String,
    pub max_tokens: u32,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EngineApiTestResult {
    pub model: String,
    pub first_token_ms: u32,
    pub elapsed_ms: u32,
    pub prompt_tokens: Option<u32>,
    pub completion_tokens: Option<u32>,
    pub cached_tokens: Option<u32>,
    #[specta(type = Option<Number>)]
    pub prefill_tokens_per_second: Option<f64>,
    #[specta(type = Option<Number>)]
    pub decode_tokens_per_second: Option<f64>,
    pub draft_tokens: Option<u32>,
    pub accepted_draft_tokens: Option<u32>,
    pub finish_reason: Option<String>,
    pub response_preview: String,
}

#[derive(Default, Deserialize)]
struct Usage {
    prompt_tokens: Option<u32>,
    completion_tokens: Option<u32>,
}

#[derive(Default, Deserialize)]
struct Timings {
    prompt_n: Option<u32>,
    predicted_n: Option<u32>,
    cache_n: Option<u32>,
    prompt_per_second: Option<f64>,
    predicted_per_second: Option<f64>,
    draft_n: Option<u32>,
    draft_n_accepted: Option<u32>,
}

#[derive(Deserialize)]
struct ChatChunk {
    model: Option<String>,
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<Usage>,
    timings: Option<Timings>,
    error: Option<Value>,
}

#[derive(Deserialize)]
struct Choice {
    delta: Option<Delta>,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct Delta {
    content: Option<String>,
    reasoning_content: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn engine_api_test(
    request: EngineApiTestRequest,
) -> Result<EngineApiTestResult, ApiErrorDto> {
    if request.port == 0
        || !(1..=8192).contains(&request.max_tokens)
        || request.prompt.trim().is_empty()
        || request.prompt.len() > MAX_PROMPT_BYTES
    {
        return Err(ApiErrorDto::new(
            ApiErrorCode::InvalidRequest,
            "请输入有效的端口、提示词和输出 token 上限。",
            false,
        ));
    }
    run(request)
        .await
        .map_err(|message| ApiErrorDto::new(ApiErrorCode::Unavailable, message, true))
}

async fn run(request: EngineApiTestRequest) -> Result<EngineApiTestResult, String> {
    // Keep credentials and prompts on this Mac, even when proxy settings are present.
    let client = Client::builder()
        .no_proxy()
        .redirect(redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(network_error)?;
    let base = format!("http://127.0.0.1:{}/v1", request.port);
    let auth = |builder: RequestBuilder| match request
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
    {
        Some(key) => builder.bearer_auth(key),
        None => builder,
    };
    let model = match request
        .model
        .as_deref()
        .map(str::trim)
        .filter(|model| !model.is_empty())
    {
        Some(model) => model.to_owned(),
        None => {
            let response = send(
                auth(client.get(format!("{base}/models"))).timeout(Duration::from_secs(10)),
                "/v1/models",
            )
            .await?;
            first_model(response).await?
        }
    };

    let started = Instant::now();
    let response = send(
        auth(client.post(format!("{base}/chat/completions")))
            .header(header::ACCEPT, "text/event-stream")
            .json(&json!({
                "model": model,
                "messages": [{ "role": "user", "content": request.prompt }],
                "max_tokens": request.max_tokens,
                "temperature": 0,
                "stream": true,
                "stream_options": { "include_usage": true },
            })),
        "/v1/chat/completions",
    )
    .await?;
    if !response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(';')
                .next()
                .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("text/event-stream"))
        })
    {
        return Err("聊天接口未返回 SSE 流式响应。".into());
    }
    read_chat(response, model, started).await
}

async fn send(request: RequestBuilder, endpoint: &str) -> Result<Response, String> {
    let response = request.send().await.map_err(network_error)?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let hint = match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => "，请检查 API Key",
        StatusCode::SERVICE_UNAVAILABLE => "，请确认模型已加载",
        _ => "",
    };
    Err(format!("{endpoint} 返回 HTTP {}{hint}。", status.as_u16()))
}

fn network_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "接口请求超时。".into()
    } else if error.is_connect() {
        "无法连接本机服务，请检查引擎是否已启动及端口是否正确。".into()
    } else {
        "无法发送或读取接口请求。".into()
    }
}

async fn first_model(mut response: Response) -> Result<String, String> {
    #[derive(Deserialize)]
    struct ModelList {
        data: Vec<Model>,
    }
    #[derive(Deserialize)]
    struct Model {
        id: String,
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network_error)? {
        check_response_size(bytes.len() + chunk.len())?;
        bytes.extend_from_slice(&chunk);
    }
    let models: ModelList =
        serde_json::from_slice(&bytes).map_err(|_| "/v1/models 返回了无效的模型列表。")?;
    models
        .data
        .into_iter()
        .map(|model| model.id)
        .find(|id| !id.trim().is_empty())
        .ok_or_else(|| "/v1/models 未列出可用模型。".into())
}

async fn read_chat(
    mut response: Response,
    mut model: String,
    started: Instant,
) -> Result<EngineApiTestResult, String> {
    let mut pending = Vec::new();
    let mut data = Vec::new();
    let mut received = 0;
    let mut done = false;
    let mut finish_reason = None;
    let mut first_token_ms = None;
    let mut usage = Usage::default();
    let mut timings = Timings::default();
    let mut response_preview = String::new();
    let mut preview_truncated = false;
    'stream: while let Some(chunk) = response.chunk().await.map_err(network_error)? {
        received += chunk.len();
        check_response_size(received)?;
        pending.extend_from_slice(&chunk);
        let Some(end) = pending.iter().rposition(|byte| *byte == b'\n') else {
            continue;
        };
        for line in pending[..end].split(|byte| *byte == b'\n') {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if let Some(value) = line.strip_prefix(b"data:") {
                if !data.is_empty() {
                    data.push(b'\n');
                }
                data.extend_from_slice(value.strip_prefix(b" ").unwrap_or(value));
            }
            if !line.is_empty() || data.is_empty() {
                continue;
            }
            if data == b"[DONE]" {
                done = true;
                break 'stream;
            }
            let chunk: ChatChunk =
                serde_json::from_slice(&data).map_err(|_| "引擎返回了无效的聊天流数据。")?;
            data.clear();
            if chunk.error.is_some() {
                return Err("引擎在生成过程中返回错误，请查看服务端日志。".into());
            }
            if let Some(name) = chunk.model.filter(|name| !name.is_empty()) {
                model = name;
            }
            if let Some(value) = chunk.usage {
                usage = value;
            }
            if let Some(value) = chunk.timings {
                timings = value;
            }
            for choice in chunk.choices {
                if choice.finish_reason.is_some() {
                    finish_reason = choice.finish_reason;
                }
                let Some(delta) = choice.delta else { continue };
                let content = delta.content.as_deref().unwrap_or_default();
                if !content.is_empty()
                    || delta.reasoning_content.is_some_and(|text| !text.is_empty())
                {
                    first_token_ms.get_or_insert_with(|| elapsed_ms(started));
                }
                if !preview_truncated {
                    let room = MAX_PREVIEW_BYTES - response_preview.len();
                    response_preview.push_str(&content[..content.floor_char_boundary(room)]);
                    if content.len() > room {
                        response_preview.push('…');
                        preview_truncated = true;
                    }
                }
            }
        }
        pending.drain(..=end);
    }
    if !done && finish_reason.is_none() {
        return Err("聊天流在结束前断开。".into());
    }
    let first_token_ms = first_token_ms.ok_or("引擎没有返回生成内容。")?;
    Ok(EngineApiTestResult {
        model,
        first_token_ms,
        elapsed_ms: elapsed_ms(started),
        finish_reason,
        response_preview,
        prompt_tokens: usage.prompt_tokens.or(timings.prompt_n),
        completion_tokens: usage.completion_tokens.or(timings.predicted_n),
        cached_tokens: timings.cache_n,
        prefill_tokens_per_second: timings.prompt_per_second.filter(|rate| *rate > 0.0),
        decode_tokens_per_second: timings.predicted_per_second.filter(|rate| *rate > 0.0),
        draft_tokens: timings.draft_n,
        accepted_draft_tokens: timings.draft_n_accepted,
    })
}

fn check_response_size(bytes: usize) -> Result<(), String> {
    if bytes > MAX_RESPONSE_BYTES {
        Err("接口响应超过 4 MiB。".into())
    } else {
        Ok(())
    }
}

fn elapsed_ms(started: Instant) -> u32 {
    started.elapsed().as_millis().min(u32::MAX as u128) as u32
}
