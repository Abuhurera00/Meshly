//! HTTP API. See `docs/protocol.md` for the reference.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use meshly_core::{ids, ActionFilter};
use meshly_protocol::*;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{Admin, ClientIp, Principal};
use crate::error::{ApiErr, ApiResult};
use crate::state::AppState;

type S = State<Arc<AppState>>;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/status", get(status))
        .route("/api/shutdown", post(shutdown))
        .route("/api/pair", post(pair))
        .route("/api/pair/code", post(pair_code))
        .route("/api/pages", get(list_pages).post(create_page))
        .route(
            "/api/pages/{id}",
            get(get_page).patch(update_page).delete(delete_page),
        )
        .route("/api/pages/{id}/says", get(list_says).post(say))
        .route("/api/pages/{id}/show", post(show))
        .route("/api/pages/{id}/claim", post(claim))
        .route("/api/pages/{id}/actions", post(post_action))
        .route("/api/pages/{id}/messages", post(post_message))
        .route("/api/actions", get(list_actions))
        .route("/api/actions/ack", post(ack))
        .route("/api/displays", get(list_displays))
        .route("/api/displays/{id}", delete(remove_display))
        .route("/api/me", get(me))
        .route("/api/notify", post(notify))
}

// ------------------------------------------------------------------ system

async fn health() -> Json<Value> {
    Json(json!({
        "ok": true,
        "name": "meshly",
        "version": env!("CARGO_PKG_VERSION"),
        "protocol": PROTOCOL_VERSION,
    }))
}

async fn status(_: Admin, State(st): S) -> ApiResult<Json<Status>> {
    let displays = st.store.list_displays()?;
    let online = displays
        .into_iter()
        .map(|d| st.with_presence(d))
        .filter(|d| d.online)
        .count();
    Ok(Json(Status {
        version: env!("CARGO_PKG_VERSION").to_string(),
        protocol: PROTOCOL_VERSION,
        url: st.primary_url(),
        urls: st.urls.clone(),
        network: st.network.clone(),
        pages: st.store.count_pages()?,
        displays: st.store.list_displays()?.len(),
        displays_online: online,
        pending_actions: st.store.count_pending()?,
        https: st.https,
        autowake: st.autowake_enabled(),
    }))
}

async fn shutdown(_: Admin, State(st): S) -> Json<Value> {
    let st = st.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        st.shutdown.notify_waiters();
    });
    Json(json!({ "ok": true }))
}

// ----------------------------------------------------------------- pairing

async fn pair_code(_: Principal, State(st): S) -> Json<PairCode> {
    let (code, expires_at) = st.new_pair_code();
    let url = format!("{}/#pair={}", st.primary_url(), code);
    Json(PairCode {
        code,
        expires_at,
        url,
    })
}

async fn pair(
    State(st): S,
    ClientIp(ip): ClientIp,
    Json(req): Json<PairRequest>,
) -> ApiResult<Json<PairResponse>> {
    if st.pair_rate_limited(ip) {
        return Err(ApiErr(
            axum::http::StatusCode::TOO_MANY_REQUESTS,
            "too many wrong codes; wait a minute".into(),
        ));
    }
    let code: String = req.code.chars().filter(|c| c.is_ascii_digit()).collect();
    if !st.redeem_pair_code(&code, ip) {
        return Err(ApiErr(
            axum::http::StatusCode::UNAUTHORIZED,
            "wrong or expired code".into(),
        ));
    }
    let name = clean_name(&req.name);
    let token = ids::new_token("mshdsp");
    let paired = st.store.add_display(&name, &ids::hash_token(&token))?;
    tracing::info!(name = %paired.name, id = %paired.id, "paired display");
    Ok(Json(PairResponse {
        token,
        display: paired,
    }))
}

fn clean_name(name: &str) -> String {
    let n: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(60)
        .collect();
    if n.is_empty() {
        "Display".into()
    } else {
        n
    }
}

// ------------------------------------------------------------------- pages

async fn list_pages(_: Principal, State(st): S) -> ApiResult<Json<Vec<PageSummary>>> {
    Ok(Json(st.store.list_pages()?))
}

async fn get_page(_: Principal, State(st): S, Path(id): Path<String>) -> ApiResult<Json<Page>> {
    Ok(Json(st.store.get_page(&id)?))
}

fn check_html(html: &str) -> ApiResult<()> {
    if html.len() > MAX_HTML_BYTES {
        return Err(ApiErr::bad_request(format!(
            "page HTML is larger than {} bytes",
            MAX_HTML_BYTES
        )));
    }
    Ok(())
}

async fn create_page(_: Admin, State(st): S, Json(req): Json<CreatePage>) -> ApiResult<Json<Page>> {
    if req.title.trim().is_empty() {
        return Err(ApiErr::bad_request("title is required"));
    }
    check_html(&req.html)?;
    let target = resolve_target(&st, req.show.as_deref())?;
    let state = req.state.unwrap_or_else(|| json!({}));
    let page = st
        .store
        .create_page(req.title.trim(), &req.html, state, req.owner.as_deref())?;
    st.emit(ServerEvent::PageUpserted { page: page.clone() });
    if let Some(target) = target {
        st.emit(ServerEvent::Show {
            page_id: page.id.clone(),
            display_id: target,
        });
    }
    Ok(Json(page))
}

async fn update_page(
    _: Admin,
    State(st): S,
    Path(id): Path<String>,
    Json(req): Json<UpdatePage>,
) -> ApiResult<Json<Page>> {
    let target = resolve_target(&st, req.show.as_deref())?;
    let mut page = st.store.get_page(&id)?;
    let mut structural = false;
    if let Some(title) = req.title {
        if title.trim().is_empty() {
            return Err(ApiErr::bad_request("title cannot be empty"));
        }
        structural |= title != page.title;
        page.title = title;
    }
    if let Some(html) = req.html {
        check_html(&html)?;
        structural |= html != page.html;
        page.html = html;
    }
    if let Some(state) = req.state {
        page.state = state;
    }
    if let Some(patch) = req.patch {
        merge_patch(&mut page.state, &patch);
    }
    st.store.save_page(&mut page)?;
    if structural {
        st.emit(ServerEvent::PageUpserted { page: page.clone() });
    } else {
        st.emit(ServerEvent::PageState {
            id: page.id.clone(),
            state: page.state.clone(),
            version: page.version,
        });
    }
    if let Some(target) = target {
        st.emit(ServerEvent::Show {
            page_id: page.id.clone(),
            display_id: target,
        });
    }
    Ok(Json(page))
}

async fn delete_page(_: Admin, State(st): S, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    st.store.delete_page(&id)?;
    st.emit(ServerEvent::PageDeleted { id: id.clone() });
    Ok(Json(json!({ "deleted": id })))
}

/// `None` = do not show; `Some(None)` = every display; `Some(Some(id))` = one.
fn resolve_target(st: &AppState, show: Option<&str>) -> ApiResult<Option<Option<String>>> {
    let Some(show) = show.map(str::trim) else {
        return Ok(None);
    };
    if show.is_empty() || show.eq_ignore_ascii_case("all") || show == "*" {
        return Ok(Some(None));
    }
    let displays = st.store.list_displays()?;
    displays
        .iter()
        .find(|d| d.id == show)
        .or_else(|| displays.iter().find(|d| d.name.eq_ignore_ascii_case(show)))
        .map(|d| Some(Some(d.id.clone())))
        .ok_or_else(|| ApiErr::not_found(format!("no display with id or name {show:?}")))
}

async fn show(
    _: Admin,
    State(st): S,
    Path(id): Path<String>,
    body: Option<Json<ShowRequest>>,
) -> ApiResult<Json<Value>> {
    st.store.get_page(&id)?;
    let on = body.and_then(|Json(b)| b.on);
    let target = resolve_target(&st, Some(on.as_deref().unwrap_or("all")))?.flatten();
    st.emit(ServerEvent::Show {
        page_id: id.clone(),
        display_id: target.clone(),
    });
    Ok(Json(json!({ "shown": id, "display_id": target })))
}

async fn claim(
    _: Admin,
    State(st): S,
    Path(id): Path<String>,
    Json(req): Json<ClaimRequest>,
) -> ApiResult<Json<Value>> {
    if req.owner.trim().is_empty() || req.owner.len() > 128 {
        return Err(ApiErr::bad_request("owner must be 1-128 characters"));
    }
    let claimed = st
        .store
        .claim_page(&id, req.owner.trim(), req.wake.as_ref())?;
    Ok(Json(json!({ "id": id, "claimed": claimed })))
}

// -------------------------------------------------------------------- says

async fn list_says(
    _: Principal,
    State(st): S,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<Say>>> {
    st.store.get_page(&id)?;
    Ok(Json(st.store.list_says(&id, 50)?))
}

async fn say(
    _: Admin,
    State(st): S,
    Path(id): Path<String>,
    Json(req): Json<SayRequest>,
) -> ApiResult<Json<Say>> {
    st.store.get_page(&id)?;
    let text = req.text.trim();
    if text.is_empty() {
        return Err(ApiErr::bad_request("text is required"));
    }
    if text.chars().count() > MAX_SAY_CHARS {
        return Err(ApiErr::bad_request(format!(
            "say text is limited to {MAX_SAY_CHARS} characters"
        )));
    }
    let say = st.store.add_say(&id, text)?;
    st.emit(ServerEvent::Say { say: say.clone() });
    Ok(Json(say))
}

// ----------------------------------------------------------------- actions

async fn post_action(
    who: Principal,
    State(st): S,
    Path(id): Path<String>,
    Json(req): Json<PostAction>,
) -> ApiResult<Json<Action>> {
    st.store.get_page(&id)?;
    let name = req.name.trim();
    if name.is_empty() || name.len() > 120 {
        return Err(ApiErr::bad_request("action name must be 1-120 characters"));
    }
    if serde_json::to_vec(&req.payload)
        .map(|v| v.len())
        .unwrap_or(0)
        > 256 * 1024
    {
        return Err(ApiErr::bad_request("action payload is larger than 256 KiB"));
    }
    record(
        &st,
        &id,
        ActionKind::Event,
        name,
        req.payload,
        who.display_id(),
    )
}

async fn post_message(
    who: Principal,
    State(st): S,
    Path(id): Path<String>,
    Json(req): Json<PostMessage>,
) -> ApiResult<Json<Action>> {
    st.store.get_page(&id)?;
    let text = req.text.trim();
    if text.is_empty() {
        return Err(ApiErr::bad_request("text is required"));
    }
    if text.chars().count() > MAX_MESSAGE_CHARS {
        return Err(ApiErr::bad_request(format!(
            "messages are limited to {MAX_MESSAGE_CHARS} characters"
        )));
    }
    record(
        &st,
        &id,
        ActionKind::Message,
        "message",
        json!({ "text": text }),
        who.display_id(),
    )
}

fn record(
    st: &Arc<AppState>,
    page_id: &str,
    kind: ActionKind,
    name: &str,
    payload: Value,
    display_id: Option<&str>,
) -> ApiResult<Json<Action>> {
    let action = st
        .store
        .add_action(page_id, kind, name, payload, display_id)?;
    if let Some(d) = display_id {
        let _ = st.store.touch_display(d);
    }
    st.action_notify.notify_waiters();
    st.emit(ServerEvent::ActionRecorded {
        action: action.clone(),
    });
    crate::wake::on_action(st, &action);
    Ok(Json(action))
}

#[derive(Debug, Deserialize)]
struct ActionsQuery {
    after: Option<i64>,
    page: Option<String>,
    owner: Option<String>,
    /// Default true: only actions not yet acknowledged.
    pending: Option<bool>,
    /// Long-poll for up to this many seconds when nothing matches (max 300).
    wait: Option<u64>,
    /// Acknowledge returned actions atomically ("take" them).
    take: Option<bool>,
    limit: Option<usize>,
}

async fn list_actions(
    _: Admin,
    State(st): S,
    Query(q): Query<ActionsQuery>,
) -> ApiResult<Json<Vec<Action>>> {
    let filter = ActionFilter {
        after: q.after,
        page_id: q.page,
        owner: q.owner,
        pending_only: q.pending.unwrap_or(true),
        limit: q.limit,
    };
    let deadline = tokio::time::Instant::now() + Duration::from_secs(q.wait.unwrap_or(0).min(300));

    loop {
        // Register interest before querying so no notification is missed.
        let notified = st.action_notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();

        let mut found = st.store.list_actions(&filter)?;
        if q.take.unwrap_or(false) && !found.is_empty() {
            let ids: Vec<String> = found.iter().map(|a| a.id.clone()).collect();
            let taken = st.store.ack_actions(&ids)?;
            // Another consumer may have taken some in between.
            found.retain(|a| taken.contains(&a.id));
            let now = meshly_core::now_ms();
            for a in &mut found {
                a.delivered_at = Some(now);
            }
            if !taken.is_empty() {
                st.emit(ServerEvent::ActionsDelivered { ids: taken });
            }
        }
        if !found.is_empty() || tokio::time::Instant::now() >= deadline {
            return Ok(Json(found));
        }
        if tokio::time::timeout_at(deadline, notified).await.is_err() {
            return Ok(Json(Vec::new()));
        }
    }
}

async fn ack(_: Admin, State(st): S, Json(req): Json<AckRequest>) -> ApiResult<Json<AckResponse>> {
    let acked = st.store.ack_actions(&req.ids)?;
    let n = acked.len();
    if n > 0 {
        st.emit(ServerEvent::ActionsDelivered { ids: acked });
    }
    Ok(Json(AckResponse { acknowledged: n }))
}

// ---------------------------------------------------------------- displays

async fn list_displays(_: Admin, State(st): S) -> ApiResult<Json<Vec<Display>>> {
    Ok(Json(
        st.store
            .list_displays()?
            .into_iter()
            .map(|d| st.with_presence(d))
            .collect(),
    ))
}

async fn remove_display(_: Admin, State(st): S, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    st.store.remove_display(&id)?;
    Ok(Json(json!({ "removed": id })))
}

async fn me(who: Principal, State(st): S) -> Json<Value> {
    match who {
        Principal::Admin => Json(json!({ "role": "admin" })),
        Principal::Display(d) => Json(json!({ "role": "display", "display": st.with_presence(d) })),
    }
}

async fn notify(_: Admin, State(st): S, Json(req): Json<NotifyRequest>) -> ApiResult<Json<Value>> {
    let text = req.text.trim().to_string();
    if text.is_empty() {
        return Err(ApiErr::bad_request("text is required"));
    }
    let display_id = resolve_target(&st, Some(req.on.as_deref().unwrap_or("all")))?.flatten();
    st.emit(ServerEvent::Notify {
        text,
        page_id: req.page_id,
        display_id,
    });
    Ok(Json(json!({ "ok": true })))
}
