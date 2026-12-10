use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;
use tokio::process::Command;
use tokio::sync::Mutex;

use super::{executable_in, real_dir, validate_tag};

const BATCH_SIZE: u32 = 2048;
const REPETITIONS: &str = "3";
static RUNNING: Mutex<()> = Mutex::const_new(());

#[derive(Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LlamaBenchmarkRequest {
    pub tag: String,
    pub model_path: String,
    pub prompt_tokens: u32,
    pub generation_tokens: u32,
    pub micro_batch: u32,
    pub flash_attention: Option<bool>,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LlamaBenchmarkResult {
    pub prefill: LlamaBenchmarkRate,
    pub decode: LlamaBenchmarkRate,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LlamaBenchmarkRate {
    // The benchmark JSON parser accepts finite values for both rates.
    #[specta(type = Number)]
    pub tokens_per_second: f64,
    #[specta(type = Number)]
    pub stddev: f64,
}

#[derive(Deserialize)]
struct BenchRow {
    n_prompt: u32,
    n_gen: u32,
    avg_ts: f64,
    stddev_ts: f64,
}

fn parse_results(
    stdout: &[u8],
    prompt: u32,
    generation: u32,
) -> Result<LlamaBenchmarkResult, String> {
    let rows: Vec<BenchRow> = serde_json::from_slice(stdout)
        .map_err(|error| format!("无法读取 llama-bench 的 JSON 输出：{error}"))?;
    let rate = |n_prompt, n_gen| {
        rows.iter()
            .find(|row| row.n_prompt == n_prompt && row.n_gen == n_gen)
            .map(|row| LlamaBenchmarkRate {
                tokens_per_second: row.avg_ts,
                stddev: row.stddev_ts,
            })
            .ok_or_else(|| format!("llama-bench 缺少结果（预填充 {n_prompt}，解码 {n_gen}）"))
    };
    Ok(LlamaBenchmarkResult {
        prefill: rate(prompt, 0)?,
        decode: rate(0, generation)?,
    })
}

fn benchmark_paths(
    root: &Path,
    request: &LlamaBenchmarkRequest,
) -> Result<(PathBuf, PathBuf), String> {
    let dir = root.join(format!("llama-{}", request.tag));
    if !real_dir(root).map_err(|error| error.to_string())?
        || !real_dir(&dir).map_err(|error| error.to_string())?
    {
        return Err(format!("未安装 {}", request.tag));
    }
    let program = executable_in(&dir, "llama-bench")
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("{} 缺少可执行的 llama-bench", request.tag))?;
    let model = PathBuf::from(&request.model_path);
    if !model.is_absolute()
        || !model
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("gguf"))
        || !model.is_file()
    {
        return Err("请选择存在的本地 GGUF 模型文件".into());
    }
    Ok((program, model))
}

pub async fn benchmark(
    root: &Path,
    request: LlamaBenchmarkRequest,
) -> Result<LlamaBenchmarkResult, String> {
    validate_tag(&request.tag)?;
    if [request.prompt_tokens, request.generation_tokens]
        .iter()
        .any(|tokens| !(1..=i32::MAX as u32).contains(tokens))
        || !(1..=BATCH_SIZE).contains(&request.micro_batch)
    {
        return Err(format!(
            "token 数必须是正整数，微批大小须在 1 到 {BATCH_SIZE} 之间"
        ));
    }

    let _run = RUNNING.try_lock().map_err(|_| "已有性能测试正在运行")?;
    let (program, model) = benchmark_paths(root, &request)?;
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .arg("-m")
        .arg(model)
        .args(["-p", &request.prompt_tokens.to_string()])
        .args(["-n", &request.generation_tokens.to_string()])
        .args(["-b", &BATCH_SIZE.to_string()])
        .args(["-ub", &request.micro_batch.to_string()])
        .args(["-r", REPETITIONS, "-o", "json"]);
    if let Some(enabled) = request.flash_attention {
        command.args(["-fa", if enabled { "1" } else { "0" }]);
    }

    let output = tokio::time::timeout(Duration::from_secs(600), command.output())
        .await
        .map_err(|_| "llama-bench 测试超时（10 分钟）")?
        .map_err(|error| format!("无法运行 llama-bench：{error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut lines: Vec<_> = stderr.trim().lines().rev().take(8).collect();
        lines.reverse();
        return Err(format!(
            "llama-bench 运行失败（{}）\n{}",
            output.status,
            lines.join("\n")
        ));
    }
    parse_results(
        &output.stdout,
        request.prompt_tokens,
        request.generation_tokens,
    )
}
