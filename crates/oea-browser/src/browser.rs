//! 浏览器进程的定位、启动与调试端口发现。
//!
//! 调试端口使用 `--remote-debugging-port=0` 由系统分配，实际端口从配置目录内的
//! `DevToolsActivePort` 文件读取。Chrome 136 起，带调试端口时必须使用非默认配置目录，
//! 因此这里始终传入调用方提供的独立 `user_data_dir`。

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

use anyhow::{Context, bail};
use tracing::{debug, info};

use crate::cdp;

/// 等待浏览器写出调试端口的超时时间。
const STARTUP_TIMEOUT: Duration = Duration::from_secs(10);
/// 轮询 `DevToolsActivePort` 的间隔。
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// 与自动化相关的浏览器启动参数。
///
/// 关闭遮挡与后台节流，避免窗口不可见时停止出帧；允许自动播放，云游戏页面才能直接开始串流。
const CHROMIUM_ARGS: [&str; 7] = [
    "--disable-backgrounding-occluded-windows",
    "--disable-renderer-backgrounding",
    "--disable-background-timer-throttling",
    "--disable-features=CalculateNativeWinOcclusion",
    "--autoplay-policy=no-user-gesture-required",
    "--no-first-run",
    "--no-default-browser-check",
];

/// 启动选项。
#[derive(Debug, Clone)]
pub struct LaunchOptions {
    /// 指定浏览器可执行文件；为空时按平台常见位置查找。
    pub executable: Option<PathBuf>,
    /// 独立配置目录，同时保存云游戏登录态。
    pub user_data_dir: PathBuf,
    /// 启动时打开的地址。
    pub url: String,
    /// 初始窗口尺寸，仅影响用户看到的窗口，不影响页面视口。
    pub window_size: (u32, u32),
}

/// 受管理的浏览器进程。
///
/// `child` 为空表示连接到已经在运行的同配置目录实例，此时不负责结束它。
pub struct Browser {
    child: Option<Child>,
    port: u16,
}

impl Browser {
    /// 连接到配置目录中已经运行的实例；没有可用实例时返回 `Ok(None)`。
    pub fn attach_existing(user_data_dir: &Path) -> anyhow::Result<Option<Self>> {
        let Some(port) = read_port(user_data_dir) else {
            debug!(dir = %user_data_dir.display(), "配置目录中没有调试端口记录");
            return Ok(None);
        };
        // 端口可能来自已退出的进程，用一次目标列表请求确认。
        if let Err(error) = cdp::list_targets(port) {
            debug!(port, error = ?error, "现有调试端口不可用");
            return Ok(None);
        }
        // 状态轮询会频繁走到这里，保持 debug 级别，避免日志被刷屏。
        debug!(port, "已连接现有云游戏浏览器");
        Ok(Some(Self { child: None, port }))
    }

    /// 启动浏览器并等待调试端口就绪。
    pub fn launch(options: &LaunchOptions) -> anyhow::Result<Self> {
        let executable = match &options.executable {
            Some(path) => path.clone(),
            None => find_executable().context("未找到 Chrome 或 Edge，请安装后重试")?,
        };

        // 浏览器会把相对路径解析到自己的工作目录，必须先用绝对路径。
        let user_data_dir = std::path::absolute(&options.user_data_dir)
            .with_context(|| format!("解析配置目录失败: {}", options.user_data_dir.display()))?;
        fs::create_dir_all(&user_data_dir)
            .with_context(|| format!("创建浏览器配置目录失败: {}", user_data_dir.display()))?;

        // 旧的端口文件会让本次读取到失效端口，先删除。
        let port_file = user_data_dir.join("DevToolsActivePort");
        let _ = fs::remove_file(&port_file);

        let mut command = Command::new(&executable);
        command
            .arg("--remote-debugging-port=0")
            .arg(format!("--user-data-dir={}", user_data_dir.display()))
            .arg(format!(
                "--window-size={},{}",
                options.window_size.0, options.window_size.1
            ))
            .args(CHROMIUM_ARGS)
            .arg(&options.url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let mut child = command
            .spawn()
            .with_context(|| format!("启动浏览器失败: {}", executable.display()))?;
        info!(browser = %executable.display(), "已启动云游戏浏览器");

        let deadline = Instant::now() + STARTUP_TIMEOUT;
        while Instant::now() < deadline {
            if let Some(port) = read_port(&user_data_dir) {
                debug!(port, "浏览器调试端口就绪");
                return Ok(Self {
                    child: Some(child),
                    port,
                });
            }
            // 已存在同配置目录的实例时，新进程会把请求转交后立即退出。
            if let Some(status) = child.try_wait()? {
                bail!("浏览器启动后立即退出（{status}），请确认没有同配置目录的实例在运行");
            }
            sleep(POLL_INTERVAL);
        }

        let _ = child.kill();
        bail!(
            "等待浏览器调试端口超时（{} 秒），请检查 {} 是否能正常启动",
            STARTUP_TIMEOUT.as_secs(),
            executable.display()
        )
    }

    /// 调试端口。
    pub fn port(&self) -> u16 {
        self.port
    }

    /// 连接第一个地址或标题包含指定文本的页面。
    pub fn page(&self, url_or_title: &str) -> anyhow::Result<cdp::Page> {
        cdp::Page::attach(self.port, url_or_title)
    }

    /// 结束由本实例启动的浏览器进程；复用实例不做处理。
    pub fn shutdown(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.try_wait();
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        // 浏览器是用户可继续使用的窗口，退出应用时不主动关闭。
        if let Some(mut child) = self.child.take() {
            let _ = child.try_wait();
        }
    }
}

/// 读取 `DevToolsActivePort` 的第一行作为端口。
fn read_port(user_data_dir: &Path) -> Option<u16> {
    let text = fs::read_to_string(user_data_dir.join("DevToolsActivePort")).ok()?;
    let port = text.lines().next()?.trim().parse::<u16>().ok()?;
    (port > 0).then_some(port)
}

/// 按平台常见安装位置查找 Chromium 系浏览器，优先 Chrome。
pub fn find_executable() -> Option<PathBuf> {
    for candidate in candidates() {
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    // 兜底：在 PATH 中查找常见命令名。
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        for name in command_names() {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(windows)]
fn candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for base in ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"] {
        if let Some(root) = env::var_os(base) {
            let root = PathBuf::from(root);
            paths.push(root.join("Google/Chrome/Application/chrome.exe"));
            paths.push(root.join("Microsoft/Edge/Application/msedge.exe"));
        }
    }
    paths
}

#[cfg(target_os = "macos")]
fn candidates() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
        PathBuf::from("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
        PathBuf::from("/Applications/Chromium.app/Contents/MacOS/Chromium"),
    ]
}

#[cfg(all(unix, not(target_os = "macos")))]
fn candidates() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/usr/bin/google-chrome"),
        PathBuf::from("/usr/bin/google-chrome-stable"),
        PathBuf::from("/usr/bin/microsoft-edge"),
        PathBuf::from("/usr/bin/microsoft-edge-stable"),
        PathBuf::from("/usr/bin/chromium"),
        PathBuf::from("/usr/bin/chromium-browser"),
    ]
}

#[cfg(windows)]
fn command_names() -> Vec<&'static str> {
    vec!["chrome.exe", "msedge.exe"]
}

#[cfg(not(windows))]
fn command_names() -> Vec<&'static str> {
    vec![
        "google-chrome",
        "microsoft-edge",
        "chromium",
        "chromium-browser",
    ]
}
