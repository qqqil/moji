//! 检查 GitHub Releases 上是否有新版本。

use std::process::Command;

use serde_json::Value;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
/// 发布 Release 的 GitHub 仓库（`owner/name`），需与 AUR `moji-bin` 的源地址一致。
pub const GITHUB_REPO: &str = "qqqil/moji";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available { version: String, url: String },
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub url: String,
}

pub fn latest_release_url() -> String {
    format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest")
}

/// 通过系统 `curl` 读取最新 Release，避免为一次性请求引入 TLS 依赖。
pub fn fetch_latest() -> Result<Release, String> {
    let mut command = Command::new("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .arg("-fsSL")
        .arg("--max-time")
        .arg("20")
        .arg("-H")
        .arg("Accept: application/vnd.github+json")
        .arg("-H")
        .arg(format!("User-Agent: moji/{CURRENT_VERSION}"))
        .arg(latest_release_url())
        .output()
        .map_err(|error| format!("无法运行 curl：{error}"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        let message = message.trim();
        return Err(if message.is_empty() {
            format!("请求发布信息失败：{}", output.status)
        } else {
            format!(
                "请求发布信息失败：{}",
                message.chars().take(300).collect::<String>()
            )
        });
    }
    let body = String::from_utf8_lossy(&output.stdout);
    parse_release(&body)
}

pub fn parse_release(body: &str) -> Result<Release, String> {
    let value: Value =
        serde_json::from_str(body).map_err(|error| format!("解析发布信息失败：{error}"))?;
    let tag = value
        .get("tag_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .ok_or_else(|| "发布信息缺少版本号".to_string())?;
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if version.is_empty() {
        return Err("发布信息缺少版本号".to_string());
    }
    let url = value
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|url| url.starts_with("https://"))
        .ok_or_else(|| "发布信息缺少页面地址".to_string())?;
    Ok(Release {
        version,
        url: url.to_string(),
    })
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    version_parts(latest) > version_parts(current)
}

fn version_parts(text: &str) -> Vec<u64> {
    let core = text.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next().unwrap_or_default();
    let mut parts = core
        .split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect::<Vec<_>>();
    while parts.len() < 3 {
        parts.push(0);
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_latest_release_tag_and_page() {
        let body = r#"{
            "tag_name": "v0.2.0",
            "html_url": "https://github.com/qqqil/moji/releases/tag/v0.2.0"
        }"#;
        let release = parse_release(body).expect("release");
        assert_eq!(release.version, "0.2.0");
        assert_eq!(
            release.url,
            "https://github.com/qqqil/moji/releases/tag/v0.2.0"
        );
    }

    #[test]
    fn rejects_release_without_version_or_https_page() {
        assert!(parse_release(r#"{"html_url":"https://example.com"}"#).is_err());
        assert!(parse_release(r#"{"tag_name":"v1.0.0","html_url":"file:///tmp/x"}"#).is_err());
        assert!(parse_release("not json").is_err());
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("0.1.1", "0.1"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("0.1.0-rc1", "0.1.0"));
    }
}
