//! 在逻辑请求选路前拦截受限模式，按 HTTP 和 WebSocket 的交付合同返回错误

use gateway_plugin_sdk::{
    ErrorCode, Manifest, PluginFault,
    call::middleware::{
        MiddlewareBodyFrame, MiddlewareBodyFraming, MiddlewareHeader, MiddlewareTransport,
    },
    client::{
        MiddlewareBody, MiddlewarePlugin, MiddlewareResponse, PluginSession, RequestCall,
        SessionConfig, SessionError,
    },
};
use mode_guard::Policy;
use serde_json::{Value, json};
use std::sync::Arc;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = Manifest::from_author_slice(include_bytes!("../plugin.json"))?;
    let session = PluginSession::accept(
        tokio::io::stdin(),
        tokio::io::stdout(),
        SessionConfig::default(),
    )
    .await?;
    let hello = session.handshake();
    if hello.plugin_id != manifest.plugin_id()? || hello.contributes != manifest.contributes {
        return Err(SessionError::Handshake.into());
    }
    let policy = Arc::new(serde_json::from_value::<Policy>(
        hello.configuration.clone(),
    )?);
    let plugin = MiddlewarePlugin::new(&manifest.contributes, move |call| {
        filter(call, Arc::clone(&policy))
    })?;
    session.run(plugin).await?;
    Ok(())
}

async fn filter(call: RequestCall, policy: Arc<Policy>) -> Result<MiddlewareResponse, PluginFault> {
    let RequestCall { request, next, .. } = call;
    let head = &request.head;
    if !policy.active()
        || head.operation != "generate"
        || head.protocol != "openai"
        || head.endpoint != "/v1/responses"
    {
        return next.run(request).await;
    }
    // 大型历史帧的扫描不阻塞会话的读写和其他请求
    let (request, message) = tokio::task::spawn_blocking(move || {
        let message = policy.denial(request.head.transport, &request.head.headers, &request.body);
        (request, message)
    })
    .await
    .map_err(|_| PluginFault::new(ErrorCode::Fault, "Unable to check the Codex preset."))?;
    let Some(message) = message else {
        return next.run(request).await;
    };
    Ok(reject(
        request.head.transport,
        &request.head.request_id,
        &message,
    ))
}

// 禁用预设只影响当前请求，403 会让 Sub2API 将上游账号标记为不可用
const BAD_REQUEST: u16 = 400;

fn rejection_error(message: &str) -> Value {
    json!({"type":"invalid_request_error","code":"codex_mode_blocked","message":message})
}

fn websocket_error(id: &str, error: &Value) -> Value {
    json!({
        "type":"error","sequence_number":1,"status":BAD_REQUEST,"error":error,
        "response":{"id":id,"object":"response","status":"failed","error":error,"output":[]}
    })
}

fn reject(transport: MiddlewareTransport, request_id: &str, message: &str) -> MiddlewareResponse {
    let error = rejection_error(message);
    let frame = |v: Value, last| MiddlewareBodyFrame::new(v.to_string().into_bytes(), last);
    if transport == MiddlewareTransport::WebSocket {
        // CPR 校验本地生成的事件序列，开始和失败终态必须使用同一个响应 ID
        let id = format!("resp_mode_guard_{request_id}");
        let start = json!({
            "type":"response.created","sequence_number":0,
            "response":{"id":id,"object":"response","status":"in_progress","output":[]}
        });
        let end = websocket_error(&id, &error);
        return MiddlewareResponse::direct(
            "openai",
            BAD_REQUEST,
            vec![],
            MiddlewareBody::from_frames(
                MiddlewareBodyFraming::JsonDocument,
                vec![frame(start, false), frame(end, true)],
            ),
        );
    }
    // HTTP 非成功响应按原始字节交付，JSON 类型由响应头声明
    MiddlewareResponse::direct(
        "openai",
        BAD_REQUEST,
        vec![MiddlewareHeader {
            name: "content-type".into(),
            value: b"application/json".to_vec(),
        }],
        MiddlewareBody::from_frames(
            MiddlewareBodyFraming::RawBytes,
            vec![frame(json!({"error":error}), true)],
        ),
    )
}

#[cfg(test)]
#[path = "../tests/contract/rejection.rs"]
mod rejection;
