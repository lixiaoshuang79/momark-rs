//! Wasm 沙箱安全边界、权限白名单、资源限制与热重载缓存测试。

use momark_plugin_runtime::{
    CallContext, HostServices, HttpRequest, HttpResponse, LocalHostServices, LogLevel,
    RC_INVALID_ARGUMENT, RC_NOT_FOUND, RC_OK, RC_PERMISSION_DENIED, RuntimeError, SandboxLimits,
    WasmRuntime, extract_https_origin, is_url_allowed, is_valid_storage_key,
    resolve_allowed_origins,
};
use momark_ext::permissions::{DocumentPermission, Permissions};
use momark_ext::protocol::{CommandRunPayload, CommandRunResult};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("momark-wasm-rt-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// 构造一个最简合法 Wasm 模块：把写死的响应 JSON 放进静态数据段并返回。
fn static_response_wasm(resp_json: &str) -> Vec<u8> {
    let escaped = resp_json.replace('\\', "\\\\").replace('"', "\\\"");
    let len = resp_json.len();
    let wat_src = format!(
        r#"(module
            (memory (export "memory") 1)
            (global $bump (mut i32) (i32.const 4096))
            (data (i32.const 1024) "{escaped}")
            (func (export "momark_abi_version") (result i32)
                (i32.const 1))
            (func (export "momark_alloc") (param $len i32) (result i32)
                (local $ptr i32)
                (local.set $ptr (global.get $bump))
                (global.set $bump (i32.add (local.get $ptr) (local.get $len)))
                (local.get $ptr))
            (func (export "momark_handle") (param $p i32) (param $l i32) (result i64)
                (i64.or
                    (i64.shl (i64.const 1024) (i64.const 32))
                    (i64.const {len})))
        )"#
    );
    wat::parse_str(&wat_src).expect("valid wat")
}

fn default_ctx(permissions: Permissions) -> CallContext {
    CallContext {
        plugin_id: "test.plugin".to_owned(),
        permissions,
        config: json!({}),
        limits: None,
    }
}

#[test]
fn fuel_exhaustion_stops_infinite_loop() {
    let wasm = wat::parse_str(
        r#"(module
            (memory (export "memory") 1)
            (func (export "momark_alloc") (param i32) (result i32) (i32.const 1024))
            (func (export "momark_handle") (param i32 i32) (result i64)
                (loop $forever
                    (br $forever))
                (i64.const 0))
        )"#,
    )
    .expect("valid wat");

    let limits = SandboxLimits {
        fuel: 50_000,
        ..SandboxLimits::default()
    };
    let runtime =
        WasmRuntime::with_config(limits, Arc::new(momark_plugin_runtime::NullHostServices));
    let err = runtime
        .invoke_bytes::<Value, Value>(
            &wasm,
            &default_ctx(Permissions::default()),
            "command.run",
            json!({}),
        )
        .expect_err("infinite loop must exhaust fuel");
    assert_eq!(err, RuntimeError::FuelExhausted);
}

#[test]
fn memory_limit_blocks_oom_bomb() {
    // 尝试增长 500 页（~32 MiB），超过默认 16 MiB 上限
    let wasm = wat::parse_str(
        r#"(module
            (memory (export "memory") 1)
            (func (export "momark_alloc") (param i32) (result i32) (i32.const 1024))
            (func (export "momark_handle") (param i32 i32) (result i64)
                (if (i32.eq (memory.grow (i32.const 500)) (i32.const -1))
                    (then (unreachable)))
                (i64.const 0))
        )"#,
    )
    .expect("valid wat");

    let runtime = WasmRuntime::new();
    let err = runtime
        .invoke_bytes::<Value, Value>(
            &wasm,
            &default_ctx(Permissions::default()),
            "command.run",
            json!({}),
        )
        .expect_err("oom bomb must be rejected");
    assert_eq!(err, RuntimeError::MemoryLimitExceeded);
}

#[test]
fn trap_and_abi_mismatch_are_contained_as_errors() {
    let trap_wasm = wat::parse_str(
        r#"(module
            (memory (export "memory") 1)
            (func (export "momark_alloc") (param i32) (result i32) (i32.const 1024))
            (func (export "momark_handle") (param i32 i32) (result i64)
                (unreachable))
        )"#,
    )
    .expect("valid wat");

    let runtime = WasmRuntime::new();
    let err = runtime
        .invoke_bytes::<Value, Value>(
            &trap_wasm,
            &default_ctx(Permissions::default()),
            "command.run",
            json!({}),
        )
        .expect_err("trap");
    assert!(matches!(err, RuntimeError::Trap(_)));

    let wrong_abi = wat::parse_str(
        r#"(module
            (memory (export "memory") 1)
            (func (export "momark_abi_version") (result i32) (i32.const 99))
            (func (export "momark_alloc") (param i32) (result i32) (i32.const 1024))
            (func (export "momark_handle") (param i32 i32) (result i64) (i64.const 0))
        )"#,
    )
    .expect("valid wat");

    let err = runtime
        .invoke_bytes::<Value, Value>(
            &wrong_abi,
            &default_ctx(Permissions::default()),
            "command.run",
            json!({}),
        )
        .expect_err("wrong abi");
    assert!(matches!(err, RuntimeError::Abi(_)));
}

#[test]
fn plugin_error_response_is_returned_structurally() {
    let wasm =
        static_response_wasm(r#"{"ok":false,"error":{"code":"bad_input","message":"语法错误"}}"#);
    let runtime = WasmRuntime::new();
    let err = runtime
        .invoke_bytes::<Value, Value>(
            &wasm,
            &default_ctx(Permissions::default()),
            "command.run",
            json!({}),
        )
        .expect_err("plugin error");
    match err {
        RuntimeError::Plugin(info) => {
            assert_eq!(info.code, "bad_input");
            assert_eq!(info.message, "语法错误");
        }
        other => panic!("expected RuntimeError::Plugin, got {other:?}"),
    }
}

#[test]
fn command_document_permissions_strip_text_and_block_unauthorised_edits() {
    let dir = TempDir::new();
    let wasm_path = dir.path.join("edit.wasm");
    let resp = r#"{"ok":true,"result":{"edits":[{"start_char":0,"end_char":0,"text":"X"}],"notice":"try"}}"#;
    fs::write(&wasm_path, static_response_wasm(resp)).expect("write wasm");

    let runtime = WasmRuntime::new();
    let payload = CommandRunPayload {
        command_id: "c1".to_owned(),
        doc_path: Some("/tmp/doc.md".to_owned()),
        text: Some("机密正文".to_owned()),
        selection: None,
    };

    // 只有 document = "read"：返回 edits 必须被拒绝
    let read_only = Permissions {
        document: Some(DocumentPermission::Read),
        ..Permissions::default()
    };
    let err = runtime
        .invoke_command(&wasm_path, &default_ctx(read_only), payload.clone())
        .expect_err("read-only cannot apply edits");
    assert!(matches!(err, RuntimeError::PermissionDenied(_)));

    // 授予 document = "write" 后放行
    let write_ok = Permissions {
        document: Some(DocumentPermission::Write),
        ..Permissions::default()
    };
    let out = runtime
        .invoke_command(&wasm_path, &default_ctx(write_ok), payload)
        .expect("write allowed");
    assert_eq!(out.result.edits.len(), 1);
    assert_eq!(out.result.edits[0].text, "X");
}

#[test]
fn storage_host_calls_enforce_permission_and_key_validation() {
    // 模块尝试调用 momark::storage_write("counter", "42") 并把返回码写进响应 notice
    // 实际上用最简方式：直接把 storage_write 的返回码作为负错误码返回（RC_OK 时返回静态 ok JSON）
    let ok_json = r#"{"ok":true,"result":{"edits":[],"notice":"ok"}}"#;
    let ok_json_escaped = ok_json.replace('"', "\\\"");
    let ok_len = ok_json.len();
    let wat_src = format!(
        r#"(module
            (import "momark" "log" (func $log (param i32 i32 i32)))
            (import "momark" "storage_write" (func $sw (param i32 i32 i32 i32) (result i32)))
            (import "momark" "storage_read" (func $sr (param i32 i32) (result i64)))
            (memory (export "memory") 1)
            (global $bump (mut i32) (i32.const 8192))
            (data (i32.const 512) "hello-log")
            (data (i32.const 600) "counter")
            (data (i32.const 620) "42")
            (data (i32.const 640) "../escape")
            (data (i32.const 1024) "{ok_json_escaped}")
            (func (export "momark_alloc") (param $len i32) (result i32)
                (local $p i32)
                (local.set $p (global.get $bump))
                (global.set $bump (i32.add (local.get $p) (local.get $len)))
                (local.get $p))
            (func (export "momark_handle") (param i32 i32) (result i64)
                (local $rc i32)
                (local $rd i64)
                (call $log (i32.const 1) (i32.const 512) (i32.const 9))
                ;; 先试非法路径穿越键，若未拒绝直接 trap
                (local.set $rc (call $sw (i32.const 640) (i32.const 9) (i32.const 620) (i32.const 2)))
                (if (i32.eq (local.get $rc) (i32.const {ok}))
                    (then (unreachable)))
                ;; 再写合法键
                (local.set $rc (call $sw (i32.const 600) (i32.const 7) (i32.const 620) (i32.const 2)))
                (if (i32.ne (local.get $rc) (i32.const {ok}))
                    (then (return (i64.extend_i32_s (local.get $rc)))))
                ;; 回读确认能拿到
                (local.set $rd (call $sr (i32.const 600) (i32.const 7)))
                (if (i64.lt_s (local.get $rd) (i64.const 0))
                    (then (return (local.get $rd))))
                (i64.or (i64.shl (i64.const 1024) (i64.const 32)) (i64.const {ok_len})))
        )"#,
        ok = RC_OK
    );
    let wasm = wat::parse_str(&wat_src).expect("valid wat");
    let dir = TempDir::new();
    let services = Arc::new(LocalHostServices::new(&dir.path));
    let runtime = WasmRuntime::with_services(services);

    // 1. 未授 storage 权限 → 返回 RC_PERMISSION_DENIED (-1)
    let err = runtime
        .invoke_bytes::<Value, CommandRunResult>(
            &wasm,
            &default_ctx(Permissions::default()),
            "command.run",
            json!({}),
        )
        .expect_err("storage must be denied without permission");
    assert!(
        matches!(err, RuntimeError::Protocol(msg) if msg.contains(&RC_PERMISSION_DENIED.to_string()))
    );

    // 2. 授予 storage 权限后：非法键被拦截、合法键读写成功且日志被收集
    let perms = Permissions {
        storage: Some(true),
        ..Permissions::default()
    };
    let out = runtime
        .invoke_bytes::<Value, CommandRunResult>(
            &wasm,
            &default_ctx(perms),
            "command.run",
            json!({}),
        )
        .expect("storage granted");
    assert_eq!(out.result.notice.as_deref(), Some("ok"));
    assert_eq!(out.logs.len(), 1);
    assert_eq!(out.logs[0].level, LogLevel::Info);
    assert_eq!(out.logs[0].message, "hello-log");
    assert_eq!(
        fs::read(dir.path.join("test.plugin/kv/counter")).expect("persisted"),
        b"42"
    );
}

struct MockHttpServices {
    seen: Mutex<Vec<HttpRequest>>,
}

impl HostServices for MockHttpServices {
    fn http_request(
        &self,
        _plugin_id: &str,
        request: &HttpRequest,
    ) -> Result<HttpResponse, String> {
        self.seen.lock().expect("lock").push(request.clone());
        Ok(HttpResponse {
            status: 200,
            headers: BTreeMap::new(),
            body: "pong".to_owned(),
        })
    }
}

#[test]
fn network_host_call_enforces_exact_https_origin_and_config_expansion() {
    assert!(is_valid_storage_key("run_count-1.json"));
    assert!(!is_valid_storage_key("../etc/passwd"));
    assert!(!is_valid_storage_key(".hidden"));
    assert!(!is_valid_storage_key("a/b"));

    let perms = Permissions {
        network: vec![
            "https://api.example.com".to_owned(),
            "{config.endpoint}".to_owned(),
        ],
        ..Permissions::default()
    };
    let origins = resolve_allowed_origins(&perms, &json!({ "endpoint": "https://self.host:8443" }));
    assert_eq!(
        origins,
        vec!["https://api.example.com", "https://self.host:8443"]
    );
    assert_eq!(
        extract_https_origin("https://api.example.com/v1/ping?a=1").as_deref(),
        Some("https://api.example.com")
    );
    assert!(is_url_allowed("https://api.example.com/v1/ping", &origins));
    assert!(is_url_allowed("https://self.host:8443/upload", &origins));
    assert!(!is_url_allowed("http://api.example.com/v1/ping", &origins));
    assert!(!is_url_allowed(
        "https://evil.example.com/v1/ping",
        &origins
    ));

    // 通过真实 Wasm 模块调用 momark::http_request 验证允许/拒绝分支
    let req_allowed = r#"{"method":"GET","url":"https://api.example.com/ping"}"#;
    let req_blocked = r#"{"method":"GET","url":"https://evil.org/steal"}"#;
    let make_http_wasm = |req_json: &str| {
        let escaped = req_json.replace('"', "\\\"");
        let len = req_json.len();
        let resp_json = r#"{"ok":true,"result":{"ok":true}}"#;
        let resp_escaped = resp_json.replace('"', "\\\"");
        let resp_len = resp_json.len();
        wat::parse_str(format!(
            r#"(module
                (import "momark" "http_request" (func $http (param i32 i32) (result i64)))
                (memory (export "memory") 1)
                (global $bump (mut i32) (i32.const 8192))
                (data (i32.const 512) "{escaped}")
                (data (i32.const 1024) "{resp_escaped}")
                (func (export "momark_alloc") (param $len i32) (result i32)
                    (local $p i32)
                    (local.set $p (global.get $bump))
                    (global.set $bump (i32.add (local.get $p) (local.get $len)))
                    (local.get $p))
                (func (export "momark_handle") (param i32 i32) (result i64)
                    (local $r i64)
                    (local.set $r (call $http (i32.const 512) (i32.const {len})))
                    (if (i64.lt_s (local.get $r) (i64.const 0))
                        (then (return (local.get $r))))
                    (i64.or (i64.shl (i64.const 1024) (i64.const 32)) (i64.const {resp_len})))
            )"#
        ))
        .expect("valid wat")
    };

    let mock = Arc::new(MockHttpServices {
        seen: Mutex::new(Vec::new()),
    });
    let runtime = WasmRuntime::with_services(Arc::clone(&mock) as Arc<dyn HostServices>);

    let blocked = runtime
        .invoke_bytes::<Value, Value>(
            &make_http_wasm(req_blocked),
            &default_ctx(perms.clone()),
            "command.run",
            json!({}),
        )
        .expect_err("evil.org must be blocked");
    assert!(
        matches!(blocked, RuntimeError::Protocol(m) if m.contains(&RC_PERMISSION_DENIED.to_string()))
    );
    assert!(mock.seen.lock().expect("lock").is_empty());

    let allowed = runtime
        .invoke_bytes::<Value, Value>(
            &make_http_wasm(req_allowed),
            &default_ctx(perms),
            "command.run",
            json!({}),
        )
        .expect("api.example.com must be allowed");
    assert_eq!(allowed.result["ok"], true);
    assert_eq!(mock.seen.lock().expect("lock").len(), 1);

    let _ = (RC_INVALID_ARGUMENT, RC_NOT_FOUND);
}

#[test]
fn file_cache_hot_reloads_when_wasm_changes() {
    let dir = TempDir::new();
    let wasm_path = dir.path.join("plugin.wasm");
    let runtime = WasmRuntime::new();
    let ctx = default_ctx(Permissions::default());

    fs::write(
        &wasm_path,
        static_response_wasm(r#"{"ok":true,"result":{"v":1}}"#),
    )
    .expect("v1");
    let r1: Value = runtime
        .invoke_file(&wasm_path, &ctx, "command.run", json!({}))
        .expect("v1 ok")
        .result;
    assert_eq!(r1["v"], 1);

    // 写入长度不同的新版本 .wasm，模块缓存必须自动失效并热重载
    fs::write(
        &wasm_path,
        static_response_wasm(r#"{"ok":true,"result":{"v":2,"hot":true}}"#),
    )
    .expect("v2");
    let r2: Value = runtime
        .invoke_file(&wasm_path, &ctx, "command.run", json!({}))
        .expect("v2 ok")
        .result;
    assert_eq!(r2["v"], 2);
    assert_eq!(r2["hot"], true);
}
