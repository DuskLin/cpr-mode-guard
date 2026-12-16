//! 验证模式开关、元数据来源和提示模板

use gateway_plugin_sdk::call::middleware::{
    MiddlewareHeader,
    MiddlewareTransport::{self, *},
};
use mode_guard::Policy;
use serde_json::json;

fn policy(ultra: bool, persistent: bool, message: &str) -> Policy {
    serde_json::from_value(json!({
        "blockUltra":ultra, "blockPersistent":persistent, "errorMessage":message
    }))
    .unwrap()
}

fn check(
    policy: &Policy,
    transport: MiddlewareTransport,
    header: Option<&str>,
    frame: Option<&str>,
) -> Option<String> {
    let headers = header
        .into_iter()
        .map(|s| MiddlewareHeader {
            name: "X-Codex-Turn-Metadata".into(),
            value: s.as_bytes().to_vec(),
        })
        .collect::<Vec<_>>();
    let body = json!({
        "model":"gpt-6.3-astra",
        "reasoning":{"effort":"xhigh"},
        "client_metadata":{"x-codex-turn-metadata":frame}
    });
    policy.denial(transport, &headers, &serde_json::to_vec(&body).unwrap())
}

const ULTRA: &str = r#"{"reasoning_effort":"ultra","request_kind":"turn"}"#;
const PERSISTENT: &str = r#"{"reasoning_effort":"persistent"}"#;
const XHIGH: &str = r#"{"reasoning_effort":"xhigh"}"#;

#[test]
fn switches_are_independent_across_transports() {
    for (u, p) in [(false, false), (true, false), (false, true), (true, true)] {
        let policy = policy(u, p, "禁止 {{reasoning_effort}}");
        for transport in [HttpJson, HttpSse, WebSocket] {
            for (meta, expected) in [
                (ULTRA, u.then_some("禁止 Ultra")),
                (PERSISTENT, p.then_some("禁止 Persistent")),
                (XHIGH, None),
            ] {
                assert_eq!(
                    check(&policy, transport, Some(meta), Some(meta)).as_deref(),
                    expected
                );
            }
        }
    }
}

#[test]
fn http_prefers_request_header_and_falls_back_to_body() {
    let policy = policy(true, true, "{{reasoning_effort}}");
    for (header, frame, expected) in [
        (Some(ULTRA), Some(XHIGH), Some("Ultra")),
        (Some(XHIGH), Some(ULTRA), None),
        (None, Some(PERSISTENT), Some("Persistent")),
        (Some(""), Some(ULTRA), None),
        (Some("bad"), Some(ULTRA), None),
    ] {
        assert_eq!(check(&policy, HttpSse, header, frame).as_deref(), expected);
    }
}

#[test]
fn websocket_switches_modes_without_carrying_over_a_previous_turn() {
    let policy = policy(true, true, "{{ reasoning_effort }}");
    for (header, frame, expected) in [
        (Some(ULTRA), Some(XHIGH), None),
        (Some(XHIGH), Some(ULTRA), Some("Ultra")),
        (Some(ULTRA), Some(PERSISTENT), Some("Persistent")),
        (Some(ULTRA), Some("invalid"), None),
        (Some(ULTRA), None, Some("Ultra")),
        (None, None, None),
    ] {
        assert_eq!(
            check(&policy, WebSocket, header, frame).as_deref(),
            expected
        );
    }
}

#[test]
fn only_explicit_main_thread_presets_match() {
    let policy = policy(true, true, "blocked");
    for kind in ["thread_spawn", "guardian", "compact"] {
        for effort in ["ultra", "persistent"] {
            let metadata = json!({"subagent_kind":kind,"reasoning_effort":effort}).to_string();
            assert!(check(&policy, HttpJson, Some(&metadata), None).is_none());
        }
    }
    for effort in ["disabled", "max", "xhigh", "ultra", "persistent"] {
        let body = json!({"input":[{"role":"user","content":ULTRA}],"reasoning":{"effort":effort},"service_tier":"ultrafast"});
        assert!(
            policy
                .denial(HttpSse, &[], &serde_json::to_vec(&body).unwrap())
                .is_none()
        );
    }
    assert!(check(&policy, Internal, Some(ULTRA), None).is_none());
}

#[test]
fn template_replaces_only_supported_fields() {
    for (template, expected) in [
        (
            "当前模式 {{ `reasoning_effort` }} 已被禁止。",
            "当前模式 Ultra 已被禁止。",
        ),
        (
            "{{reasoning_effort}}\n{{ reasoning_effort }} {{other}}",
            "Ultra\nUltra {{other}}",
        ),
        ("请选择其他档位", "请选择其他档位"),
        ("   ", "当前模式 Ultra 已被禁止。"),
    ] {
        assert_eq!(
            check(&policy(true, true, template), HttpJson, Some(ULTRA), None).as_deref(),
            Some(expected)
        );
    }
}

#[test]
fn metadata_aliases_follow_host_precedence() {
    let policy = policy(true, true, "{{reasoning_effort}}");
    for (body, expected) in [
        (json!({"turnMetadata":ULTRA}), Some("Ultra")),
        (json!({"turn_metadata":PERSISTENT}), Some("Persistent")),
        (json!({"x-codex-turn-metadata":ULTRA}), Some("Ultra")),
        (
            json!({"client_metadata":{"turnMetadata":PERSISTENT}}),
            Some("Persistent"),
        ),
        (
            json!({"client_metadata":{"turn_metadata":ULTRA}}),
            Some("Ultra"),
        ),
        (json!({"turnMetadata":"","turn_metadata":ULTRA}), None),
    ] {
        assert_eq!(
            policy
                .denial(HttpJson, &[], &serde_json::to_vec(&body).unwrap())
                .as_deref(),
            expected
        );
    }
}
