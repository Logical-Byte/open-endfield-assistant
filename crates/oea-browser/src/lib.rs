//! Chromium 系浏览器的进程启动与调试协议（CDP）最小客户端。
//!
//! 只覆盖游戏自动化需要的能力：发现目标页面、截图、鼠标与键盘输入、视口覆盖。
//! 不负责业务语义，也不依赖 `oea`。

mod browser;
mod cdp;

pub use browser::{Browser, LaunchOptions, find_executable};
pub use cdp::{Page, ScreenshotFormat};
