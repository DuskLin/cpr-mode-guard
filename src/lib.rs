//! 按照 Codex 当轮元数据识别主线程预设，并生成管理员配置的提示

use gateway_plugin_sdk::call::middleware::{MiddlewareHeader, MiddlewareTransport};
use serde::Deserialize;
use serde_json::Value;

const TURN: &str = "x-codex-turn-metadata";

/// 配置由 CPR 按清单填入默认值，每次发布配置时重新加载
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Policy {
    block_ultra: bool,
    block_persistent: bool,
    error_message: String,
}

impl Policy {
    /// 两个开关都关闭时无需解析请求
    pub fn active(&self) -> bool {
        self.block_ultra || self.block_persistent
    }

    /// 返回拒绝提示，未命中或元数据不可用时原样放行
    pub fn denial(
        &self,
        transport: MiddlewareTransport,
        headers: &[MiddlewareHeader],
        body: &[u8],
    ) -> Option<String> {
        if transport == MiddlewareTransport::Internal || !self.active() {
            return None;
        }
        let header = headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(TURN))
            .and_then(|h| std::str::from_utf8(&h.value).ok());

        // 仅请求头属于当轮，不能用连接入口快照中的旧握手头判定后续帧
        let parsed;
        let raw = match (transport, header) {
            (MiddlewareTransport::HttpJson | MiddlewareTransport::HttpSse, Some(raw)) => raw,
            _ => {
                parsed = serde_json::from_slice::<TurnFields>(body).ok()?;
                parsed.current(transport, header)?
            }
        };
        let metadata: Value = serde_json::from_str(raw).ok()?;
        if text(&metadata["subagent_kind"]).is_some() {
            return None;
        }
        let name = match text(&metadata["reasoning_effort"])? {
            "ultra" if self.block_ultra => "Ultra",
            "persistent" if self.block_persistent => "Persistent",
            _ => return None,
        };
        Some(render(&self.error_message, name))
    }
}

// 跳过消息历史和工具定义，正文中的 reasoning.effort 可能已经过模型转换
#[derive(Default, Deserialize)]
#[serde(default)]
struct TurnFields {
    client_metadata: Value,
    #[serde(rename = "turnMetadata")]
    camel: Value,
    turn_metadata: Value,
    #[serde(rename = "x-codex-turn-metadata")]
    codex: Value,
}

impl TurnFields {
    fn current<'a>(
        &'a self,
        transport: MiddlewareTransport,
        header: Option<&'a str>,
    ) -> Option<&'a str> {
        let client = &self.client_metadata;
        let frame = text(&client[TURN]);
        if transport == MiddlewareTransport::WebSocket && frame.is_some() {
            return frame;
        }
        header
            .or_else(|| self.camel.as_str())
            .or_else(|| text(&self.turn_metadata))
            .or_else(|| text(&self.codex))
            .or(frame)
            .or_else(|| text(&client["turnMetadata"]))
            .or_else(|| text(&client["turn_metadata"]))
    }
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn render(template: &str, name: &str) -> String {
    if template.trim().is_empty() {
        return format!("当前模式 {name} 已被禁止。");
    }
    let mut parts = template.split("{{");
    let mut output = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        if let Some((key, tail)) = part.split_once("}}")
            && matches!(key.trim(), "reasoning_effort" | "`reasoning_effort`")
        {
            output.push_str(name);
            output.push_str(tail);
        } else {
            output.push_str("{{");
            output.push_str(part);
        }
    }
    output
}
