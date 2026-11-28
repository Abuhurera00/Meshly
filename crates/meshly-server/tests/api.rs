use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use meshly_core::Store;
use meshly_server::{router, AppState};
use serde_json::{json, Value};
use tower::ServiceExt;

const ADMIN: &str = "mshadm_test";

fn app() -> (axum::Router, Arc<AppState>) {
    let state = Arc::new(AppState::new(
        Store::open_in_memory().unwrap(),
        ADMIN,
        vec!["http://localhost:4750".into()],
        "local".into(),
    ));
    (router(state.clone()), state)
}

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    let req = req
        .header("content-type", "application/json")
        .body(if body.is_null() {
            Body::empty()
        } else {
            Body::from(body.to_string())
        })
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let v = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, v)
}

#[tokio::test]
async fn full_round_trip() {
    let (app, _) = app();

    // Unauthenticated access is refused.
    let (s, _) = call(&app, "GET", "/api/pages", None, Value::Null).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Pair a display.
    let (s, code) = call(&app, "POST", "/api/pair/code", Some(ADMIN), Value::Null).await;
    assert_eq!(s, StatusCode::OK);
    let (s, wrong) = call(
        &app,
        "POST",
        "/api/pair",
        None,
        json!({"code":"000000x","name":"x"}),
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{wrong}");
    let (s, paired) = call(
        &app,
        "POST",
        "/api/pair",
        None,
        json!({"code": code["code"], "name": "Phone"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let display_token = paired["token"].as_str().unwrap().to_string();

    // A code works once.
    let (s, _) = call(
        &app,
        "POST",
        "/api/pair",
        None,
        json!({"code": code["code"], "name": "Again"}),
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Agent creates a page; displays cannot.
    let page_body = json!({"title":"Plan","html":"<button data-action=\"ok\">OK</button>","state":{"n":1},"show":"Phone"});
    let (s, _) = call(
        &app,
        "POST",
        "/api/pages",
        Some(&display_token),
        page_body.clone(),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, page) = call(&app, "POST", "/api/pages", Some(ADMIN), page_body).await;
    assert_eq!(s, StatusCode::OK, "{page}");
    let id = page["id"].as_str().unwrap().to_string();

    // Merge patch on state.
    let (_, page) = call(
        &app,
        "PATCH",
        &format!("/api/pages/{id}"),
        Some(ADMIN),
        json!({"patch":{"m":2}}),
    )
    .await;
    assert_eq!(page["state"], json!({"n":1,"m":2}));
    assert_eq!(page["version"], 2);

    // Display clicks and types.
    let (s, _) = call(
        &app,
        "POST",
        &format!("/api/pages/{id}/actions"),
        Some(&display_token),
        json!({"name":"ok","payload":{"x":1}}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = call(
        &app,
        "POST",
        &format!("/api/pages/{id}/messages"),
        Some(&display_token),
        json!({"text":"looks good"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    // Agent takes them exactly once.
    let (_, taken) = call(
        &app,
        "GET",
        "/api/actions?take=true",
        Some(ADMIN),
        Value::Null,
    )
    .await;
    let taken = taken.as_array().unwrap();
    assert_eq!(taken.len(), 2);
    assert_eq!(taken[0]["name"], "ok");
    assert_eq!(taken[1]["kind"], "message");
    let (_, again) = call(&app, "GET", "/api/actions", Some(ADMIN), Value::Null).await;
    assert!(again.as_array().unwrap().is_empty());

    // Says, status, delete.
    let (s, _) = call(
        &app,
        "POST",
        &format!("/api/pages/{id}/says"),
        Some(ADMIN),
        json!({"text":"On it"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (_, says) = call(
        &app,
        "GET",
        &format!("/api/pages/{id}/says"),
        Some(&display_token),
        Value::Null,
    )
    .await;
    assert_eq!(says[0]["text"], "On it");
    let (_, status) = call(&app, "GET", "/api/status", Some(ADMIN), Value::Null).await;
    assert_eq!(status["pages"], 1);
    assert_eq!(status["displays"], 1);
    let (s, _) = call(
        &app,
        "DELETE",
        &format!("/api/pages/{id}"),
        Some(ADMIN),
        Value::Null,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
}

#[tokio::test]
async fn long_poll_wakes_on_new_action() {
    let (app, _) = app();
    let (_, page) = call(
        &app,
        "POST",
        "/api/pages",
        Some(ADMIN),
        json!({"title":"T","html":""}),
    )
    .await;
    let id = page["id"].as_str().unwrap().to_string();

    let waiter = {
        let app = app.clone();
        tokio::spawn(async move {
            call(
                &app,
                "GET",
                "/api/actions?wait=10&take=true",
                Some(ADMIN),
                Value::Null,
            )
            .await
        })
    };
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    call(
        &app,
        "POST",
        &format!("/api/pages/{id}/actions"),
        Some(ADMIN),
        json!({"name":"go"}),
    )
    .await;

    let started = std::time::Instant::now();
    let (_, got) = waiter.await.unwrap();
    assert!(started.elapsed().as_secs() < 5);
    assert_eq!(got[0]["name"], "go");
}

#[tokio::test]
async fn unknown_display_target_is_404() {
    let (app, _) = app();
    let (s, _) = call(
        &app,
        "POST",
        "/api/pages",
        Some(ADMIN),
        json!({"title":"T","html":"","show":"Nope"}),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

fn temp_home(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "meshly-test-{tag}-{}-{}",
        std::process::id(),
        meshly_core::now_ms()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app_with_home(home: &std::path::Path) -> axum::Router {
    let state = Arc::new(
        AppState::new(
            Store::open_in_memory().unwrap(),
            ADMIN,
            vec!["http://localhost:4750".into()],
            "local".into(),
        )
        .with_paths(meshly_core::Paths::at(home)),
    );
    router(state)
}

async fn raw(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Vec<u8>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    let res = app
        .clone()
        .oneshot(req.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, headers, bytes)
}

#[tokio::test]
async fn files_upload_download_and_sandbox() {
    let home = temp_home("files");
    let app = app_with_home(&home);
    let (_, page) = call(
        &app,
        "POST",
        "/api/pages",
        Some(ADMIN),
        json!({"title":"T","html":""}),
    )
    .await;
    let id = page["id"].as_str().unwrap();

    let (s, _, body) = raw(
        &app,
        "POST",
        &format!("/api/pages/{id}/files?name=../../evil.html&mime=text/html"),
        Some(ADMIN),
        b"<script>alert(1)</script>".to_vec(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let meta: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(meta["name"], "evil.html");
    assert_eq!(meta["origin"], "asset");
    let url = meta["url"].as_str().unwrap().to_string();

    // Capability URL works without a token, and is sandboxed.
    let (s, h, bytes) = raw(&app, "GET", &url, None, vec![]).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(bytes, b"<script>alert(1)</script>");
    assert!(h["content-security-policy"]
        .to_str()
        .unwrap()
        .starts_with("sandbox"));
    assert!(h["content-disposition"]
        .to_str()
        .unwrap()
        .starts_with("attachment"));

    // Path tricks are refused.
    let (s, _, _) = raw(&app, "GET", "/f/fl_..%2F..%2Fmeshly.db", None, vec![]).await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    let (_, list) = call(
        &app,
        "GET",
        &format!("/api/files?page={id}"),
        Some(ADMIN),
        Value::Null,
    )
    .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    let (s, _) = call(
        &app,
        "DELETE",
        &format!("/api/files/{}", meta["id"].as_str().unwrap()),
        Some(ADMIN),
        Value::Null,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = raw(&app, "GET", &url, None, vec![]).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let _ = std::fs::remove_dir_all(home);
}

#[tokio::test]
async fn large_html_page_is_accepted() {
    let (app, _) = app();
    let html = "x".repeat(1_900_000);
    let (s, _) = call(
        &app,
        "POST",
        "/api/pages",
        Some(ADMIN),
        json!({"title":"Big","html":html}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
}

#[tokio::test]
async fn claim_is_first_come() {
    let (app, _) = app();
    let (_, page) = call(
        &app,
        "POST",
        "/api/pages",
        Some(ADMIN),
        json!({"title":"T","html":""}),
    )
    .await;
    let id = page["id"].as_str().unwrap();
    let (_, r) = call(
        &app,
        "POST",
        &format!("/api/pages/{id}/claim"),
        Some(ADMIN),
        json!({"owner":"s1","wake":{"agent":"claude-code","session":"s1","cwd":"."}}),
    )
    .await;
    assert_eq!(r["claimed"], true);
    let (_, r) = call(
        &app,
        "POST",
        &format!("/api/pages/{id}/claim"),
        Some(ADMIN),
        json!({"owner":"s2"}),
    )
    .await;
    assert_eq!(r["claimed"], false);
    let (_, p) = call(
        &app,
        "GET",
        &format!("/api/pages/{id}"),
        Some(ADMIN),
        Value::Null,
    )
    .await;
    assert_eq!(p["wake"]["session"], "s1");
}

#[tokio::test]
async fn autowake_resumes_the_owning_session() {
    let home = temp_home("wake");
    std::fs::write(
        home.join("config.json"),
        r#"{"port":4750,"network":{"mode":"local"},"autowake":{"enabled":true,"delay_secs":0}}"#,
    )
    .unwrap();
    // A fake `claude` that records its arguments and stdin.
    let record = home.join("record.txt");
    #[cfg(windows)]
    let fake = {
        let p = home.join("fake-claude.cmd");
        std::fs::write(
            &p,
            format!(
                "@echo off\r\necho ARGS %*> \"{0}\"\r\nmore >> \"{0}\"\r\n",
                record.display()
            ),
        )
        .unwrap();
        p
    };
    #[cfg(unix)]
    let fake = {
        let p = home.join("fake-claude.sh");
        std::fs::write(
            &p,
            format!(
                "#!/bin/sh
echo \"ARGS $*\" > '{0}'
cat >> '{0}'
",
                record.display()
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    };
    std::env::set_var("MESHLY_CLAUDE_BIN", &fake);

    let app = app_with_home(&home);
    let (_, page) = call(
        &app,
        "POST",
        "/api/pages",
        Some(ADMIN),
        json!({"title":"Trip","html":""}),
    )
    .await;
    let id = page["id"].as_str().unwrap();
    call(&app, "POST", &format!("/api/pages/{id}/claim"), Some(ADMIN), json!({"owner":"sess-42","wake":{"agent":"claude-code","session":"sess-42","cwd":home.to_string_lossy()}})).await;
    call(
        &app,
        "POST",
        &format!("/api/pages/{id}/actions"),
        Some(ADMIN),
        json!({"name":"book","payload":{"day":2}}),
    )
    .await;

    let mut text = String::new();
    for _ in 0..100 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        text = std::fs::read_to_string(&record).unwrap_or_default();
        if text.contains("Handle these now") {
            break;
        }
    }
    assert!(text.contains("--resume sess-42"), "{text}");
    assert!(text.contains("\"book\""), "{text}");
    // The action was taken by the wake.
    let (_, pending) = call(&app, "GET", "/api/actions", Some(ADMIN), Value::Null).await;
    assert!(pending.as_array().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(home);
}
