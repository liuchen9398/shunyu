//! 本地 HTTP 服务（axum）：与 iOS 端 `0.3.x-m2` 协议兼容；新增 `/api/text` 手机文本投送。

use crate::config::VERSION;
use crate::runtime::{ApiError, Runtime};
use crate::text::clean_text;
use axum::body::Bytes;
use axum::extract::rejection::QueryRejection;
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

#[derive(Deserialize, Default)]
struct UtteranceQuery {
    mode: Option<String>,
    auto_send: Option<String>,
    template: Option<String>,
}

#[derive(Deserialize, Default)]
struct InboxDeleteQuery {
    id: Option<String>,
}

fn json_resp(status: u16, body: Value) -> Response {
    let code = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (code, Json(body)).into_response()
}

fn err(status: u16, code: &str, message: &str) -> Response {
    json_resp(status, json!({"ok": false, "error": code, "message": message}))
}

fn api_err(e: ApiError) -> Response {
    json_resp(e.status, e.to_json())
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("")
}

fn auth(rt: &Arc<Runtime>, headers: &HeaderMap) -> Option<Response> {
    let token = header_str(headers, "x-pair-token");
    if !rt.check_token(token) {
        return Some(err(401, "bad_token", "配对 token 无效，请重新配对"));
    }
    let device_id = header_str(headers, "x-device-id").trim().to_string();
    if !device_id.is_empty() {
        let raw_name = header_str(headers, "x-device-name").trim();
        let name = if raw_name.is_empty() {
            String::new()
        } else {
            percent_encoding::percent_decode_str(raw_name).decode_utf8_lossy().to_string()
        };
        rt.touch_device(Some(&device_id), if name.is_empty() { None } else { Some(&name) });
    }
    None
}

async fn root() -> Response {
    Json(json!({"name": "瞬语", "version": VERSION, "mode": "M2 体验版（Rust 原生）"})).into_response()
}

async fn health(State(rt): State<Arc<Runtime>>, headers: HeaderMap) -> Response {
    if let Some(e) = auth(&rt, &headers) {
        return e;
    }
    Json(rt.health()).into_response()
}

async fn utterance(
    State(rt): State<Arc<Runtime>>,
    q: Result<Query<UtteranceQuery>, QueryRejection>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Some(e) = auth(&rt, &headers) {
        return e;
    }
    if rt.paused() {
        return err(503, "paused", "电脑端已暂停接收");
    }
    let q = match q {
        Ok(Query(q)) => q,
        Err(_) => UtteranceQuery::default(),
    };
    let cfg = rt.config();
    let mut mode = q.mode.unwrap_or_default().trim().to_lowercase();
    if mode != "light" && mode != "raw" {
        mode = if cfg.default_mode == "raw" { "raw".to_string() } else { "light".to_string() };
    }
    let auto_raw = q.auto_send.unwrap_or_default().trim().to_lowercase();
    let auto_send = matches!(auto_raw.as_str(), "1" | "true" | "yes");
    let template = q.template.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());

    if body.is_empty() {
        return err(422, "invalid_audio", "未收到音频数据");
    }
    if body.len() > crate::runtime::AUDIO_MAX_BYTES {
        return err(
            413,
            "audio_too_large",
            &format!("音频文件过大（上限 {} 字节）", crate::runtime::AUDIO_MAX_BYTES),
        );
    }

    if !rt.model_ready() {
        let rt2 = rt.clone();
        let ready = tokio::task::spawn_blocking(move || rt2.wait_model_ready(Duration::from_secs(30)))
            .await
            .unwrap_or(false);
        if !ready {
            if rt.model_error().is_some() {
                return err(503, "model_failed", "电脑端语音模型加载失败，请打开电脑端日志查看");
            }
            if rt.model_loading() {
                return err(503, "model_loading", "电脑端正在加载语音模型，请稍等几秒再试");
            }
            return err(503, "model_failed", "电脑端语音模型不可用，请查看电脑端日志");
        }
    }

    match rt.process_utterance(&mode, auto_send, template.as_deref(), &body) {
        Ok(v) => json_resp(200, v),
        Err(e) => api_err(e),
    }
}

async fn text(
    State(rt): State<Arc<Runtime>>,
    q: Result<Query<UtteranceQuery>, QueryRejection>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Some(e) = auth(&rt, &headers) {
        return e;
    }
    if rt.paused() {
        return err(503, "paused", "电脑端已暂停接收");
    }
    let q = match q {
        Ok(Query(q)) => q,
        Err(_) => UtteranceQuery::default(),
    };
    // 文本投送默认原样（不改标点/空白）；仅显式 mode=light 时走规则整理。
    let mode = match q.mode.unwrap_or_default().trim().to_lowercase().as_str() {
        "light" => "light",
        _ => "raw",
    };
    let auto_raw = q.auto_send.unwrap_or_default().trim().to_lowercase();
    let auto_send = matches!(auto_raw.as_str(), "1" | "true" | "yes");
    let template = q.template.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let text = match serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|v| v.get("text").and_then(|x| x.as_str()).map(|s| s.to_string()))
    {
        Some(t) => t,
        None => return err(422, "invalid_json", "请求内容缺少 text"),
    };
    match rt.process_text(mode, auto_send, template.as_deref(), &text) {
        Ok(v) => json_resp(200, v),
        Err(e) => api_err(e),
    }
}

#[derive(Deserialize, Default)]
struct MediaQuery {
    paste: Option<String>,
}

fn header_percent_decoded(headers: &HeaderMap, name: &str) -> String {
    let raw = header_str(headers, name).trim();
    if raw.is_empty() {
        return String::new();
    }
    percent_encoding::percent_decode_str(raw).decode_utf8_lossy().to_string()
}

async fn media(
    State(rt): State<Arc<Runtime>>,
    q: Result<Query<MediaQuery>, QueryRejection>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Some(e) = auth(&rt, &headers) {
        return e;
    }
    if rt.paused() {
        return err(503, "paused", "电脑端已暂停接收");
    }
    let q = match q {
        Ok(Query(q)) => q,
        Err(_) => MediaQuery::default(),
    };
    let paste = match q.paste.unwrap_or_default().trim().to_lowercase().as_str() {
        "0" | "false" | "no" => false,
        _ => true,
    };
    let ct = header_str(&headers, "content-type").to_string();
    let name = header_percent_decoded(&headers, "x-file-name");
    match rt.process_media(&ct, &name, paste, &body) {
        Ok(v) => json_resp(200, v),
        Err(e) => api_err(e),
    }
}

async fn commit(State(rt): State<Arc<Runtime>>, headers: HeaderMap, body: Bytes) -> Response {
    if let Some(e) = auth(&rt, &headers) {
        return e;
    }
    if rt.paused() {
        return err(503, "paused", "电脑端已暂停接收");
    }
    let payload = serde_json::from_slice::<Value>(&body).ok();
    let id = match payload
        .as_ref()
        .and_then(|v| v.get("id").and_then(|x| x.as_str()).map(|s| s.to_string()))
    {
        Some(id) => id,
        None => return err(422, "invalid_json", "请求内容缺少 id"),
    };
    let edited = payload
        .as_ref()
        .and_then(|v| v.get("text"))
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());
    match rt.process_commit(&id, edited.as_deref()) {
        Ok(v) => json_resp(200, v),
        Err(e) => api_err(e),
    }
}

async fn cancel(State(rt): State<Arc<Runtime>>, headers: HeaderMap, body: Bytes) -> Response {
    if let Some(e) = auth(&rt, &headers) {
        return e;
    }
    let id = match serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|v| v.get("id").and_then(|x| x.as_str()).map(|s| s.to_string()))
    {
        Some(id) => id,
        None => return err(422, "invalid_json", "请求内容缺少 id"),
    };
    json_resp(200, rt.process_cancel(&id))
}

async fn inbox_list(State(rt): State<Arc<Runtime>>, headers: HeaderMap) -> Response {
    if let Some(e) = auth(&rt, &headers) {
        return e;
    }
    let items: Vec<Value> = rt
        .inbox_list()
        .into_iter()
        .map(|it| {
            json!({
                "id": it.id,
                "kind": it.kind,
                "name": it.name,
                "size": it.size,
                "ts": it.ts,
                "pasted": it.pasted,
            })
        })
        .collect();
    json_resp(200, json!({"ok": true, "items": items}))
}

async fn inbox_clear(
    State(rt): State<Arc<Runtime>>,
    headers: HeaderMap,
    Query(q): Query<InboxDeleteQuery>,
) -> Response {
    if let Some(e) = auth(&rt, &headers) {
        return e;
    }
    // 带 ?id= 时删除单条；不带 id 才清空全部（兼容旧调用）
    if let Some(id) = q.id {
        let id = id.trim().to_string();
        if id.is_empty() {
            return err(422, "invalid_json", "缺少 id");
        }
        let removed = rt.remove_inbox_item(&id);
        log::info!(target: "shunyu", "[inbox] 删除单条 id={id} removed={removed}");
        return json_resp(200, json!({"ok": true, "removed": removed}));
    }
    let cleared = rt.clear_inbox();
    log::info!(target: "shunyu", "[inbox] 已清空收件箱（{cleared} 项）");
    json_resp(200, json!({"ok": true, "cleared": cleared}))
}

async fn fallback() -> Response {
    err(404, "not_found", "接口不存在")
}

pub fn build_router(runtime: Arc<Runtime>) -> Router {
    Router::new()
        .route("/", get(root))
        .route("/api/health", get(health))
        .route("/api/utterance", post(utterance))
        .route("/api/text", post(text))
        .route("/api/media", post(media))
        .route("/api/commit", post(commit))
        .route("/api/cancel", post(cancel))
        .route("/api/inbox", get(inbox_list).delete(inbox_clear))
        .fallback(fallback)
        .layer(DefaultBodyLimit::disable())
        .with_state(runtime)
}

fn set_server_state(rt: &Arc<Runtime>, started: bool, error: Option<String>, host: &str, port: u16) {
    if let Ok(mut st) = rt.server_state.lock() {
        st.started = started;
        st.error = error;
        st.host = host.to_string();
        st.port = port;
    }
}

/// 在独立线程中启动 tokio + axum HTTP 服务（不阻塞调用方）。
pub fn spawn_http(runtime: Arc<Runtime>, host: String, port: u16) {
    let rt_thread = runtime.clone();
    let host_thread = host.clone();
    let ok = std::thread::Builder::new()
        .name("shunyu-http".to_string())
        .spawn(move || {
            let tokio_rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(r) => r,
                Err(e) => {
                    log::error!(target: "shunyu", "HTTP 运行时创建失败: {e}");
                    set_server_state(&rt_thread, false, Some(format!("HTTP 运行时创建失败：{e}")), &host_thread, port);
                    return;
                }
            };
            tokio_rt.block_on(async move {
                let addr = format!("{host_thread}:{port}");
                let listener = match tokio::net::TcpListener::bind(&addr).await {
                    Ok(l) => l,
                    Err(e) => {
                        log::error!(target: "shunyu", "[http] 监听 {addr} 失败: {e}");
                        set_server_state(&rt_thread, false, Some(format!("端口 {port} 启动失败：{e}")), &host_thread, port);
                        return;
                    }
                };
                let actual_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
                log::info!(target: "shunyu", "[http] HTTP 服务已启动 {host_thread}:{actual_port}");
                set_server_state(&rt_thread, true, None, &host_thread, actual_port);
                rt_thread.start_mdns(actual_port);
                let app = build_router(rt_thread.clone());
                if let Err(e) = axum::serve(listener, app).await {
                    log::error!(target: "shunyu", "[http] 服务异常退出: {e}");
                    set_server_state(&rt_thread, false, Some(format!("HTTP 服务异常退出：{e}")), &host_thread, port);
                }
            });
        });
    if let Err(e) = ok {
        log::error!(target: "shunyu", "无法启动 HTTP 线程: {e}");
        set_server_state(&runtime, false, Some(format!("无法启动 HTTP 线程：{e}")), &host, port);
    }
}

// 供单元测试或诊断使用（避免未使用告警）
#[allow(dead_code)]
pub fn clean_preview(raw: &str, mode: &str, rules: &crate::rules::EngineRules, template: Option<&str>) -> String {
    clean_text(raw, mode, rules, template).text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asr::{AsrResult, AudioError, AsrEngine};
    use crate::config::Config;
    use crate::rules::{read_dictionary, update_dictionary, DictItem};
    use crate::runtime::Runtime;
    use crate::store::now_ts;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::path::PathBuf;

    struct FakeAsr {
        text: std::sync::Mutex<String>,
        exc: std::sync::Mutex<Option<String>>,
        /// 预设队列：长语音逐段识别时按顺序返回不同文本（为空则用 text）。
        outputs: std::sync::Mutex<std::collections::VecDeque<String>>,
    }

    impl AsrEngine for FakeAsr {
        fn transcribe(&self, _wav: &[u8], _max_seconds: u32) -> Result<AsrResult, AudioError> {
            if let Some(e) = self.exc.lock().unwrap().clone() {
                return Err(AudioError(e));
            }
            if let Some(t) = self.outputs.lock().unwrap().pop_front() {
                return Ok(AsrResult { text: t, duration_ms: 1500.0, asr_ms: 42.0 });
            }
            Ok(AsrResult { text: self.text.lock().unwrap().clone(), duration_ms: 1500.0, asr_ms: 42.0 })
        }
    }

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";
    const SAMPLE_RAW: &str = "嗯，我我我觉得这个方案可以，然后明天再确认一下。";
    const SAMPLE_CLEAN: &str = "我觉得这个方案可以，明天再确认一下。";

    struct TestEnv {
        dir: PathBuf,
        rt: Arc<Runtime>,
        fake: Arc<FakeAsr>,
        port: u16,
        _tokio: tokio::runtime::Runtime,
    }

    impl Drop for TestEnv {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn start_env() -> TestEnv {
        let dir = std::env::temp_dir().join(format!("shunyu_rs_test_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = Config {
            token: TOKEN.to_string(),
            pc_name: "TEST-PC".to_string(),
            dry_run: true,
            model_dir: dir.join("models").to_string_lossy().to_string(),
            ..Config::default()
        };
        let cfg_path = dir.join("config.json");
        crate::config::save_config(&cfg, &cfg_path).unwrap();
        let fake = Arc::new(FakeAsr {
            text: std::sync::Mutex::new(SAMPLE_RAW.to_string()),
            exc: std::sync::Mutex::new(None),
            outputs: std::sync::Mutex::new(std::collections::VecDeque::new()),
        });
        let rt = Runtime::new(cfg, cfg_path, dir.clone(), Some(fake.clone()), false);
        let tokio_rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let std_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        std_listener.set_nonblocking(true).unwrap();
        let port = std_listener.local_addr().unwrap().port();
        let listener = {
            let _guard = tokio_rt.enter();
            tokio::net::TcpListener::from_std(std_listener).unwrap()
        };
        let app = build_router(rt.clone());
        tokio_rt.spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        TestEnv { dir, rt, fake, port, _tokio: tokio_rt }
    }

    fn http(port: u16, method: &str, path: &str, token: Option<&str>, extra: &[(&str, &str)], body: &[u8]) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
        if let Some(t) = token {
            req.push_str(&format!("X-Pair-Token: {t}\r\n"));
        }
        for (k, v) in extra {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str(&format!("Content-Length: {}\r\n", body.len()));
        if !extra.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) {
            req.push_str("Content-Type: application/json\r\n");
        }
        req.push_str("\r\n");
        stream.write_all(req.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).unwrap();
        let text = String::from_utf8_lossy(&buf).to_string();
        let status = text.split_whitespace().nth(1).and_then(|s| s.parse::<u16>().ok()).unwrap_or(0);
        let body = text.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
        (status, body)
    }

    fn j(port: u16, method: &str, path: &str, token: Option<&str>, extra: &[(&str, &str)], body: &[u8]) -> (u16, Value) {
        let (status, text) = http(port, method, path, token, extra, body);
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    #[test]
    fn auth_health_and_devices() {
        let env = start_env();
        let (st, v) = j(env.port, "GET", "/api/health", None, &[], b"");
        assert_eq!(st, 401);
        assert_eq!(v["error"], "bad_token");
        let (st, _) = j(env.port, "GET", "/api/health", Some("wrong"), &[], b"");
        assert_eq!(st, 401);
        assert!(env.rt.device_list().is_empty());

        let name = percent_encoding::utf8_percent_encode("小明的 iPhone", percent_encoding::NON_ALPHANUMERIC).to_string();
        let (st, v) = j(
            env.port, "GET", "/api/health", Some(TOKEN),
            &[("X-Device-Id", "dev-abc"), ("X-Device-Name", name.as_str())], b"",
        );
        assert_eq!(st, 200);
        assert_eq!(v["ok"], true);
        assert_eq!(v["paused"], false);
        assert_eq!(v["pc_name"], "TEST-PC");
        assert_eq!(v["default_mode"], "light");
        assert_eq!(v["model_ready"], true);
        assert!(v["version"].as_str().unwrap().starts_with("0.10."));
        assert_eq!(
            v["features"],
            json!(["text", "media", "long_audio", "edit_preview", "llm_local", "online_api", "mdns"])
        );
        assert_eq!(v["llm"]["enabled"], false);
        assert_eq!(v["llm"]["model"], "qwen2.5-0.5b-instruct-q4_k_m");
        assert_eq!(v["llm"]["state"], "not_imported");
        assert_eq!(v["llm"]["model_ready"], false);
        assert_eq!(v["llm"]["loaded"], false);
        assert_eq!(v["llm"]["last_error"], Value::Null);
        assert_eq!(v["online"]["enabled"], false);
        assert_eq!(v["online"]["provider"], "deepseek");
        assert_eq!(v["online"]["model"], "deepseek-flash");
        assert_eq!(v["online"]["state"], "disabled");
        assert_eq!(v["online"]["daily_limit"], 100);
        assert_eq!(v["online"]["today"]["calls"], 0);
        assert_eq!(v["online"]["last"], Value::Null);
        assert!(v["online"].get("key").is_none());
        assert!(v["online"].get("base_url").is_none());
        assert_eq!(v["text_max_chars"], 10000);
        assert_eq!(v["media_max_bytes"], 20 * 1024 * 1024);
        assert_eq!(v["long_max_seconds"], 300);
        assert_eq!(v["audio_max_bytes"], 12 * 1024 * 1024);
        assert_eq!(v["max_seconds"], 60);
        let devs = env.rt.device_list();
        assert_eq!(devs.len(), 1);
        assert_eq!(devs[0].id, "dev-abc");
        assert_eq!(devs[0].name, "小明的 iPhone");
        assert_eq!(v["templates"][0]["id"], "todo");
        assert_eq!(v["templates"][0]["name"], "待办");
        assert_eq!(v["templates"][0]["engine"], "rule");
        assert_eq!(v["templates"].as_array().unwrap().len(), 5);
        assert_eq!(v["templates"][3]["id"], "req");
        assert_eq!(v["templates"][3]["name"], "需求整理");
        assert_eq!(v["templates"][3]["engine"], "llm");
        assert_eq!(v["templates"][4]["id"], "minutes");
        assert_eq!(v["templates"][4]["name"], "会议纪要");
        assert_eq!(v["templates"][4]["engine"], "llm");
    }

    #[test]
    fn preview_commit_history_and_expired() {
        let env = start_env();
        let (st, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=0", Some(TOKEN), &[], &test_wav());
        assert_eq!(st, 200);
        assert_eq!(v["ok"], true);
        assert_eq!(v["sent"], false);
        assert_eq!(v["text"], SAMPLE_CLEAN);
        let uid = v["id"].as_str().unwrap().to_string();
        let hist = env.rt.history_list();
        assert_eq!(hist.len(), 1);
        assert!(!hist[0].sent);
        let req = serde_json::to_vec(&json!({"id": uid})).unwrap();
        let (st, v) = j(env.port, "POST", "/api/commit", Some(TOKEN), &[], &req);
        assert_eq!(st, 200);
        assert_eq!(v["sent"], true);
        assert_eq!(v["inject"]["method"], "dry_run");
        assert!(env.rt.history_list()[0].sent);
        let (st, v) = j(env.port, "POST", "/api/commit", Some(TOKEN), &[], &req);
        assert_eq!(st, 410);
        assert_eq!(v["error"], "expired");
    }

    #[test]
    fn notice_only_after_real_send() {
        use crate::notify::{ReceiveEvent, ReceiveKind};
        let env = start_env();
        let notices: Arc<std::sync::Mutex<Vec<ReceiveEvent>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = notices.clone();
        env.rt.set_receive_listener(move |ev| sink.lock().unwrap().push(ev));

        // 预览确认（语音）：识别完成只暂存，不提醒
        let (st, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=0", Some(TOKEN), &[], &test_wav());
        assert_eq!(st, 200);
        assert_eq!(v["sent"], false);
        assert!(notices.lock().unwrap().is_empty());

        // 点击发送、真正注入成功后才提醒
        let uid = v["id"].as_str().unwrap().to_string();
        let req = serde_json::to_vec(&json!({"id": uid})).unwrap();
        let (st, v) = j(env.port, "POST", "/api/commit", Some(TOKEN), &[], &req);
        assert_eq!(st, 200);
        assert_eq!(v["sent"], true);
        {
            let got = notices.lock().unwrap();
            assert_eq!(got.len(), 1);
            assert_eq!(got[0].kind, ReceiveKind::Voice);
            assert_eq!(got[0].detail, SAMPLE_CLEAN);
        }
        notices.lock().unwrap().clear();

        // 直发成功：提醒一次
        let (st, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=1", Some(TOKEN), &[], &test_wav());
        assert_eq!(st, 200);
        assert_eq!(v["sent"], true);
        {
            let got = notices.lock().unwrap();
            assert_eq!(got.len(), 1);
            assert_eq!(got[0].kind, ReceiveKind::Voice);
        }
        notices.lock().unwrap().clear();

        // 预览确认（文本）：识别不提醒；提交成功按文本类型提醒
        let (st, v) = j(env.port, "POST", "/api/text?mode=raw&auto_send=0", Some(TOKEN), &[], &serde_json::to_vec(&json!({"text": "今天下午三点开会"})).unwrap());
        assert_eq!(st, 200);
        assert_eq!(v["sent"], false);
        assert!(notices.lock().unwrap().is_empty());
        let uid = v["id"].as_str().unwrap().to_string();
        let req = serde_json::to_vec(&json!({"id": uid})).unwrap();
        let (st, v) = j(env.port, "POST", "/api/commit", Some(TOKEN), &[], &req);
        assert_eq!(st, 200);
        assert_eq!(v["sent"], true);
        {
            let got = notices.lock().unwrap();
            assert_eq!(got.len(), 1);
            assert_eq!(got[0].kind, ReceiveKind::Text);
            assert_eq!(got[0].detail, "今天下午三点开会");
        }
        notices.lock().unwrap().clear();

        // 编辑后提交：仍按原来源提醒，摘要用最终发送的文本
        let (st, v) = j(env.port, "POST", "/api/text?mode=raw&auto_send=0", Some(TOKEN), &[], &serde_json::to_vec(&json!({"text": "原文"})).unwrap());
        assert_eq!(st, 200);
        let uid = v["id"].as_str().unwrap().to_string();
        let req = serde_json::to_vec(&json!({"id": uid, "text": "改后文本"})).unwrap();
        let (st, v) = j(env.port, "POST", "/api/commit", Some(TOKEN), &[], &req);
        assert_eq!(st, 200);
        assert_eq!(v["sent"], true);
        {
            let got = notices.lock().unwrap();
            assert_eq!(got.len(), 1);
            assert_eq!(got[0].kind, ReceiveKind::Text);
            assert_eq!(got[0].detail, "改后文本");
        }
        notices.lock().unwrap().clear();

        // 取消待发送：不提醒
        let (st, v) = j(env.port, "POST", "/api/text?mode=raw&auto_send=0", Some(TOKEN), &[], &serde_json::to_vec(&json!({"text": "不要发"})).unwrap());
        assert_eq!(st, 200);
        let uid = v["id"].as_str().unwrap().to_string();
        let req = serde_json::to_vec(&json!({"id": uid})).unwrap();
        let (st, _) = j(env.port, "POST", "/api/cancel", Some(TOKEN), &[], &req);
        assert_eq!(st, 200);
        assert!(notices.lock().unwrap().is_empty());
    }

    #[test]
    fn auto_send_empty_and_cancel() {
        let env = start_env();
        let (st, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=1", Some(TOKEN), &[], &test_wav());
        assert_eq!(st, 200);
        assert_eq!(v["sent"], true);
        assert!(env.rt.history_list()[0].sent);

        *env.fake.text.lock().unwrap() = String::new();
        let (st, v) = j(env.port, "POST", "/api/utterance", Some(TOKEN), &[], &test_wav());
        assert_eq!(st, 422);
        assert_eq!(v["error"], "empty_text");
        assert_eq!(env.rt.history_list().len(), 1);

        *env.fake.text.lock().unwrap() = SAMPLE_RAW.to_string();
        let (_, v) = j(env.port, "POST", "/api/utterance", Some(TOKEN), &[], &test_wav());
        let uid = v["id"].as_str().unwrap().to_string();
        assert_eq!(env.rt.history_list().len(), 2);
        let req = serde_json::to_vec(&json!({"id": uid})).unwrap();
        let (st, v) = j(env.port, "POST", "/api/cancel", Some(TOKEN), &[], &req);
        assert_eq!(st, 200);
        assert_eq!(v["cancelled"], true);
        assert!(env.rt.history_list().iter().all(|h| h.id != uid));
    }

    #[test]
    fn paused_busy_errors() {
        let env = start_env();
        env.rt.set_paused(true);
        let (st, v) = j(env.port, "POST", "/api/utterance", Some(TOKEN), &[], &test_wav());
        assert_eq!(st, 503);
        assert_eq!(v["error"], "paused");
        let (_, h) = j(env.port, "GET", "/api/health", Some(TOKEN), &[], b"");
        assert_eq!(h["paused"], true);
        env.rt.set_paused(false);

        // 处理中 → 409 busy
        {
            let _guard = env.rt.process_lock_guard_for_test();
            let (st, v) = j(env.port, "POST", "/api/utterance", Some(TOKEN), &[], &test_wav());
            assert_eq!(st, 409);
            assert_eq!(v["error"], "busy");
            let req = serde_json::to_vec(&json!({"id": "nope"})).unwrap();
            let (st, _) = j(env.port, "POST", "/api/commit", Some(TOKEN), &[], &req);
            assert_eq!(st, 409);
        }
        let req = serde_json::to_vec(&json!({"id": "nope"})).unwrap();
        let (st, _) = j(env.port, "POST", "/api/commit", Some(TOKEN), &[], &req);
        assert_eq!(st, 410);

        *env.fake.exc.lock().unwrap() = Some("需要 16kHz 采样率".to_string());
        let (st, v) = j(env.port, "POST", "/api/utterance", Some(TOKEN), &[], &test_wav());
        assert_eq!(st, 422);
        assert_eq!(v["error"], "invalid_audio");
        *env.fake.exc.lock().unwrap() = None;

        // 过大：超过长语音字节上限（12 MB）
        let big = vec![b'x'; crate::runtime::AUDIO_MAX_BYTES + 1];
        let (st, v) = j(env.port, "POST", "/api/utterance", Some(TOKEN), &[], &big);
        assert_eq!(st, 413);
        assert_eq!(v["error"], "audio_too_large");

        let (st, v) = j(env.port, "POST", "/api/utterance", Some(TOKEN), &[], b"");
        assert_eq!(st, 422);
        assert_eq!(v["error"], "invalid_audio");
    }

    #[test]
    fn default_mode_and_token_reset() {
        let env = start_env();
        {
            let mut cfg = env.rt.config();
            cfg.default_mode = "raw".to_string();
            env.rt.apply_config(cfg).unwrap();
        }
        let (_, v) = j(env.port, "POST", "/api/utterance", Some(TOKEN), &[], &test_wav());
        assert_eq!(v["mode"], "raw");
        assert_eq!(v["text"], SAMPLE_RAW);
        {
            let mut cfg = env.rt.config();
            cfg.default_mode = "light".to_string();
            env.rt.apply_config(cfg).unwrap();
        }
        env.rt.touch_device(Some("d1"), Some("phone"));
        assert_eq!(env.rt.device_list().len(), 1);
        let new_token = env.rt.reset_token().unwrap();
        assert_ne!(new_token, TOKEN);
        assert!(env.rt.device_list().is_empty());
        let (st, _) = j(env.port, "GET", "/api/health", Some(TOKEN), &[], b"");
        assert_eq!(st, 401);
        let (st, _) = j(env.port, "GET", "/api/health", Some(&new_token), &[], b"");
        assert_eq!(st, 200);
    }

    #[test]
    fn template_param_and_delete_last() {
        let env = start_env();
        let (st, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=0&template=todo", Some(TOKEN), &[], &test_wav());
        assert_eq!(st, 200);
        assert_eq!(v["text"], format!("- [ ] {SAMPLE_CLEAN}"));
        assert_eq!(v["template"], "todo");
        let (_, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=0", Some(TOKEN), &[], &test_wav());
        assert_eq!(v["text"], SAMPLE_CLEAN);
        assert!(v.get("template").is_none());
        let (_, v) = j(env.port, "POST", "/api/utterance?mode=raw&auto_send=0&template=email", Some(TOKEN), &[], &test_wav());
        assert_eq!(v["text"], format!("主题：{SAMPLE_RAW}"));
        assert_eq!(v["template"], "email");

        *env.fake.text.lock().unwrap() = "今天天气不错。删除上一句".to_string();
        let (st, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=0", Some(TOKEN), &[], &test_wav());
        assert_eq!(st, 422);
        assert_eq!(v["error"], "empty_text");
        assert!(v["message"].as_str().unwrap().contains("整理后没有可发送的文本"));
    }

    #[test]
    fn text_send_raw_light_and_errors() {
        let env = start_env();
        let req = |t: &str| serde_json::to_vec(&json!({"text": t})).unwrap();

        // 鉴权
        let (st, v) = j(env.port, "POST", "/api/text", None, &[], &req("hello"));
        assert_eq!(st, 401);
        assert_eq!(v["error"], "bad_token");

        // 缺少 text / 非法 JSON
        let (st, v) = j(env.port, "POST", "/api/text", Some(TOKEN), &[], b"{}");
        assert_eq!(st, 422);
        assert_eq!(v["error"], "invalid_json");
        let (st, v) = j(env.port, "POST", "/api/text", Some(TOKEN), &[], &req("  \n "));
        assert_eq!(st, 422);
        assert_eq!(v["error"], "empty_text");
        assert_eq!(v["message"], "没有可发送的文本");

        // 超长
        let big = "a".repeat(10001);
        let (st, v) = j(env.port, "POST", "/api/text", Some(TOKEN), &[], &req(&big));
        assert_eq!(st, 413);
        assert_eq!(v["error"], "text_too_large");
        assert_eq!(v["message"], "文本过长，上限 10000 字");

        // 原样发送：仅裁剪首尾空白，不改内部换行/空格/标点
        let raw = "  第一行\n  第二行  保留  空格, 123  ";
        let (st, v) = j(env.port, "POST", "/api/text?auto_send=1", Some(TOKEN), &[], &req(raw));
        assert_eq!(st, 200);
        assert_eq!(v["ok"], true);
        assert_eq!(v["mode"], "raw");
        assert_eq!(v["text"], "第一行\n  第二行  保留  空格, 123");
        assert_eq!(v["raw_text"], "第一行\n  第二行  保留  空格, 123");
        assert_eq!(v["sent"], true);
        assert_eq!(v["inject"]["method"], "dry_run");
        assert!(v["id"].as_str().unwrap().starts_with("t_"));
        let hist = env.rt.history_list();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].text, "第一行\n  第二行  保留  空格, 123");
        assert_eq!(hist[0].mode, "raw");
        assert!(hist[0].sent);

        // 轻整理 + 不自动粘贴（只入待发送与历史）
        let raw2 = "嗯，我我我觉得这个方案可以，然后明天再确认一下。";
        let (st, v) = j(env.port, "POST", "/api/text?mode=light&auto_send=0", Some(TOKEN), &[], &req(raw2));
        assert_eq!(st, 200);
        assert_eq!(v["mode"], "light");
        assert_eq!(v["text"], SAMPLE_CLEAN);
        assert_eq!(v["sent"], false);
        assert!(v.get("inject").is_none());
        let hist = env.rt.history_list();
        assert_eq!(hist.len(), 2);
        assert_eq!(hist[0].text, SAMPLE_CLEAN);
        assert!(!hist[0].sent);
        let draft_id = v["id"].as_str().unwrap().to_string();
        let creq = serde_json::to_vec(&json!({"id": draft_id})).unwrap();
        let (st, v) = j(env.port, "POST", "/api/commit", Some(TOKEN), &[], &creq);
        assert_eq!(st, 200);
        assert_eq!(v["sent"], true);

        // 轻整理 + 模板
        let (st, v) = j(env.port, "POST", "/api/text?mode=light&auto_send=0&template=todo", Some(TOKEN), &[], &req(raw2));
        assert_eq!(st, 200);
        assert_eq!(v["text"], format!("- [ ] {SAMPLE_CLEAN}"));
        assert_eq!(v["template"], "todo");

        // 重贴最近一条
        let res = env.rt.repaste_last();
        assert_eq!(res["status"], "ok");
        assert_eq!(res["inject"]["method"], "dry_run");

        // 暂停
        env.rt.set_paused(true);
        let (st, v) = j(env.port, "POST", "/api/text", Some(TOKEN), &[], &req("hi"));
        assert_eq!(st, 503);
        assert_eq!(v["error"], "paused");
        env.rt.set_paused(false);
    }

    #[test]
    fn repaste_without_history() {
        let env = start_env();
        let res = env.rt.repaste_last();
        assert_eq!(res["status"], "empty");
    }

    #[test]
    fn commit_with_edited_text() {
        let env = start_env();
        let (st, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=0", Some(TOKEN), &[], &test_wav());
        assert_eq!(st, 200);
        let uid = v["id"].as_str().unwrap().to_string();
        assert_eq!(env.rt.history_list()[0].text, SAMPLE_CLEAN);

        // 编辑后提交：首尾空白裁剪、内部换行保留；历史/最近一条都更新为编辑后文本
        let creq = serde_json::to_vec(&json!({"id": uid, "text": "  我改过的内容\n第二行  "})).unwrap();
        let (st, v) = j(env.port, "POST", "/api/commit", Some(TOKEN), &[], &creq);
        assert_eq!(st, 200);
        assert_eq!(v["sent"], true);
        assert_eq!(v["text"], "我改过的内容\n第二行");
        let hist = env.rt.history_list();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].text, "我改过的内容\n第二行");
        assert!(hist[0].sent);
        // 重贴最近一条用过编辑后文本（dry_run 返回 ok）
        assert_eq!(env.rt.repaste_last()["status"], "ok");

        // 编辑为空 → 422，不清掉待发送；随后仍可用原文提交
        let (_, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=0", Some(TOKEN), &[], &test_wav());
        let uid2 = v["id"].as_str().unwrap().to_string();
        let empty = serde_json::to_vec(&json!({"id": uid2, "text": "  \n "})).unwrap();
        let (st, v) = j(env.port, "POST", "/api/commit", Some(TOKEN), &[], &empty);
        assert_eq!(st, 422);
        assert_eq!(v["error"], "empty_text");
        assert_eq!(v["message"], "没有可发送的文本");
        let plain = serde_json::to_vec(&json!({"id": uid2})).unwrap();
        let (st, v) = j(env.port, "POST", "/api/commit", Some(TOKEN), &[], &plain);
        assert_eq!(st, 200);
        assert_eq!(v["sent"], true);
        assert_eq!(v["text"], SAMPLE_CLEAN);
        assert_eq!(env.rt.history_list()[0].text, SAMPLE_CLEAN);

        // 编辑超长 → 413；过期 id → 410
        let (_, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=0", Some(TOKEN), &[], &test_wav());
        let uid3 = v["id"].as_str().unwrap().to_string();
        let big = "a".repeat(10001);
        let bigreq = serde_json::to_vec(&json!({"id": uid3, "text": big})).unwrap();
        let (st, v) = j(env.port, "POST", "/api/commit", Some(TOKEN), &[], &bigreq);
        assert_eq!(st, 413);
        assert_eq!(v["error"], "text_too_large");
        let cancel = serde_json::to_vec(&json!({"id": uid3})).unwrap();
        let (st, _) = j(env.port, "POST", "/api/cancel", Some(TOKEN), &[], &cancel);
        assert_eq!(st, 200);
        let expired = serde_json::to_vec(&json!({"id": "nope", "text": "x"})).unwrap();
        let (st, v) = j(env.port, "POST", "/api/commit", Some(TOKEN), &[], &expired);
        assert_eq!(st, 410);
        assert_eq!(v["error"], "expired");
    }

    /// 1 秒有效 WAV（正常语音请求测试用；FakeAsr 不解析内容，直接返回预设文本）。
    fn test_wav() -> Vec<u8> {
        wav_from_samples(&vec![1000i16; 16000])
    }

    fn wav_from_samples(samples: &[i16]) -> Vec<u8> {
        let data_len = (samples.len() * 2) as u32;
        let mut v = Vec::with_capacity(44 + samples.len() * 2);
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data_len).to_le_bytes());
        v.extend_from_slice(b"WAVE");
        v.extend_from_slice(b"fmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&16000u32.to_le_bytes());
        v.extend_from_slice(&32000u32.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data_len.to_le_bytes());
        for s in samples {
            v.extend_from_slice(&s.to_le_bytes());
        }
        v
    }

    #[test]
    fn long_audio_segments_merge_single_history() {
        let env = start_env();
        // 61 秒无静音 WAV（>60 秒触发分段）：硬切 28 + 28 + 5 = 3 段
        let samples = vec![1000i16; 61 * 16000];
        let wav = wav_from_samples(&samples);
        {
            let mut q = env.fake.outputs.lock().unwrap();
            q.push_back("今天先确认需求。".to_string());
            q.push_back("然后整理成文档。".to_string());
            q.push_back("最后发给同事。".to_string());
        }
        let (st, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=0", Some(TOKEN), &[], &wav);
        assert_eq!(st, 200);
        assert_eq!(v["ok"], true);
        assert_eq!(v["segments"], 3);
        assert_eq!(v["timings"]["segments"], 3);
        assert_eq!(v["raw_text"], "今天先确认需求。然后整理成文档。最后发给同事。");
        // 三段合并成一篇后统一轻整理（句首填充词「然后」被去掉）
        let expected = "今天先确认需求。整理成文档。最后发给同事。";
        assert_eq!(v["text"], expected);
        // PC 历史只有一条、id 前缀 u_
        let hist = env.rt.history_list();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].text, expected);
        assert!(v["id"].as_str().unwrap().starts_with("u_"));
        // 短语音（1 秒）保持单段
        let short = wav_from_samples(&vec![1000i16; 16000]);
        let (st, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=0", Some(TOKEN), &[], &short);
        assert_eq!(st, 200);
        assert_eq!(v["segments"], 1);
        assert_eq!(v["text"], SAMPLE_CLEAN);

        // 300 秒整的 WAV 大小不超过请求体上限（允许 5 分钟口述）
        let samples300 = vec![0i16; 300 * 16000];
        let wav300 = wav_from_samples(&samples300);
        assert!(wav300.len() <= crate::runtime::AUDIO_MAX_BYTES);
    }

    #[test]
    fn media_saves_files_and_errors() {
        let env = start_env();
        let enc = |s: &str| percent_encoding::utf8_percent_encode(s, percent_encoding::NON_ALPHANUMERIC).to_string();

        // 鉴权
        let (st, v) = j(env.port, "POST", "/api/media", None, &[("Content-Type", "image/png")], b"x");
        assert_eq!(st, 401);
        assert_eq!(v["error"], "bad_token");

        // 空数据
        let (st, v) = j(env.port, "POST", "/api/media", Some(TOKEN), &[("Content-Type", "image/png")], b"");
        assert_eq!(st, 422);
        assert_eq!(v["error"], "invalid_media");
        assert_eq!(v["message"], "未收到文件数据");

        // 不支持的类型
        let (st, v) = j(env.port, "POST", "/api/media", Some(TOKEN), &[("Content-Type", "text/plain")], b"hello");
        assert_eq!(st, 415);
        assert_eq!(v["error"], "unsupported_media_type");
        assert_eq!(v["message"], "不支持的文件类型");

        // PDF：保存到收件目录，文件名清洗，不写剪贴板
        let name = enc("../../报告 2026.pdf");
        let (st, v) = j(
            env.port,
            "POST",
            "/api/media?paste=1",
            Some(TOKEN),
            &[("Content-Type", "application/pdf"), ("X-File-Name", name.as_str())],
            b"%PDF-1.4 fake",
        );
        assert_eq!(st, 200);
        assert_eq!(v["ok"], true);
        assert_eq!(v["kind"], "pdf");
        assert_eq!(v["name"], "报告 2026.pdf");
        assert_eq!(v["pasted"], false);
        assert!(v["id"].as_str().unwrap().starts_with("m_"));
        let inbox = env.dir.join("inbox");
        let path = std::path::PathBuf::from(v["path"].as_str().unwrap());
        assert_eq!(path.parent().unwrap(), inbox.as_path());
        assert_eq!(std::fs::read(&path).unwrap(), b"%PDF-1.4 fake");

        // 重名自动编号
        let (st, v2) = j(
            env.port,
            "POST",
            "/api/media",
            Some(TOKEN),
            &[("Content-Type", "application/pdf"), ("X-File-Name", name.as_str())],
            b"%PDF-1.4 fake 2",
        );
        assert_eq!(st, 200);
        assert_eq!(v2["name"], "报告 2026-1.pdf");

        // PNG：有效图保存成功（dry_run 下不写剪贴板）
        let mut png = Vec::new();
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let img_name = enc("截图.png");
        let (st, v) = j(
            env.port,
            "POST",
            "/api/media",
            Some(TOKEN),
            &[("Content-Type", "image/png"), ("X-File-Name", img_name.as_str())],
            &png,
        );
        assert_eq!(st, 200);
        assert_eq!(v["kind"], "image");
        assert_eq!(v["name"], "截图.png");
        assert_eq!(v["pasted"], false);
        assert_eq!(std::fs::read(v["path"].as_str().unwrap()).unwrap(), png);

        // 超大
        let big = vec![0u8; crate::runtime::MEDIA_MAX_BYTES + 1];
        let (st, v) = j(env.port, "POST", "/api/media", Some(TOKEN), &[("Content-Type", "image/png")], &big);
        assert_eq!(st, 413);
        assert_eq!(v["error"], "media_too_large");
        assert_eq!(v["message"], "文件过大（上限 20 MB）");

        // 暂停
        env.rt.set_paused(true);
        let (st, v) = j(
            env.port,
            "POST",
            "/api/media",
            Some(TOKEN),
            &[("Content-Type", "application/pdf")],
            b"%PDF",
        );
        assert_eq!(st, 503);
        assert_eq!(v["error"], "paused");
        env.rt.set_paused(false);
    }

    #[test]
    fn inbox_api_lists_and_clears_media() {
        let env = start_env();
        let (st, v) = j(env.port, "GET", "/api/inbox", None, &[], b"");
        assert_eq!(st, 401);
        assert_eq!(v["error"], "bad_token");
        let (st, v) = j(env.port, "GET", "/api/inbox", Some(TOKEN), &[], b"");
        assert_eq!(st, 200);
        assert_eq!(v["ok"], true);
        assert_eq!(v["items"], json!([]));

        // 上传 PDF 与 PNG（dry_run 不写剪贴板）
        let (st, v1) = j(
            env.port,
            "POST",
            "/api/media?paste=0",
            Some(TOKEN),
            &[("Content-Type", "application/pdf"), ("X-File-Name", "doc.pdf")],
            b"%PDF-1.4",
        );
        assert_eq!(st, 200);
        let mut png = Vec::new();
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 255, 0, 255]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let (st, v2) = j(
            env.port,
            "POST",
            "/api/media?paste=1",
            Some(TOKEN),
            &[("Content-Type", "image/png"), ("X-File-Name", "shot.png")],
            &png,
        );
        assert_eq!(st, 200);

        let (st, v) = j(env.port, "GET", "/api/inbox", Some(TOKEN), &[], b"");
        assert_eq!(st, 200);
        let items = v["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        // 最新在前；不暴露本地路径
        assert_eq!(items[0]["id"], v2["id"]);
        assert_eq!(items[0]["kind"], "image");
        assert_eq!(items[0]["name"], "shot.png");
        assert_eq!(items[0]["size"].as_u64(), Some(png.len() as u64));
        assert_eq!(items[0]["pasted"], false);
        assert!(items[0].get("path").is_none());
        assert!(items[0].get("file").is_none());
        assert!(items[0]["ts"].is_number());
        assert_eq!(items[1]["id"], v1["id"]);
        assert_eq!(items[1]["kind"], "pdf");
        assert_eq!(items[1]["name"], "doc.pdf");
        assert!(env.dir.join("inbox.json").is_file());

        // 单条删除：?id= 删除一条（需鉴权），空 id 报错，不存在返回 removed=false
        let (st, v) = j(env.port, "DELETE", "/api/inbox?id=", Some(TOKEN), &[], b"");
        assert_eq!(st, 422);
        let one = format!("/api/inbox?id={}", v2["id"].as_str().unwrap());
        let (st, v) = j(env.port, "DELETE", &one, None, &[], b"");
        assert_eq!(st, 401);
        let (st, v) = j(env.port, "DELETE", &one, Some(TOKEN), &[], b"");
        assert_eq!(st, 200);
        assert_eq!(v["ok"], true);
        assert_eq!(v["removed"], true);
        let (st, v) = j(env.port, "GET", "/api/inbox", Some(TOKEN), &[], b"");
        assert_eq!(st, 200);
        let left_items = v["items"].as_array().unwrap();
        assert_eq!(left_items.len(), 1);
        assert_eq!(left_items[0]["id"], v1["id"]);
        let (st, v) = j(env.port, "DELETE", "/api/inbox?id=m_missing", Some(TOKEN), &[], b"");
        assert_eq!(st, 200);
        assert_eq!(v["ok"], true);
        assert_eq!(v["removed"], false);

        // 清空需鉴权；清空后索引为空且收件目录无文件
        let (st, v) = j(env.port, "DELETE", "/api/inbox", None, &[], b"");
        assert_eq!(st, 401);
        let (st, v) = j(env.port, "DELETE", "/api/inbox", Some(TOKEN), &[], b"");
        assert_eq!(st, 200);
        assert_eq!(v["ok"], true);
        assert_eq!(v["cleared"], 1);
        let (st, v) = j(env.port, "GET", "/api/inbox", Some(TOKEN), &[], b"");
        assert_eq!(st, 200);
        assert_eq!(v["items"], json!([]));
        let left: Vec<_> = std::fs::read_dir(env.dir.join("inbox")).unwrap().flatten().collect();
        assert!(left.is_empty());
    }

    #[test]
    fn reload_rules_and_templates() {
        let env = start_env();
        std::fs::write(
            env.rt.rules_file.clone(),
            "templates:\n  - id: code\n    name: 代码\n    format: \"【{text}】\"\n",
        )
        .unwrap();
        env.rt.reload_rules();
        assert_eq!(
            env.rt.templates_public(),
            vec![json!({"id": "code", "name": "代码", "engine": "rule"})]
        );
        let (_, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=0&template=code", Some(TOKEN), &[], &test_wav());
        assert_eq!(v["text"], format!("【{SAMPLE_CLEAN}】"));
    }

    #[test]
    fn llm_config_defaults_and_clamp() {
        let old = Config::from_json_value(&json!({"token": "t", "port": 17890}));
        assert!(!old.llm_enabled);
        assert!(old.llm_model.is_empty());
        assert_eq!(old.llm_threads, 4);
        assert_eq!(old.llm_timeout_ms, 9000);
        assert_eq!(crate::llm::resolve_model_id(&old), "qwen2.5-0.5b-instruct-q4_k_m");

        let clamped = Config::from_json_value(&json!({
            "llm_enabled": true,
            "llm_model": " qwen2.5-0.5b-instruct-q4_0 ",
            "llm_threads": 99,
            "llm_timeout_ms": 100
        }));
        assert!(clamped.llm_enabled);
        assert_eq!(clamped.llm_model, "qwen2.5-0.5b-instruct-q4_0");
        assert_eq!(clamped.llm_threads, 16);
        assert_eq!(clamped.llm_timeout_ms, 1500);
        assert_eq!(crate::llm::resolve_model_id(&clamped), "qwen2.5-0.5b-instruct-q4_0");

        let low = Config::from_json_value(&json!({"llm_threads": 0, "llm_timeout_ms": 99999}));
        assert_eq!(low.llm_threads, 1);
        assert_eq!(low.llm_timeout_ms, 20000);
    }

    #[test]
    fn llm_layer_falls_back_to_rules() {
        let env = start_env();
        let req = |t: &str| serde_json::to_vec(&json!({"text": t})).unwrap();
        let cancel = |id: &str| {
            let body = serde_json::to_vec(&json!({"id": id})).unwrap();
            let _ = j(env.port, "POST", "/api/cancel", Some(TOKEN), &[], &body);
        };

        // 默认关闭：不调用 LLM，响应带 disabled 状态与 llm_ms
        let (st, v) = j(env.port, "POST", "/api/text?mode=light&auto_send=0", Some(TOKEN), &[], &req(SAMPLE_RAW));
        assert_eq!(st, 200);
        assert_eq!(v["text"], SAMPLE_CLEAN);
        assert_eq!(v["llm"]["status"], "disabled");
        assert_eq!(v["llm"]["used"], false);
        assert_eq!(v["timings"]["llm_ms"].as_f64(), Some(0.0));
        cancel(v["id"].as_str().unwrap());

        // 开启但模型未导入：回退第一层，文本与规则一致；health 反映未下载状态
        {
            let mut cfg = env.rt.config();
            cfg.llm_enabled = true;
            env.rt.apply_config(cfg).unwrap();
        }
        let (st, h) = j(env.port, "GET", "/api/health", Some(TOKEN), &[], b"");
        assert_eq!(st, 200);
        assert_eq!(h["llm"]["enabled"], true);
        assert_eq!(h["llm"]["state"], "not_imported");
        assert_eq!(h["llm"]["model_ready"], false);
        assert_eq!(h["llm"]["model"], "qwen2.5-0.5b-instruct-q4_k_m");

        let (st, v) = j(env.port, "POST", "/api/text?mode=light&auto_send=0", Some(TOKEN), &[], &req(SAMPLE_RAW));
        assert_eq!(st, 200);
        assert_eq!(v["text"], SAMPLE_CLEAN);
        assert_eq!(v["llm"]["used"], false);
        assert_eq!(v["llm"]["status"], "fallback");
        assert_eq!(v["llm"]["reason"], "not_imported");
        assert!(v["timings"]["llm_ms"].as_f64().unwrap() >= 0.0);
        cancel(v["id"].as_str().unwrap());

        // raw 不走 LLM
        let (st, v) = j(env.port, "POST", "/api/text?mode=raw&auto_send=0", Some(TOKEN), &[], &req(SAMPLE_RAW));
        assert_eq!(st, 200);
        assert_eq!(v["text"], SAMPLE_RAW);
        assert_eq!(v["llm"]["status"], "disabled");
        cancel(v["id"].as_str().unwrap());

        // 语音 light 同样回退第一层
        let (st, v) = j(env.port, "POST", "/api/utterance?mode=light&auto_send=0", Some(TOKEN), &[], &test_wav());
        assert_eq!(st, 200);
        assert_eq!(v["text"], SAMPLE_CLEAN);
        assert_eq!(v["llm"]["reason"], "not_imported");
        assert!(v.get("llm_ms").is_none());
        assert!(v["timings"]["llm_ms"].is_number());
        cancel(v["id"].as_str().unwrap());

        // engine: llm 的模板：未导入时回退第一层（规则整理 + 模板 format），并标明 template_engine
        std::fs::write(
            env.rt.rules_file.clone(),
            "templates:\n  - id: mail\n    name: 邮件\n    format: \"主题：{text}\"\n    engine: llm\n    prompt: 整理成简洁的邮件正文\n",
        )
        .unwrap();
        env.rt.reload_rules();
        let (_, h) = j(env.port, "GET", "/api/health", Some(TOKEN), &[], b"");
        assert_eq!(h["templates"][0]["engine"], "llm");
        let (st, v) = j(
            env.port,
            "POST",
            "/api/text?mode=light&auto_send=0&template=mail",
            Some(TOKEN),
            &[],
            &req(SAMPLE_RAW),
        );
        assert_eq!(st, 200);
        assert_eq!(v["text"], format!("主题：{SAMPLE_CLEAN}"));
        assert_eq!(v["template"], "mail");
        assert_eq!(v["llm"]["status"], "fallback");
        assert_eq!(v["llm"]["template_engine"], "llm");
        cancel(v["id"].as_str().unwrap());
    }

    #[test]
    fn dictionary_and_rules_upgrade() {
        let env = start_env();
        let path = env.rt.rules_file.clone();
        // 默认模板包含注释与 templates
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# 数字：依赖") && text.contains("templates:"));
        let clean = update_dictionary(
            &path,
            &[
                DictItem { from: "checkGPT".into(), to: "ChatGPT".into() },
                DictItem { from: " sidely ".into(), to: "Sideloadly".into() },
                DictItem { from: "".into(), to: "x".into() },
                DictItem { from: "checkGPT".into(), to: "重复".into() },
            ],
        )
        .unwrap();
        assert_eq!(clean.len(), 2);
        assert_eq!(read_dictionary(&path), clean);
        let text2 = std::fs::read_to_string(&path).unwrap();
        assert!(text2.contains("# 数字：依赖") && text2.contains("fillers:"));
        update_dictionary(&path, &[]).unwrap();
        assert!(read_dictionary(&path).is_empty());
        assert!(std::fs::read_to_string(&path).unwrap().contains("dictionary: []"));

        // 旧版（M1）rules.yaml 自动补齐
        let p2 = env.dir.join("old_rules.yaml");
        std::fs::write(
            &p2,
            "# M1 自定义注释\nfillers:\n  - 嗯\ncommands:\n  换行: \"\\n\"\n  新段落: \"\\n\\n\"\ndictionary: []\npunctuation:\n  add_final_period: true\n",
        )
        .unwrap();
        crate::rules::ensure_rules_file(&p2);
        let t = std::fs::read_to_string(&p2).unwrap();
        assert!(t.contains("# M1 自定义注释") && t.contains("fillers:\n  - 嗯"));
        assert!(!crate::rules::upgrade_rules_file(&p2));
        let eng = crate::rules::load_rules_file(&p2);
        assert!(eng.command_map.iter().any(|(k, v)| k == "删除上一句" && v == crate::rules::DELETE_LAST_TOKEN));
        assert_eq!(eng.templates.len(), 5);
        assert!(eng.templates.iter().any(|t| t.id == "req" && t.engine == "llm"));
        assert!(eng.templates.iter().any(|t| t.id == "minutes" && t.engine == "llm"));
        assert_eq!(crate::rules::load_rules_doc(&p2, false).is_some(), true);
        let _ = now_ts();
    }

    fn serve_online(
        listener: std::net::TcpListener,
        replies: Vec<(u16, String)>,
    ) -> std::thread::JoinHandle<Vec<String>> {
        std::thread::spawn(move || {
            let mut reqs = Vec::new();
            for (status, body) in replies {
                let (mut s, _) = listener.accept().unwrap();
                let mut buf: Vec<u8> = Vec::new();
                let mut tmp = [0u8; 1024];
                loop {
                    match s.read(&mut tmp) {
                        Ok(0) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&tmp[..n]);
                            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                let head = String::from_utf8_lossy(&buf[..pos]).to_ascii_lowercase();
                                let mut need = 0usize;
                                for line in head.lines() {
                                    if let Some(v) = line.strip_prefix("content-length:") {
                                        need = v.trim().parse().unwrap_or(0);
                                    }
                                }
                                if buf.len() >= pos + 4 + need {
                                    break;
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
                reqs.push(String::from_utf8_lossy(&buf).to_string());
                let reason = match status {
                    200 => "OK",
                    429 => "Too Many Requests",
                    _ => "Error",
                };
                let resp = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(resp.as_bytes());
                let _ = s.flush();
            }
            reqs
        })
    }

    #[test]
    fn online_layer_priority_templates_and_fallback() {
        let env = start_env();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let ok1 = json!({
            "choices": [{"message": {"content": "在线整理：明天开会。"}}],
            "usage": {"prompt_tokens": 12, "completion_tokens": 5, "total_tokens": 17, "prompt_cache_hit_tokens": 4, "prompt_cache_miss_tokens": 8}
        })
        .to_string();
        let ok2 = json!({
            "choices": [{"message": {"content": "## 目标\n\n- 在线结构化结果"}}],
            "usage": {"prompt_tokens": 40, "completion_tokens": 10, "total_tokens": 50}
        })
        .to_string();
        let handle = serve_online(
            listener,
            vec![
                (200, ok1),
                (200, ok2),
                (429, r#"{"error":{"message":"rate limit"}}"#.to_string()),
            ],
        );
        {
            let mut cfg = env.rt.config();
            cfg.online_enabled = true;
            cfg.online_provider = "custom".to_string();
            cfg.online_base_url = format!("http://127.0.0.1:{port}/v1");
            cfg.online_model = "fake-model".to_string();
            cfg.online_daily_limit = 10;
            env.rt.apply_config(cfg).unwrap();
        }
        let req = |t: &str| serde_json::to_vec(&json!({"text": t})).unwrap();
        let cancel = |id: &str| {
            let body = serde_json::to_vec(&json!({"id": id})).unwrap();
            let _ = j(env.port, "POST", "/api/cancel", Some(TOKEN), &[], &body);
        };

        let (_, h) = j(env.port, "GET", "/api/health", Some(TOKEN), &[], b"");
        assert_eq!(
            h["features"],
            json!(["text", "media", "long_audio", "edit_preview", "llm_local", "online_api", "mdns"])
        );
        assert_eq!(h["online"]["enabled"], true);
        assert_eq!(h["online"]["provider"], "custom");
        assert_eq!(h["online"]["model"], "fake-model");
        assert_eq!(h["online"]["state"], "ready");
        assert!(h["online"].get("base_url").is_none());
        assert!(h["online"].get("key").is_none());

        // 1) 在线成功：优先在线；llm 跳过；不使用规则结果
        let (st, v) = j(env.port, "POST", "/api/text?mode=light&auto_send=0", Some(TOKEN), &[], &req(SAMPLE_RAW));
        assert_eq!(st, 200);
        assert_eq!(v["text"], "在线整理：明天开会。");
        assert_eq!(v["online"]["used"], true);
        assert_eq!(v["online"]["status"], "ok");
        assert_eq!(v["online"]["provider"], "custom");
        assert_eq!(v["online"]["model"], "fake-model");
        assert_eq!(v["online"]["usage"]["prompt_tokens"], 12);
        assert_eq!(v["online"]["usage"]["completion_tokens"], 5);
        assert_eq!(v["online"]["usage"]["cache_hit_tokens"], 4);
        assert_eq!(v["online"]["usage"]["cost_yuan"], Value::Null);
        assert_eq!(v["llm"]["status"], "skipped");
        assert_eq!(v["llm"]["used"], false);
        assert!(v["timings"]["online_ms"].is_number());
        assert_eq!(v["timings"]["llm_ms"].as_f64(), Some(0.0));
        cancel(v["id"].as_str().unwrap());
        let (_, h) = j(env.port, "GET", "/api/health", Some(TOKEN), &[], b"");
        assert_eq!(h["online"]["today"]["calls"], 1);
        assert_eq!(h["online"]["today"]["prompt_tokens"], 12);
        assert_eq!(h["online"]["last"]["status"], "ok");

        // 2) engine: llm 模板（req）：把模板 prompt 发给在线，输出套 format
        let (st, v) = j(
            env.port,
            "POST",
            "/api/text?mode=light&auto_send=0&template=req",
            Some(TOKEN),
            &[],
            &req(SAMPLE_RAW),
        );
        assert_eq!(st, 200);
        assert_eq!(v["text"], "## 目标\n\n- 在线结构化结果");
        assert_eq!(v["template"], "req");
        assert_eq!(v["online"]["used"], true);
        assert_eq!(v["online"]["template_engine"], "llm");
        assert_eq!(v["llm"]["status"], "skipped");
        cancel(v["id"].as_str().unwrap());

        // 3) 在线失败（429）：回退规则（含 rule 模板 format），llm 未启用 → disabled
        let (st, v) = j(
            env.port,
            "POST",
            "/api/text?mode=light&auto_send=0&template=todo",
            Some(TOKEN),
            &[],
            &req(SAMPLE_RAW),
        );
        assert_eq!(st, 200);
        assert_eq!(v["text"], format!("- [ ] {SAMPLE_CLEAN}"));
        assert_eq!(v["online"]["used"], false);
        assert_eq!(v["online"]["status"], "fallback");
        assert_eq!(v["online"]["reason"], "rate_limit");
        assert_eq!(v["online"]["template_engine"], "rule");
        assert_eq!(v["llm"]["status"], "disabled");
        cancel(v["id"].as_str().unwrap());
        let (_, h) = j(env.port, "GET", "/api/health", Some(TOKEN), &[], b"");
        assert_eq!(h["online"]["today"]["calls"], 2);
        assert_eq!(h["online"]["last"]["reason"], "rate_limit");

        // 4) raw 模式不调用在线
        let (st, v) = j(env.port, "POST", "/api/text?mode=raw&auto_send=0", Some(TOKEN), &[], &req(SAMPLE_RAW));
        assert_eq!(st, 200);
        assert_eq!(v["text"], SAMPLE_RAW);
        assert_eq!(v["online"]["status"], "disabled");
        assert_eq!(v["llm"]["status"], "disabled");
        cancel(v["id"].as_str().unwrap());

        // 5) 每日上限已满（限 1，今日已 2 次）：不再请求在线，直接回退
        {
            let mut cfg = env.rt.config();
            cfg.online_daily_limit = 1;
            env.rt.apply_config(cfg).unwrap();
        }
        let (_, h) = j(env.port, "GET", "/api/health", Some(TOKEN), &[], b"");
        assert_eq!(h["online"]["state"], "daily_limit");
        let (st, v) = j(env.port, "POST", "/api/text?mode=light&auto_send=0", Some(TOKEN), &[], &req(SAMPLE_RAW));
        assert_eq!(st, 200);
        assert_eq!(v["text"], SAMPLE_CLEAN);
        assert_eq!(v["online"]["status"], "fallback");
        assert_eq!(v["online"]["reason"], "daily_limit");
        assert_eq!(v["llm"]["status"], "disabled");
        cancel(v["id"].as_str().unwrap());

        let reqs = handle.join().unwrap();
        assert_eq!(reqs.len(), 3);
        assert!(reqs[0].contains("\"model\":\"fake-model\""));
        assert!(!reqs[0].to_ascii_lowercase().contains("\"thinking\""));
        assert!(reqs[1].contains("Vibe Coding"));
        assert!(!reqs[1].contains("只输出整理后的文本"));
        assert!(reqs[2].contains("只输出整理后的文本"));
    }

    #[test]
    fn old_default_templates_get_llm_templates_upgraded() {
        let env = start_env();
        let old_tpl = "fillers:\n  - 嗯\ncommands:\n  换行: \"\\n\"\n  新段落: \"\\n\\n\"\ntemplates:\n  - id: todo\n    name: 待办\n    format: \"- [ ] {text}\"\n  - id: email\n    name: 邮件\n    format: \"主题：{text}\"\n  - id: quote\n    name: 引用\n    format: \"> {text}\"\nreplacements: []\n";
        let p = env.dir.join("old_default_rules.yaml");
        std::fs::write(&p, old_tpl).unwrap();
        crate::rules::ensure_rules_file(&p);
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("id: req") && text.contains("id: minutes"));
        assert!(text.contains("需求整理") && text.contains("会议纪要"));
        let eng = crate::rules::load_rules_file(&p);
        assert_eq!(
            eng.templates.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            vec!["todo", "email", "quote", "req", "minutes"]
        );
        assert_eq!(eng.templates[3].engine, "llm");
        assert_eq!(eng.templates[4].engine, "llm");
        // 幂等
        assert!(!crate::rules::upgrade_rules_file(&p));

        // 自定义模板不自动追加
        let custom = env.dir.join("custom_rules.yaml");
        std::fs::write(
            &custom,
            "fillers:\n  - 嗯\ncommands:\n  换行: \"\\n\"\n  新段落: \"\\n\\n\"\ntemplates:\n  - id: mine\n    name: 我的模板\n    format: \"【{text}】\"\nreplacements: []\n",
        )
        .unwrap();
        crate::rules::ensure_rules_file(&custom);
        let ctext = std::fs::read_to_string(&custom).unwrap();
        assert!(!ctext.contains("id: req") && !ctext.contains("id: minutes"));
        assert_eq!(crate::rules::load_rules_file(&custom).templates.len(), 1);
    }
}
