//! 调试协议（CDP）最小客户端。
//!
//! 会话建立后必须保持连接：`Emulation` 等覆盖设置随连接断开而失效。

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    time::Duration,
};

use anyhow::{Context, bail, ensure};
use base64::Engine as _;
use serde::Deserialize;
use serde_json::{Value, json};
use tracing::debug;
use tungstenite::{Message, WebSocket, stream::MaybeTlsStream};

/// 本地 HTTP 请求超时。
const HTTP_TIMEOUT: Duration = Duration::from_secs(5);
/// 单条协议响应的等待上限。
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// 调试端点暴露的一个标签页。
#[derive(Debug, Deserialize)]
pub(crate) struct Target {
    #[serde(rename = "type")]
    kind: String,
    title: String,
    url: String,
    #[serde(rename = "webSocketDebuggerUrl")]
    ws_url: String,
}

/// 截图编码格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotFormat {
    Png,
    Jpeg,
}

impl ScreenshotFormat {
    fn as_str(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
        }
    }
}

/// 附着到单个页面的长连接会话。
pub struct Page {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    url: String,
}

impl Page {
    /// 连接地址或标题包含指定文本的页面。
    pub fn attach(port: u16, url_or_title: &str) -> anyhow::Result<Self> {
        let targets = list_targets(port).context("读取浏览器标签页失败")?;
        let target = targets
            .iter()
            .find(|target| {
                target.kind == "page"
                    && (target.url.contains(url_or_title) || target.title.contains(url_or_title))
            })
            .with_context(|| {
                format!("没有标题或地址包含 “{url_or_title}” 的标签页，请确认页面已打开")
            })?;

        let (socket, _) =
            tungstenite::connect(target.ws_url.as_str()).context("连接调试 WebSocket 失败")?;
        if let MaybeTlsStream::Plain(stream) = socket.get_ref() {
            stream.set_read_timeout(Some(READ_TIMEOUT))?;
            stream.set_write_timeout(Some(READ_TIMEOUT))?;
        }
        debug!(url = %target.url, "已附着云游戏页面");

        Ok(Self {
            socket,
            next_id: 1,
            url: target.url.clone(),
        })
    }

    /// 当前页面地址。
    pub fn url(&self) -> &str {
        &self.url
    }

    /// 固定页面视口尺寸与像素比。
    pub fn set_viewport(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        self.call(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width": width,
                "height": height,
                "deviceScaleFactor": 1,
                "mobile": false,
            }),
        )?;
        Ok(())
    }

    /// 截取当前视口，返回编码后的图片字节。
    pub fn screenshot(&mut self, format: ScreenshotFormat) -> anyhow::Result<Vec<u8>> {
        let mut params = json!({ "format": format.as_str(), "fromSurface": true });
        if format == ScreenshotFormat::Jpeg {
            params["quality"] = json!(90);
        }
        let result = self.call("Page.captureScreenshot", params)?;
        let data = result
            .get("data")
            .and_then(Value::as_str)
            .context("截图响应缺少 data")?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .context("截图数据不是合法 base64")?;
        Ok(bytes)
    }

    /// 在视口坐标点击一次鼠标左键。
    pub fn click(&mut self, x: i32, y: i32) -> anyhow::Result<()> {
        self.move_mouse(x, y)?;
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mousePressed",
                "x": x, "y": y,
                "button": "left",
                "buttons": 1,
                "clickCount": 1,
                "pointerType": "mouse",
            }),
        )?;
        std::thread::sleep(Duration::from_millis(30));
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mouseReleased",
                "x": x, "y": y,
                "button": "left",
                "buttons": 0,
                "clickCount": 1,
                "pointerType": "mouse",
            }),
        )?;
        Ok(())
    }

    /// 把鼠标移动到视口坐标，不改变按键状态。
    pub fn move_mouse(&mut self, x: i32, y: i32) -> anyhow::Result<()> {
        self.call(
            "Input.dispatchMouseEvent",
            json!({ "type": "mouseMoved", "x": x, "y": y, "button": "none", "buttons": 0 }),
        )?;
        Ok(())
    }

    /// 发送一次 Escape 按下与抬起。
    pub fn press_escape(&mut self) -> anyhow::Result<()> {
        self.dispatch_key("rawKeyDown", "Escape", 27, "")?;
        self.dispatch_key("keyUp", "Escape", 27, "")?;
        Ok(())
    }

    /// 在页面中执行表达式并返回 JSON 值。
    pub fn evaluate(&mut self, expression: &str) -> anyhow::Result<Value> {
        let result = self.call(
            "Runtime.evaluate",
            json!({ "expression": expression, "returnByValue": true, "awaitPromise": true }),
        )?;
        if let Some(details) = result.get("exceptionDetails") {
            bail!("页面脚本执行失败: {details}");
        }
        Ok(result
            .get("result")
            .and_then(|value| value.get("value"))
            .cloned()
            .unwrap_or(Value::Null))
    }

    fn dispatch_key(
        &mut self,
        kind: &str,
        key: &str,
        virtual_key: u32,
        text: &str,
    ) -> anyhow::Result<()> {
        self.call(
            "Input.dispatchKeyEvent",
            json!({
                "type": kind,
                "key": key,
                "code": key,
                "windowsVirtualKeyCode": virtual_key,
                "nativeVirtualKeyCode": virtual_key,
                "text": text,
            }),
        )?;
        Ok(())
    }

    /// 发送一条命令并等待同 `id` 的响应，忽略期间到达的事件。
    fn call(&mut self, method: &str, params: Value) -> anyhow::Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        let payload =
            serde_json::to_string(&json!({ "id": id, "method": method, "params": params }))?;
        self.socket
            .send(Message::Text(payload.into()))
            .with_context(|| format!("发送 {method} 失败"))?;

        loop {
            let message = self
                .socket
                .read()
                .with_context(|| format!("等待 {method} 响应失败"))?;
            match message {
                Message::Text(text) => {
                    let value: Value =
                        serde_json::from_str(&text).context("调试协议响应不是合法 JSON")?;
                    if value.get("id").and_then(Value::as_u64) != Some(id) {
                        continue;
                    }
                    if let Some(error) = value.get("error") {
                        bail!("{method} 被拒绝: {error}");
                    }
                    return Ok(value.get("result").cloned().unwrap_or(Value::Null));
                }
                Message::Ping(data) => {
                    self.socket.send(Message::Pong(data))?;
                }
                Message::Close(frame) => bail!("调试连接已关闭: {frame:?}"),
                _ => {}
            }
        }
    }
}

/// 读取调试端点上的标签页列表。
pub(crate) fn list_targets(port: u16) -> anyhow::Result<Vec<Target>> {
    let body = http_get(port, "/json/list")?;
    serde_json::from_str(&body).context("解析标签页列表失败")
}

/// 向本机调试端点发起一次简单 GET 请求。
///
/// 调试端点可能保持连接不关闭，因此按 `Content-Length` 精确读取正文，不能读到 EOF。
fn http_get(port: u16, path: &str) -> anyhow::Result<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .with_context(|| format!("连接调试端口 {port} 失败"))?;
    stream.set_read_timeout(Some(HTTP_TIMEOUT))?;
    stream.set_write_timeout(Some(HTTP_TIMEOUT))?;

    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line)?;
    ensure!(
        status_line.contains(" 200"),
        "调试端点返回异常状态: {}",
        status_line.trim()
    );

    let mut content_length = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            bail!("调试端点响应头不完整");
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line
            .to_ascii_lowercase()
            .strip_prefix("content-length:")
            .and_then(|value| value.trim().parse::<usize>().ok())
        {
            content_length = Some(value);
        }
    }

    let length = content_length.context("调试端点响应缺少 Content-Length")?;
    let mut body = vec![0_u8; length];
    reader.read_exact(&mut body)?;
    String::from_utf8(body).context("调试端点响应不是合法 UTF-8")
}
