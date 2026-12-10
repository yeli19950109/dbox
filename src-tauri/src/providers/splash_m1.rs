//! Updates the CLI layout created by paperniuk/splash's install-m1.sh.
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use async_trait::async_trait;
use semver::Version;
use serde::Deserialize;

use super::github_releases::{read_limited, GitHubReleaseClient, Release};
use super::{
    ProviderCapabilities, ProviderError, ProviderOperation, ProviderStatus, ProviderUpdatePlan,
    ProviderUpdateRequest, Recoverability, ToolProvider, UpdateCheck,
};
use crate::domain::{
    ComponentId, Installation, InstallationScope, PackageCoordinate, PackageKind, ProviderId,
};
use crate::version::{ComponentStatus, StatusReason, VersionValue};

mod update;
pub use update::run_update_helper;

pub const SPLASH_M1_PROVIDER_ID: &str = "splash-m1";
pub const UPDATE_ARGUMENT: &str = "--update-splash-m1";
const REPOSITORY: &str = "paperniuk/splash";
const MAX_ARCHIVE: u64 = 512 * 1024 * 1024;

pub struct SplashM1Provider {
    launcher: PathBuf,
    worker: PathBuf,
    releases: GitHubReleaseClient,
    checked: Mutex<Option<CheckedUpdate>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Installed {
    root: PathBuf,
    version: String,
}

#[derive(Clone)]
struct CheckedUpdate {
    installed: Installed,
    version: String,
    size: u64,
    digest: String,
}

impl SplashM1Provider {
    pub fn new(launcher: PathBuf, worker: PathBuf) -> Self {
        Self {
            launcher,
            worker,
            releases: GitHubReleaseClient::new(),
            checked: Mutex::new(None),
        }
    }

    fn installation(&self, installed: &Installed) -> Installation {
        let mut installation = Installation::new(
            self.id(),
            PackageCoordinate::new(PackageKind::Other("direct_cli".into()), "splash-m1")
                .expect("static Splash package name"),
            InstallationScope::User,
        )
        .expect("static Splash installation ID");
        installation.install_path = Some(self.launcher.clone());
        installation.installed_version = Some(VersionValue::new(&installed.version));
        installation
    }

    async fn check(&self, installation: &Installation) -> Result<VersionValue, StatusReason> {
        let installed = installed_at(&self.launcher).await.map_err(|error| {
            StatusReason::new("splash_installation_invalid", error.to_string(), false)
        })?;
        if self.installation(&installed) != *installation {
            return Err(StatusReason::new(
                "scan_required",
                "Splash M1 安装已变更，请重新扫描",
                true,
            ));
        }
        let release = self.releases.latest(REPOSITORY).await?;
        let (latest, checked) = check_release(installed, release)?;
        *self.checked.lock().expect("Splash update mutex") = checked;
        Ok(latest)
    }
}

#[async_trait]
impl ToolProvider for SplashM1Provider {
    fn id(&self) -> ProviderId {
        ProviderId::new(SPLASH_M1_PROVIDER_ID).expect("static Splash provider ID")
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            full_scan: true,
            check_updates: true,
            update: true,
            ..Default::default()
        }
    }

    async fn probe(&self) -> Result<ProviderStatus, ProviderError> {
        Ok(ProviderStatus {
            available: self.launcher.is_file(),
            version: None,
            detail: Some("splash-m1 CLI".into()),
        })
    }

    async fn scan(&self) -> Result<Vec<Installation>, ProviderError> {
        *self.checked.lock().expect("Splash update mutex") = None;
        match installed_at(&self.launcher).await {
            Ok(installed) => Ok(vec![self.installation(&installed)]),
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound && !self.launcher.exists() =>
            {
                Ok(vec![])
            }
            Err(error) => Err(provider_error(ProviderOperation::Scan, &error.to_string())),
        }
    }

    async fn check_updates(
        &self,
        installations: &[Installation],
    ) -> Result<Vec<UpdateCheck>, ProviderError> {
        *self.checked.lock().expect("Splash update mutex") = None;
        let mut checks = Vec::with_capacity(installations.len());
        for installation in installations {
            let (latest_version, status) = match self.check(installation).await {
                Ok(latest) => {
                    let status = ComponentStatus::from_versions(
                        installation.installed_version.as_ref(),
                        Some(&latest),
                    );
                    (Some(latest), status)
                }
                Err(reason) => (None, ComponentStatus::CheckFailed { reason }),
            };
            checks.push(UpdateCheck {
                installation_id: installation.id.clone(),
                component_id: ComponentId::new("core").expect("static component ID"),
                installed_version: installation.installed_version.clone(),
                latest_version,
                status,
            });
        }
        Ok(checks)
    }

    async fn plan_update(
        &self,
        request: ProviderUpdateRequest,
    ) -> Result<ProviderUpdatePlan, ProviderError> {
        let operation = ProviderOperation::PlanUpdate;
        let checked = self
            .checked
            .lock()
            .expect("Splash update mutex")
            .clone()
            .ok_or_else(|| provider_error(operation, "请先刷新并检查 Splash M1 是否有更新"))?;
        if request.installation_id != self.installation(&checked.installed).id
            || request.component_id.as_str() != "core"
            || request.strategy_id.as_str() != "provider-default"
            || request
                .target_version
                .as_ref()
                .is_some_and(|target| target.raw() != checked.version)
        {
            return Err(provider_error(
                operation,
                "Splash M1 仅支持更新到已检查的发布版本",
            ));
        }
        let installed = installed_at(&self.launcher)
            .await
            .map_err(|error| provider_error(operation, &error.to_string()))?;
        if installed != checked.installed {
            return Err(provider_error(
                operation,
                "Splash M1 安装已变更，请刷新后重试",
            ));
        }
        Ok(ProviderUpdatePlan {
            provider_id: self.id(),
            installation_id: request.installation_id,
            component_id: request.component_id,
            strategy_id: request.strategy_id,
            program: self.worker.to_string_lossy().into_owned(),
            args: vec![
                UPDATE_ARGUMENT.into(),
                self.launcher.to_string_lossy().into_owned(),
                installed.root.to_string_lossy().into_owned(),
                installed.version,
                checked.version,
                checked.digest,
                checked.size.to_string(),
            ],
        })
    }

    async fn validate_update_plan(&self, plan: &ProviderUpdatePlan) -> Result<(), ProviderError> {
        let current = self
            .plan_update(ProviderUpdateRequest {
                installation_id: plan.installation_id.clone(),
                component_id: plan.component_id.clone(),
                strategy_id: plan.strategy_id.clone(),
                target_version: None,
            })
            .await?;
        if current == *plan {
            Ok(())
        } else {
            Err(provider_error(
                ProviderOperation::PlanUpdate,
                "Splash M1 更新计划已变更，请重新预览",
            ))
        }
    }
}

fn provider_error(operation: ProviderOperation, message: &str) -> ProviderError {
    ProviderError::new(
        ProviderId::new(SPLASH_M1_PROVIDER_ID).expect("static Splash provider ID"),
        operation,
        Recoverability::RequiresConfiguration,
        message,
    )
}

fn splash_version(tag: &str) -> Option<Version> {
    let version = Version::parse(tag).ok()?;
    let suffix = version.pre.as_str();
    (version.build.is_empty()
        && (suffix == "m1"
            || suffix
                .strip_prefix("m1.")
                .is_some_and(|number| number.bytes().all(|byte| byte.is_ascii_digit()))))
    .then_some(version)
}

fn archive_name(tag: &str) -> String {
    format!("splash-{tag}-arm64-macos26.tar.gz")
}

fn valid_archive(size: u64, digest: &str) -> bool {
    (1..=MAX_ARCHIVE).contains(&size)
        && digest.strip_prefix("sha256:").is_some_and(|hash| {
            hash.len() == 64
                && hash
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
        })
}

fn check_release(
    installed: Installed,
    release: Release,
) -> Result<(VersionValue, Option<CheckedUpdate>), StatusReason> {
    let remote = splash_version(&release.tag_name)
        .filter(|_| !release.draft && !release.prerelease)
        .ok_or_else(|| {
            StatusReason::new(
                "splash_release_invalid",
                "未找到稳定的 Splash M1 发布版本",
                false,
            )
        })?;
    let latest = VersionValue::new(&release.tag_name);
    if remote <= splash_version(&installed.version).expect("validated installed version") {
        return Ok((latest, None));
    }
    let filename = archive_name(&release.tag_name);
    let (size, digest) = release
        .assets
        .into_iter()
        .find(|asset| asset.name == filename)
        .and_then(|asset| asset.digest.map(|digest| (asset.size, digest)))
        .filter(|(size, digest)| valid_archive(*size, digest))
        .ok_or_else(|| {
            StatusReason::new(
                "splash_asset_missing",
                "Splash M1 发布缺少可校验的 arm64 CLI 安装包",
                false,
            )
        })?;
    Ok((
        latest,
        Some(CheckedUpdate {
            installed,
            version: release.tag_name,
            size,
            digest,
        }),
    ))
}

async fn installed_at(launcher: &Path) -> std::io::Result<Installed> {
    let bytes = read_limited(launcher, 16 * 1024).await?;
    let script = std::str::from_utf8(&bytes).map_err(std::io::Error::other)?;
    let root = script
        .lines()
        .find_map(|line| {
            let (root, launcher) = line
                .strip_prefix("exec \"")?
                .split_once("/current/python/bin/python3\" -u \"")?;
            (launcher == format!("{root}/current/install/launcher.py\" \"$@\""))
                .then_some(PathBuf::from(root))
        })
        .filter(|root| root.is_absolute())
        .ok_or_else(|| std::io::Error::other("未识别到 install-m1.sh 创建的 splash-m1 启动器"))?;
    let root = tokio::fs::canonicalize(root).await?;
    let target = tokio::fs::read_link(root.join("current")).await?;
    let version = target
        .to_str()
        .filter(|tag| splash_version(tag).is_some())
        .ok_or_else(|| std::io::Error::other("Splash M1 的 current 链接未指向版本目录"))?;
    validate_release_dir(&root.join(version), version).await?;
    Ok(Installed {
        root,
        version: version.into(),
    })
}

async fn validate_release_dir(dir: &Path, expected: &str) -> std::io::Result<()> {
    #[derive(Deserialize)]
    struct Metadata {
        version: String,
    }
    let metadata = dir.join("release.json");
    if !tokio::fs::symlink_metadata(dir).await?.is_dir()
        || !tokio::fs::symlink_metadata(&metadata).await?.is_file()
    {
        return Err(std::io::Error::other("Splash M1 发布目录不完整"));
    }
    let release: Metadata = serde_json::from_slice(&read_limited(&metadata, 16 * 1024).await?)?;
    if release.version != expected {
        return Err(std::io::Error::other(
            "Splash M1 release.json 中的版本不匹配",
        ));
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::super::github_releases::ReleaseAsset;
    use super::*;
    use crate::domain::StrategyId;

    fn payload(dir: &Path, version: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(
            dir.join("release.json"),
            format!(r#"{{"version":"{version}"}}"#),
        )
        .unwrap();
        for name in ["python/bin/python3", "install/launcher.py", "engine/splash"] {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "fixture").unwrap();
        }
    }

    #[tokio::test]
    async fn plans_only_the_checked_cli_release_and_keeps_the_previous_installation() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap().join("Splash M1");
        payload(&root.join("1.7.8-m1"), "1.7.8-m1");
        symlink("1.7.8-m1", root.join("current")).unwrap();
        let launcher = temp.path().join("splash-m1");
        let script = format!(
            "#!/bin/sh\nexec \"{0}/current/python/bin/python3\" -u \"{0}/current/install/launcher.py\" \"$@\"\n",
            root.display()
        );
        fs::write(&launcher, &script).unwrap();
        let provider = SplashM1Provider::new(launcher.clone(), PathBuf::from("/test/dbox"));
        let installation = provider.scan().await.unwrap().pop().unwrap();
        assert_eq!(installation.installed_version.unwrap().raw(), "1.7.8-m1");
        let installed = installed_at(&launcher).await.unwrap();
        let version = "1.8.0-m1";
        let digest = format!("sha256:{}", "a".repeat(64));
        let (_, checked) = check_release(
            installed.clone(),
            Release {
                tag_name: version.into(),
                draft: false,
                prerelease: false,
                assets: vec![ReleaseAsset {
                    name: archive_name(version),
                    size: 42,
                    digest: Some(digest.clone()),
                }],
            },
        )
        .unwrap();
        *provider.checked.lock().unwrap() = checked;
        let plan = provider
            .plan_update(ProviderUpdateRequest {
                installation_id: installation.id,
                component_id: ComponentId::new("core").unwrap(),
                strategy_id: StrategyId::new("provider-default").unwrap(),
                target_version: Some(VersionValue::new(version)),
            })
            .await
            .unwrap();
        assert_eq!(&plan.args[3..], &["1.7.8-m1", version, &digest, "42"]);
        provider.validate_update_plan(&plan).await.unwrap();

        let stage = temp.path().canonicalize().unwrap().join("staging");
        let unpacked = stage.join("release");
        payload(&unpacked, "1.9.0-m1");
        assert!(
            update::publish(&launcher, &installed, version, &stage, &unpacked)
                .await
                .is_err()
        );
        assert_eq!(installed_at(&launcher).await.unwrap(), installed);

        payload(&unpacked, version);
        update::publish(&launcher, &installed, version, &stage, &unpacked)
            .await
            .unwrap();
        assert_eq!(installed_at(&launcher).await.unwrap().version, version);
        assert!(root.join("1.7.8-m1/release.json").is_file());
        assert_eq!(fs::read_to_string(&launcher).unwrap(), script);
        assert!(provider.validate_update_plan(&plan).await.is_err());
    }

    #[test]
    fn rejects_other_release_channels_and_unverified_archives() {
        let installed = Installed {
            root: PathBuf::from("/splash"),
            version: "1.7.8-m1.2".into(),
        };
        let release = |tag: &str, digest| Release {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
            assets: vec![ReleaseAsset {
                name: archive_name(tag),
                size: 42,
                digest,
            }],
        };
        assert!(check_release(installed.clone(), release("1.8.0", None)).is_err());
        assert!(check_release(installed.clone(), release("1.8.0-m1", None)).is_err());
        assert!(
            check_release(installed.clone(), release("1.7.8-m1.2", None))
                .unwrap()
                .1
                .is_none()
        );
        assert!(check_release(
            installed,
            release("1.7.8-m1.10", Some(format!("sha256:{}", "b".repeat(64))))
        )
        .unwrap()
        .1
        .is_some());
    }
}
