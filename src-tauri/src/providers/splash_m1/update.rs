use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;

use super::{
    archive_name, installed_at, splash_version, valid_archive, validate_release_dir, Installed,
    REPOSITORY,
};

/// Run in a separate process so the usual update executor can cancel it and collect its log.
pub async fn run_update_helper(args: &[String]) -> Result<(), String> {
    let [launcher, root, previous, target, digest, size] = args else {
        return Err("Splash M1 更新参数无效".into());
    };
    let size = size
        .parse()
        .ok()
        .filter(|size| valid_archive(*size, digest))
        .ok_or("Splash M1 安装包的大小或 SHA-256 无效")?;
    let from = splash_version(previous).ok_or("当前 Splash M1 版本无效")?;
    let to = splash_version(target).ok_or("目标 Splash M1 版本无效")?;
    if to <= from {
        return Err("Splash M1 只能更新到更高版本".into());
    }
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Err("Splash M1 安装包需要 Apple Silicon Mac".into());
    }
    let os = std::process::Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .map_err(|error| error.to_string())?;
    let os_version = String::from_utf8_lossy(&os.stdout);
    let mut parts = os_version.trim().split('.');
    let major = parts
        .next()
        .and_then(|part| part.parse::<u32>().ok())
        .unwrap_or(0);
    let minor = parts
        .next()
        .and_then(|part| part.parse::<u32>().ok())
        .unwrap_or(0);
    if !os.status.success() || (major, minor) < (26, 4) {
        return Err("Splash M1 安装包需要 macOS 26.4 或更高版本".into());
    }

    let launcher = Path::new(launcher);
    let expected = Installed {
        root: PathBuf::from(root),
        version: previous.clone(),
    };
    ensure_current(launcher, &expected).await?;
    let staging = tempfile::Builder::new()
        .prefix(".dbox-splash-")
        .tempdir_in(&expected.root)
        .map_err(|error| error.to_string())?;
    let filename = archive_name(target);
    let archive = staging.path().join(&filename);
    let url = format!("https://github.com/{REPOSITORY}/releases/download/{target}/{filename}");
    println!("Downloading {filename} ({size} bytes)");
    download_and_verify(&url, &archive, size, digest).await?;
    println!("Verified release SHA-256. Extracting {target}.");

    let unpacked = staging.path().join("release");
    tokio::fs::create_dir(&unpacked)
        .await
        .map_err(|error| error.to_string())?;
    let output = tokio::process::Command::new("/usr/bin/tar")
        .args(["--no-same-owner", "--no-same-permissions", "-xzf"])
        .arg(&archive)
        .arg("-C")
        .arg(&unpacked)
        .args(["--strip-components", "1"])
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "解压 Splash M1 失败：{}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    publish(launcher, &expected, target, staging.path(), &unpacked).await?;
    println!("Splash M1 {target} is active. Existing releases were preserved.");
    Ok(())
}

async fn download_and_verify(
    url: &str,
    path: &Path,
    size: u64,
    digest: &str,
) -> Result<(), String> {
    let output = tokio::process::Command::new("/usr/bin/curl")
        .args([
            "--disable",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "15",
            "--max-time",
            "600",
            "--max-filesize",
            &size.to_string(),
            "--output",
        ])
        .arg(path)
        .arg(url)
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "下载 Splash M1 失败：{}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let mut archive = tokio::fs::File::open(path)
        .await
        .map_err(|error| error.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut total = 0;
    loop {
        let count = archive
            .read(&mut buffer)
            .await
            .map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > size {
            return Err("Splash M1 安装包超出发布大小".into());
        }
        hash.update(&buffer[..count]);
    }
    if total != size || digest != format!("sha256:{:x}", hash.finalize()) {
        return Err("Splash M1 安装包大小或 SHA-256 校验失败".into());
    }
    Ok(())
}

async fn ensure_current(launcher: &Path, expected: &Installed) -> Result<(), String> {
    let installed = installed_at(launcher)
        .await
        .map_err(|error| error.to_string())?;
    if installed != *expected {
        return Err("Splash M1 安装已变更，请刷新后重试".into());
    }
    Ok(())
}

async fn validate_payload(dir: &Path, version: &str) -> Result<(), String> {
    validate_release_dir(dir, version)
        .await
        .map_err(|error| error.to_string())?;
    for name in ["python/bin/python3", "install/launcher.py", "engine/splash"] {
        let path = tokio::fs::canonicalize(dir.join(name))
            .await
            .map_err(|error| format!("Splash M1 缺少 {name}：{error}"))?;
        if !path.starts_with(dir) || !path.is_file() {
            return Err(format!("Splash M1 发布文件无效：{name}"));
        }
    }
    Ok(())
}

#[cfg(unix)]
pub(super) async fn publish(
    launcher: &Path,
    expected: &Installed,
    target: &str,
    staging: &Path,
    unpacked: &Path,
) -> Result<(), String> {
    validate_payload(unpacked, target).await?;
    let root = expected.root.clone();
    let _lock = tokio::task::spawn_blocking(move || {
        let lock = std::fs::File::open(root)?;
        lock.lock()?;
        Ok::<_, std::io::Error>(lock)
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())?;
    ensure_current(launcher, expected).await?;

    let destination = expected.root.join(target);
    let link = staging.join("current-next");
    std::os::unix::fs::symlink(target, &link).map_err(|error| error.to_string())?;
    match tokio::fs::symlink_metadata(&destination).await {
        Ok(_) => validate_payload(&destination, target).await?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            tokio::fs::rename(unpacked, &destination)
                .await
                .map_err(|error| error.to_string())?;
        }
        Err(error) => return Err(error.to_string()),
    }
    tokio::fs::rename(link, expected.root.join("current"))
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(unix))]
async fn publish(_: &Path, _: &Installed, _: &str, _: &Path, _: &Path) -> Result<(), String> {
    Err("Splash M1 安装包需要 Apple Silicon Mac".into())
}
