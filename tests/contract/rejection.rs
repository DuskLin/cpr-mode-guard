//! 验证拒绝模式时的请求级错误合同，避免网关按账号权限异常处理

use super::*;

#[test]
fn blocked_mode_is_a_bad_request_on_every_transport() {
    for transport in [
        MiddlewareTransport::HttpJson,
        MiddlewareTransport::HttpSse,
        MiddlewareTransport::WebSocket,
    ] {
        let response = reject(transport, "test", "当前模式 Ultra 已被禁止。");
        assert_eq!(response.status, 400, "{transport:?}");
        let expected = if transport == MiddlewareTransport::WebSocket {
            MiddlewareBodyFraming::JsonDocument
        } else {
            MiddlewareBodyFraming::RawBytes
        };
        assert_eq!(response.body.framing(), Some(expected));
    }
}

#[test]
fn websocket_preserves_the_http_error_and_custom_message() {
    let message = "当前模式 \"Persistent\" 已被禁止。";
    let error = rejection_error(message);
    let event = websocket_error("resp_test", &error);
    assert_eq!(event["status"], 400);
    assert_eq!(
        event["error"],
        json!({
            "type":"invalid_request_error","code":"codex_mode_blocked","message":message
        })
    );
    assert_eq!(event["response"]["error"], error);
    assert_eq!(event["response"]["status"], "failed");
}
