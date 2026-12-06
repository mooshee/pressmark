//! Pressmark Universal Authentication & SEO Integration Test Suite
//!
//! Author: Daniel Hallman

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use pressmark::auth::ChatGptAuthManager;
use pressmark::rate_limit::RateLimiter;
use pressmark::server::{create_router, AppState};
use pressmark::storage::Storage;
use pressmark::stripe::StripeIdempotencyStore;
use serde_json::Value;
use std::sync::Arc;
use tower::ServiceExt;

fn setup_test_app_with_storage() -> (axum::Router, Arc<Storage>) {
    let storage = Arc::new(Storage::new(":memory:").expect("In-memory storage failed"));
    let auth_mgr = ChatGptAuthManager::in_memory().with_storage(Arc::clone(&storage));
    let rate_limiter = RateLimiter::new(1000, 60);
    let stripe_idempotency = StripeIdempotencyStore::new();

    let state = Arc::new(AppState {
        base_url: "https://pressmark.dev".to_string(),
        downloads: Default::default(),
        feedback: None,
        auth_mgr,
        rate_limiter,
        stripe_idempotency,
        storage: Arc::clone(&storage),
    });

    (create_router(state), storage)
}

fn setup_test_app() -> axum::Router {
    setup_test_app_with_storage().0
}

#[tokio::test]
async fn test_seo_robots_and_sitemap_endpoints() {
    let app = setup_test_app();

    // 1. Probe /robots.txt
    let req = Request::builder()
        .uri("/robots.txt")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let content_type = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    assert!(content_type.contains("text/plain"));

    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let body_str = String::from_utf8_lossy(&body_bytes);
    assert!(body_str.contains("User-agent: *"));
    assert!(body_str.contains("Allow: /"));
    assert!(body_str.contains("Sitemap: https://pressmark.dev/sitemap.xml"));
    assert!(body_str.contains("Disallow: /api/v1/auth/"));

    // 2. Probe /sitemap.xml
    let req2 = Request::builder()
        .uri("/sitemap.xml")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let res2 = app.clone().oneshot(req2).await.unwrap();
    assert_eq!(res2.status(), StatusCode::OK);
    let content_type2 = res2
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    assert!(content_type2.contains("application/xml"));

    let body2_bytes = axum::body::to_bytes(res2.into_body(), 1024 * 1024).await.unwrap();
    let body2_str = String::from_utf8_lossy(&body2_bytes);
    assert!(body2_str.contains("<urlset"));
    assert!(body2_str.contains("<loc>https://pressmark.dev/</loc>"));
    assert!(body2_str.contains("<loc>https://pressmark.dev/privacy</loc>"));
    assert!(body2_str.contains("<loc>https://pressmark.dev/terms</loc>"));
}

#[tokio::test]
async fn test_html_head_seo_opengraph_and_breadcrumbs() {
    let app = setup_test_app();

    let req = Request::builder()
        .uri("/")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let html = String::from_utf8_lossy(&body_bytes);

    // Verify Title and Meta tags
    assert!(html.contains("<title>Pressmark — Vector PDF Invoice, Lease &amp; Agreement Studio</title>"));
    assert!(html.contains("<meta name=\"description\""));
    assert!(html.contains("Create invoices, agreements and business documents."));
    assert!(html.contains("<meta name=\"author\" content=\"Daniel Hallman\">"));
    assert!(html.contains("<link rel=\"canonical\" href=\"https://pressmark.dev/\">"));

    // Verify OpenGraph
    assert!(html.contains("<meta property=\"og:title\" content=\"Pressmark — Vector PDF Invoice, Lease &amp; Agreement Studio\">"));
    assert!(html.contains("<meta property=\"og:image\" content=\"https://pressmark.dev/assets/pressmark-og-1200x630.png\">"));

    // Verify Twitter Card
    assert!(html.contains("<meta name=\"twitter:card\" content=\"summary_large_image\">"));

    // Verify JSON-LD Structured Data
    assert!(html.contains("\"@type\": \"WebApplication\""));
    assert!(html.contains("\"name\": \"Pressmark Document Studio\""));
    assert!(html.contains("\"knowsAbout\""));
    assert!(html.contains("\"@type\": \"Person\""));
    assert!(html.contains("\"@type\": \"VideoObject\""));

    // Verify Studio Breadcrumbs & Mobile Navigation Trigger
    assert!(html.contains("id=\"studioBreadcrumbs\""));
    assert!(html.contains("id=\"btnMobileNavToggle\""));

    // Verify Universal Auth Modal
    assert!(html.contains("id=\"modalAuth\""));
    assert!(html.contains("id=\"btnAuthGuest\""));
    assert!(html.contains("id=\"formEmailAuth\""));
    assert!(html.contains("id=\"formApiKeyAuth\""));
}

#[tokio::test]
async fn test_universal_auth_guest_workspace() {
    let app = setup_test_app();

    // 1. Post to /api/v1/auth/guest
    let req = Request::builder()
        .uri("/api/v1/auth/guest")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Extract cookie
    let cookie_header = res
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .expect("Must set session cookie");
    assert!(cookie_header.contains("pressmark_session=guest_sess_"));

    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let json: Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(json["authenticated"], true);
    assert_eq!(json["user"]["provider"], "guest");
    assert_eq!(json["user"]["name"], "Guest Workspace");
    assert_eq!(json["user"]["plan"], "free");

    let session_id = json["session_id"].as_str().unwrap();

    // 2. Query /api/v1/auth/session using the session_id as Bearer token
    let req2 = Request::builder()
        .uri("/api/v1/auth/session")
        .method("GET")
        .header(header::AUTHORIZATION, format!("Bearer {}", session_id))
        .body(Body::empty())
        .unwrap();

    let res2 = app.clone().oneshot(req2).await.unwrap();
    assert_eq!(res2.status(), StatusCode::OK);
    let bytes2 = axum::body::to_bytes(res2.into_body(), 1024 * 1024).await.unwrap();
    let json2: Value = serde_json::from_slice(&bytes2).unwrap();
    assert_eq!(json2["authenticated"], true);
    assert_eq!(json2["user"]["name"], "Guest Workspace");

    // 3. Query /api/v1/auth/session using the Cookie header
    let req3 = Request::builder()
        .uri("/api/v1/auth/session")
        .method("GET")
        .header(header::COOKIE, format!("pressmark_session={}", session_id))
        .body(Body::empty())
        .unwrap();

    let res3 = app.clone().oneshot(req3).await.unwrap();
    assert_eq!(res3.status(), StatusCode::OK);
    let bytes3 = axum::body::to_bytes(res3.into_body(), 1024 * 1024).await.unwrap();
    let json3: Value = serde_json::from_slice(&bytes3).unwrap();
    assert_eq!(json3["authenticated"], true);
}

#[tokio::test]
async fn test_universal_auth_email_and_api_key_flows() {
    let (app, storage) = setup_test_app_with_storage();

    // 1. Unentitled Email Login defaults cleanly to Free tier
    let email_payload = serde_json::json!({
        "email": "sarah.architect@studio.design",
        "name": "Sarah Architect"
    });

    let req = Request::builder()
        .uri("/api/v1/auth/email/login")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(email_payload.to_string()))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let body_bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let json: Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(json["authenticated"], true);
    assert_eq!(json["user"]["email"], "sarah.architect@studio.design");
    assert_eq!(json["user"]["name"], "Sarah Architect");
    assert_eq!(json["user"]["plan"], "free");
    assert_eq!(json["user"]["watermark_free"], false);

    let email_session_id = json["session_id"].as_str().unwrap().to_string();

    // 1b. Entitled Email Login unlocks Solo Pro tier from storage
    storage
        .record_customer_entitlement("pro@studio.design", "solo_pro", Some("cs_test_1"), 1500)
        .unwrap();
    let req_pro = Request::builder()
        .uri("/api/v1/auth/email/login")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::json!({ "email": "pro@studio.design", "name": "Pro Owner" }).to_string(),
        ))
        .unwrap();
    let res_pro = app.clone().oneshot(req_pro).await.unwrap();
    assert_eq!(res_pro.status(), StatusCode::OK);
    let pro_bytes = axum::body::to_bytes(res_pro.into_body(), 1024 * 1024).await.unwrap();
    let pro_json: Value = serde_json::from_slice(&pro_bytes).unwrap();
    assert_eq!(pro_json["authenticated"], true);
    assert_eq!(pro_json["user"]["plan"], "solo_pro");
    assert_eq!(pro_json["user"]["watermark_free"], true);

    // 2. Unregistered API Key is rejected with 401 Unauthorized
    let key_payload = serde_json::json!({
        "api_key": "prsm_live_9a8f7e6d5c4b3a21"
    });
    let req_unreg_key = Request::builder()
        .uri("/api/v1/auth/api-key")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(key_payload.to_string()))
        .unwrap();
    let res_unreg_key = app.clone().oneshot(req_unreg_key).await.unwrap();
    assert_eq!(res_unreg_key.status(), StatusCode::UNAUTHORIZED);

    // 2b. Registered Developer API Key succeeds with Developer plan
    storage
        .create_api_key("prsm_live_9a8f7e6d5c4b3a21", "dev@studio.design", "Studio Key", "developer")
        .unwrap();

    let req_key = Request::builder()
        .uri("/api/v1/auth/api-key")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(key_payload.to_string()))
        .unwrap();

    let res_key = app.clone().oneshot(req_key).await.unwrap();
    assert_eq!(res_key.status(), StatusCode::OK);

    let key_bytes = axum::body::to_bytes(res_key.into_body(), 1024 * 1024).await.unwrap();
    let key_json: Value = serde_json::from_slice(&key_bytes).unwrap();
    assert_eq!(key_json["authenticated"], true);
    assert_eq!(key_json["user"]["provider"], "api_key");
    assert_eq!(key_json["user"]["plan"], "developer");
    assert_eq!(key_json["user"]["watermark_free"], true);

    // 3. Logout
    let req_logout = Request::builder()
        .uri("/api/v1/auth/logout")
        .method("POST")
        .header(header::AUTHORIZATION, format!("Bearer {}", email_session_id))
        .body(Body::empty())
        .unwrap();

    let res_logout = app.clone().oneshot(req_logout).await.unwrap();
    assert_eq!(res_logout.status(), StatusCode::OK);

    // Verify session is now invalidated
    let req_check = Request::builder()
        .uri("/api/v1/auth/session")
        .method("GET")
        .header(header::AUTHORIZATION, format!("Bearer {}", email_session_id))
        .body(Body::empty())
        .unwrap();

    let res_check = app.clone().oneshot(req_check).await.unwrap();
    let check_bytes = axum::body::to_bytes(res_check.into_body(), 1024 * 1024).await.unwrap();
    let check_json: Value = serde_json::from_slice(&check_bytes).unwrap();
    assert_eq!(check_json["authenticated"], false);
}

#[tokio::test]
async fn test_plans_redirect_and_crawler_manifests() {
    let app = setup_test_app();

    // 1. GET /plans -> 308 to /pricing
    let req_plans = Request::builder()
        .uri("/plans")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res_plans = app.clone().oneshot(req_plans).await.unwrap();
    assert_eq!(res_plans.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        res_plans
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/pricing"
    );

    // 2. GET /plans/ -> 308 to /pricing
    let req_plans_slash = Request::builder()
        .uri("/plans/")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res_plans_slash = app.clone().oneshot(req_plans_slash).await.unwrap();
    assert_eq!(res_plans_slash.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        res_plans_slash
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/pricing"
    );

    // 3. GET /ai.txt -> 308 to /llms.txt
    let req_ai = Request::builder()
        .uri("/ai.txt")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res_ai = app.clone().oneshot(req_ai).await.unwrap();
    assert_eq!(res_ai.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        res_ai
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/llms.txt"
    );

    // 4. GET /humans.txt -> 200 OK
    let req_humans = Request::builder()
        .uri("/humans.txt")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res_humans = app.clone().oneshot(req_humans).await.unwrap();
    assert_eq!(res_humans.status(), StatusCode::OK);
    let humans_bytes = axum::body::to_bytes(res_humans.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let humans_str = String::from_utf8_lossy(&humans_bytes);
    assert!(humans_str.contains("Daniel Hallman"));
    assert!(humans_str.contains("Pressmark"));

    // 5. GET /.well-known/tdmrep.json -> 200 OK
    let req_tdm = Request::builder()
        .uri("/.well-known/tdmrep.json")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res_tdm = app.clone().oneshot(req_tdm).await.unwrap();
    assert_eq!(res_tdm.status(), StatusCode::OK);
    let tdm_bytes = axum::body::to_bytes(res_tdm.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let tdm_json: Value = serde_json::from_slice(&tdm_bytes).unwrap();
    assert_eq!(tdm_json["tdm-reservation"], 1);
    assert_eq!(tdm_json["policy"], "https://pressmark.dev/terms");
}

#[tokio::test]
async fn test_trailing_punctuation_and_mcp_tools_discovery() {
    let app = setup_test_app();

    // 1. GET /mcp/tools.json -> 200 OK
    let req = Request::builder()
        .uri("/mcp/tools.json")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(json["tools"].is_array());

    // 2. GET /privacy. -> 308 to /privacy
    let req = Request::builder()
        .uri("/privacy.")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get(header::LOCATION).unwrap().to_str().unwrap(), "/privacy");

    // 3. GET /terms. -> 308 to /terms
    let req = Request::builder()
        .uri("/terms.")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get(header::LOCATION).unwrap().to_str().unwrap(), "/terms");

    // 4. GET /docs%22 -> 308 to /docs
    let req = Request::builder()
        .uri("/docs%22")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get(header::LOCATION).unwrap().to_str().unwrap(), "/docs");

    // 5. GET /mcp: -> 308 to /mcp
    let req = Request::builder()
        .uri("/mcp:")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get(header::LOCATION).unwrap().to_str().unwrap(), "/mcp");

    // 6. GET /imprint & /impressum -> 308 to /terms
    let req = Request::builder()
        .uri("/imprint")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get(header::LOCATION).unwrap().to_str().unwrap(), "/terms");

    let req = Request::builder()
        .uri("/impressum")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get(header::LOCATION).unwrap().to_str().unwrap(), "/terms");
}

#[tokio::test]
async fn test_agent_discovery_and_a2a_routes() {
    let app = setup_test_app();

    // 1. GET /agents.txt -> 308 to /llms.txt
    let req = Request::builder()
        .uri("/agents.txt")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        res.headers().get(header::LOCATION).unwrap().to_str().unwrap(),
        "/llms.txt"
    );

    // 2. GET /mcp/.well-known/mcp -> 200 OK server card
    let req = Request::builder()
        .uri("/mcp/.well-known/mcp")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(json["supportedProtocols"].is_array());
    assert_eq!(json["name"], "io.github.mooshee/pressmark");

    // 3. GET /mcp/.well-known/mcp.json -> 200 OK server card
    let req = Request::builder()
        .uri("/mcp/.well-known/mcp.json")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 4. POST /api/a2a -> 200 OK A2A greeting
    let req = Request::builder()
        .uri("/api/a2a")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"message":"hello"}"#))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["agent"], "io.github.mooshee/pressmark");

    // 5. POST /a2a/v1 -> 200 OK A2A greeting
    let req = Request::builder()
        .uri("/a2a/v1")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"message":"hello"}"#))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 6. POST /a2a/jsonrpc -> 200 OK A2A greeting
    let req = Request::builder()
        .uri("/a2a/jsonrpc")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"message":"hello"}"#))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 7. GET /api/a2a -> 200 OK Agent card
    let req = Request::builder()
        .uri("/api/a2a")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["id"], "io.github.mooshee/pressmark");
    assert_eq!(json["name"], "Pressmark");

    // 8. GET /.well-known/mcp -> 200 OK MCP server card
    let req = Request::builder()
        .uri("/.well-known/mcp")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["name"], "io.github.mooshee/pressmark");

    // 9. GET /.well-known/mcp-server-card -> 200 OK
    let req = Request::builder()
        .uri("/.well-known/mcp-server-card")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 10. GET /.well-known/mcp/server-cards.json -> 200 OK array of cards
    let req = Request::builder()
        .uri("/.well-known/mcp/server-cards.json")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(json.is_array());
    assert_eq!(json[0]["name"], "io.github.mooshee/pressmark");

    // 11. GET /.well-known/toolvet-verify.txt -> 200 OK text/plain
    let req = Request::builder()
        .uri("/.well-known/toolvet-verify.txt")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(text.contains("server: Pressmark"));
    assert!(text.contains("maintainer: Daniel Hallman"));

    // 12. GET /api/v1/feedback -> 308 Permanent Redirect to /feedback
    let req = Request::builder()
        .uri("/api/v1/feedback")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get("location").unwrap(), "/feedback");

    // 13. GET /feedback/ -> 308 Permanent Redirect to /feedback
    let req = Request::builder()
        .uri("/feedback/")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get("location").unwrap(), "/feedback");

    // 14. GET /.well-known/sd-card/mcp -> 200 OK server card
    let req = Request::builder()
        .uri("/.well-known/sd-card/mcp")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 15. GET /.well-known/http-message-signatures-directory -> 200 OK JSON
    let req = Request::builder()
        .uri("/.well-known/http-message-signatures-directory")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 16. GET /SKILL.md -> 200 OK markdown with Daniel Hallman attribution
    let req = Request::builder()
        .uri("/SKILL.md")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(text.contains("name: pressmark"));
    assert!(text.contains("Daniel Hallman"));

    // 17. GET /auth.md -> 200 OK markdown with authentication specs
    let req = Request::builder()
        .uri("/auth.md")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(text.contains("Pressmark Authentication & Authorization"));

    // 18. GET /join and /signup -> 308 Permanent Redirect to /#pricing
    let req = Request::builder()
        .uri("/join")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get("location").unwrap(), "/#pricing");

    let req = Request::builder()
        .uri("/signup")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get("location").unwrap(), "/#pricing");

    // 19. GET /llms-full.txt -> 200 OK with seven tools documented
    let req = Request::builder()
        .uri("/llms-full.txt")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(text.contains("## MCP Tools (7 Tools)"));
    assert!(text.contains("submit_feedback"));
    assert!(text.contains("get_feedback_status"));
    // 20. GET /privacy-policy, /legal/privacy, /subprocessors, etc. -> 308 Permanent Redirect to /privacy
    for uri in [
        "/privacy-policy",
        "/privacy-policy/",
        "/legal/privacy",
        "/legal/privacy/",
        "/subprocessors",
        "/subprocessors/",
        "/legal/subprocessors",
        "/legal/subprocessors/",
        "/security/subprocessors",
        "/trust/subprocessors",
    ] {
        let req = Request::builder().uri(uri).method("GET").body(Body::empty()).unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT, "Route failed: {}", uri);
        assert_eq!(res.headers().get("location").unwrap(), "/privacy");
    }

    // 21. GET /terms-of-service, /legal/terms, /tos -> 308 Permanent Redirect to /terms
    for uri in [
        "/terms-of-service",
        "/terms-of-service/",
        "/legal/terms",
        "/legal/terms/",
        "/tos",
        "/tos/",
    ] {
        let req = Request::builder().uri(uri).method("GET").body(Body::empty()).unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT, "Route failed: {}", uri);
        assert_eq!(res.headers().get("location").unwrap(), "/terms");
    }

    // 22. GET /elements, /concepts, /concepts/:slug -> redirects
    for uri in ["/elements", "/elements/", "/concepts", "/concepts/"] {
        let req = Request::builder().uri(uri).method("GET").body(Body::empty()).unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT, "Route failed: {}", uri);
        assert_eq!(res.headers().get("location").unwrap(), "/templates");
    }

    let req = Request::builder()
        .uri("/concepts/residential-lease-agreement-state-statutory-addenda")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get("location").unwrap(), "/templates/residential-lease");

    let req = Request::builder()
        .uri("/concepts/roofing-storm-damage-insurance-supplement-xactimate")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get("location").unwrap(), "/templates");

    // 23. GET /llm.txt, /developer-ai.txt, /faq-ai.txt, /robots-ai.txt, /brand.txt, /ai.json
    for uri in ["/llm.txt", "/developer-ai.txt", "/faq-ai.txt", "/brand.txt"] {
        let req = Request::builder().uri(uri).method("GET").body(Body::empty()).unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT, "Route failed: {}", uri);
        assert_eq!(res.headers().get("location").unwrap(), "/llms.txt");
    }
    let req = Request::builder().uri("/robots-ai.txt").method("GET").body(Body::empty()).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get("location").unwrap(), "/robots.txt");

    let req = Request::builder().uri("/ai.json").method("GET").body(Body::empty()).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get("location").unwrap(), "/.well-known/agent.json");

    let req = Request::builder().uri("/api/v1/mcp/agent.json").method("GET").body(Body::empty()).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 24. GET /team and /our-team company redirects
    for uri in ["/team", "/our-team"] {
        let req = Request::builder().uri(uri).method("GET").body(Body::empty()).unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT, "Route failed: {}", uri);
        assert_eq!(res.headers().get("location").unwrap(), "/");
    }

    // 25. GET and POST /mcp/jsonrpc and /api/v1/mcp/jsonrpc
    for uri in ["/mcp/jsonrpc", "/api/v1/mcp/jsonrpc", "/jsonrpc"] {
        let req = Request::builder().uri(uri).method("GET").body(Body::empty()).unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK, "GET failed for {}", uri);

        let ping_body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "ping"
        });
        let req = Request::builder()
            .uri(uri)
            .method("POST")
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_vec(&ping_body).unwrap()))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK, "POST failed for {}", uri);
    }

    // 26. POST /mcp/v1/message:send
    let msg_body = serde_json::json!({
        "message": {
            "role": "user",
            "parts": [{"text": "Hello"}]
        }
    });
    let req = Request::builder()
        .uri("/mcp/v1/message:send")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&msg_body).unwrap()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 27. GET /.well-known/traffic-advice
    let req = Request::builder()
        .uri("/.well-known/traffic-advice")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers().get("content-type").unwrap(),
        "application/trafficadvice+json; charset=utf-8"
    );

    // 28. Contact redirects (/contact-us, /contacts, /customer-support)
    for uri in ["/contact-us", "/contacts", "/customer-support"] {
        let req = Request::builder()
            .uri(uri)
            .method("GET")
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(res.headers().get("location").unwrap(), "/feedback");
    }

    // 29. Auth & Login redirects (/login, /signin, /sign-in, /auth)
    for uri in ["/login", "/signin", "/sign-in"] {
        let req = Request::builder()
            .uri(uri)
            .method("GET")
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(res.headers().get("location").unwrap(), "/");
    }
    let req = Request::builder()
        .uri("/auth")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers().get("location").unwrap(), "/auth.md");

    // 30. Health & Version aliases
    for uri in ["/api/v1/health", "/api/health", "/api/v1/version", "/version"] {
        let req = Request::builder()
            .uri(uri)
            .method("GET")
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
    }
}

#[tokio::test]
async fn test_expanded_bot_and_probe_marker_classification() {
    use pressmark::storage::Storage;

    assert!(Storage::is_crawler_bot_ua("AverPerimeterInspector/1.0 (+https://aver.dev/aver; literal public-path audit)"));

    // Check newly added bot markers
    assert!(Storage::is_crawler_bot_ua("AgentDrivesAgent/1.0 (+https://agent.agentdrives.com/bot)"));
    assert!(Storage::is_crawler_bot_ua("AgentTrustBot/1.0 (+https://agenttru.st/crawler)"));
    assert!(Storage::is_crawler_bot_ua("contextgate-reprobe/1.0 (+https://contextgate.ai)"));
    assert!(Storage::is_crawler_bot_ua("mcprating-verifier/1.1.0 (+https://mcprating.io/methodology)"));
    assert!(Storage::is_crawler_bot_ua("AgentScout-Tasker/1.0 (research test; read-only questions)"));
    assert!(Storage::is_crawler_bot_ua("MCPHereBot/1.0 (+https://github.com/MoizAhmedd/mcp-here)"));
    assert!(Storage::is_crawler_bot_ua("ToolVetProbe/1.0 (+https://toolvet.app/methodology)"));
    assert!(Storage::is_crawler_bot_ua("AgentDirectoryBot/0.1"));
    assert!(Storage::is_crawler_bot_ua("pick.tools-probe/0.0.1 (+https://pick.tools)"));
    assert!(Storage::is_crawler_bot_ua("truespar-mcp-registry/0.1 (+https://registry.truespar.com)"));
    assert!(Storage::is_crawler_bot_ua("polly-catalog-verify/1.0"));
    assert!(Storage::is_crawler_bot_ua("mcp-registry-call-probe/0.1"));
    assert!(Storage::is_crawler_bot_ua("mcp-discovery-probe/0.1"));
    assert!(Storage::is_crawler_bot_ua("mcp-auth-posture-survey/0.2"));
    assert!(Storage::is_crawler_bot_ua("Mozilla/5.0 (ragmap-probe)"));
    assert!(Storage::is_crawler_bot_ua("OffplatformDiscovery/0.1 (+https://offplatformhub.com)"));
    assert!(Storage::is_crawler_bot_ua("mcp-dualstack-research/1.0"));
    assert!(Storage::is_crawler_bot_ua("Mozilla/5.0 (compatible; search.sitv.app-indexer/1.0)"));
    assert!(Storage::is_crawler_bot_ua("Acrux/1.0"));
    assert!(Storage::is_crawler_bot_ua("MoCoPo/1.0"));
    assert!(Storage::is_crawler_bot_ua("PopNx-MCP/0.2 (+https://mcp.popnx.com)"));
    assert!(Storage::is_crawler_bot_ua("TothLabs-Public-MCP-Research/1.0"));
    assert!(Storage::is_crawler_bot_ua("alalanet-prober/1.0 (+https://alalanet.com/prober)"));
    assert!(Storage::is_crawler_bot_ua("apex-catalog-check"));
    assert!(Storage::is_crawler_bot_ua("lookupd-probe/0.1.0 (+https://lookupd.com/bots)"));
    assert!(Storage::is_crawler_bot_ua("ExepalMcpAudit/1.0 (+https://exepal.com/tools/mcp-audit)"));
    assert!(Storage::is_crawler_bot_ua("MegaOne-MCP-HealthCheck/1.0 (+https://megaoneai.com/mcp-directory/)"));
    assert!(Storage::is_crawler_bot_ua("Mozilla/5.0 (compatible; StealthStackCrawler/0.1; did:web:stealthstack.ai)"));
    assert!(Storage::is_crawler_bot_ua("MCPYP-Incremental/1.0 (+https://mcpyp.com)"));
    assert!(Storage::is_crawler_bot_ua("bots.st-checker/1.0 (+https://bots.st/checks)"));
    assert!(Storage::is_crawler_bot_ua("StroodleProbe/1.0 (+https://stroodle.ai)"));
    assert!(Storage::is_crawler_bot_ua("inferrex-mcp-probe/1 (+https://inferrex.com/mcp-probe)"));
    assert!(Storage::is_crawler_bot_ua("scry-research/0.2"));
    assert!(Storage::is_crawler_bot_ua("MCPMeasurement/0.1 (+mailto:xuzuyao@mail.nankai.edu.cn)"));
    assert!(Storage::is_crawler_bot_ua("Mozilla/5.0 (lead-research)"));
    assert!(Storage::is_crawler_bot_ua("Mozilla/5.0 (research-mcp-probe)"));
    assert!(Storage::is_crawler_bot_ua("Mozilla/5.0 compatible; FastSourceScanner/1.0"));
    assert!(Storage::is_crawler_bot_ua("Mozilla/5.0 (compatible; SERankingBacklinksBot/1.0; +https://seranking.com/backlinks-crawler)"));
    assert!(Storage::is_crawler_bot_ua("ProtocolProbe/1.0 (+https://protocolprobe.com; hello@protocolprobe.com)"));
    assert!(Storage::is_crawler_bot_ua("Chrome Privacy Preserving Prefetch Proxy"));

    // Check newly added internal probe marker
    assert!(Storage::is_internal_probe_ua("Pressmark-Disclosure-QA/1.0"));
}

#[tokio::test]
async fn test_canonical_www_redirect_and_unconfigured_chatgpt_login_fallback() {
    let app = setup_test_app();

    // 1. www.pressmark.dev redirects 301 permanently to apex with path & query preserved
    for host_header in ["www.pressmark.dev", "WWW.PRESSMARK.DEV:443"] {
        let req = Request::builder()
            .uri("/pricing?plan=solo")
            .method("GET")
            .header(header::HOST, host_header)
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::MOVED_PERMANENTLY);
        assert_eq!(
            res.headers().get(header::LOCATION).unwrap(),
            "https://pressmark.dev/pricing?plan=solo"
        );
    }

    // 2. Canonical apex host serves normally without redirecting
    let apex_req = Request::builder()
        .uri("/pricing?plan=solo")
        .method("GET")
        .header(header::HOST, "pressmark.dev")
        .body(Body::empty())
        .unwrap();
    let apex_res = app.clone().oneshot(apex_req).await.unwrap();
    assert_eq!(apex_res.status(), StatusCode::OK);

    // 3. Without a provisioned OpenAI client ID, ChatGPT login redirects locally (303) instead of 400 at OpenAI
    for uri in [
        "/api/v1/auth/chatgpt/login",
        "/api/v1/auth/chatgpt/login?return_to=https://evil.example/phish",
    ] {
        let req = Request::builder()
            .uri(uri)
            .method("GET")
            .header(header::HOST, "pressmark.dev")
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::SEE_OTHER);
        assert_eq!(res.headers().get(header::LOCATION).unwrap(), "/docs");
        assert!(res.headers().get(header::SET_COOKIE).is_none());
    }

    // 4. Safe internal return_to is preserved without minting a session cookie
    let safe_req = Request::builder()
        .uri("/api/v1/auth/chatgpt/login?return_to=/pricing")
        .method("GET")
        .header(header::HOST, "pressmark.dev")
        .body(Body::empty())
        .unwrap();
    let safe_res = app.clone().oneshot(safe_req).await.unwrap();
    assert_eq!(safe_res.status(), StatusCode::SEE_OTHER);
    assert_eq!(safe_res.headers().get(header::LOCATION).unwrap(), "/pricing");
    assert!(safe_res.headers().get(header::SET_COOKIE).is_none());

    // 5. POST /mcp on www.pressmark.dev passes through directly without 301 redirect so JSON-RPC POST bodies are preserved
    let www_mcp_post = Request::builder()
        .uri("/mcp")
        .method("POST")
        .header(header::HOST, "www.pressmark.dev")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "ping"
            })
            .to_string(),
        ))
        .unwrap();
    let www_mcp_res = app.clone().oneshot(www_mcp_post).await.unwrap();
    assert_eq!(www_mcp_res.status(), StatusCode::OK);

    // 6. Empty JSON POST (Content-Length: 0, Content-Type: application/json) on / and /mcp returns 200 discovery metadata
    for uri in ["/", "/mcp"] {
        let empty_json_post = Request::builder()
            .uri(uri)
            .method("POST")
            .header(header::HOST, "pressmark.dev")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::CONTENT_LENGTH, "0")
            .body(Body::empty())
            .unwrap();
        let empty_res = app.clone().oneshot(empty_json_post).await.unwrap();
        assert_eq!(empty_res.status(), StatusCode::OK);
    }

    // 7. HTML /sitemap serves 200, /sitemap/ redirects 308 to /sitemap, and XML sitemap aliases redirect 308 to /sitemap.xml
    let html_sm_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/sitemap")
                .method("GET")
                .header(header::HOST, "pressmark.dev")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(html_sm_res.status(), StatusCode::OK);
    let html_sm_body = String::from_utf8(
        axum::body::to_bytes(html_sm_res.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(html_sm_body.contains("<h1>Pressmark HTML Sitemap</h1>"));
    assert!(html_sm_body.contains("/guides/security-deposit-return-letter"));
    assert!(html_sm_body.contains("/templates/alabama-residential-lease"));

    let sm_slash_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/sitemap/")
                .method("GET")
                .header(header::HOST, "pressmark.dev")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sm_slash_res.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(sm_slash_res.headers().get(header::LOCATION).unwrap(), "/sitemap");

    for alias in ["/site-map", "/site-map/", "/sitemap_index.xml", "/sitemap-index.xml"] {
        let alias_req = Request::builder()
            .uri(alias)
            .method("GET")
            .header(header::HOST, "pressmark.dev")
            .body(Body::empty())
            .unwrap();
        let alias_res = app.clone().oneshot(alias_req).await.unwrap();
        assert_eq!(alias_res.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(alias_res.headers().get(header::LOCATION).unwrap(), "/sitemap.xml");
    }

    // 7b. Guides hub, individual guides, and embedded media assets return 200 OK
    for uri in [
        "/guides",
        "/guides/security-deposit-return-letter",
        "/guides/triple-net-nnn-lease-guide",
        "/guides/non-disclosure-agreement-template",
        "/guides/pdf-invoice-api-and-mcp-guide",
        "/assets/pressmark-og-1200x630.png",
        "/assets/pressmark-walkthrough.mp4",
        "/assets/pressmark-walkthrough.vtt",
    ] {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .method("GET")
                    .header(header::HOST, "pressmark.dev")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK, "expected 200 for {uri}");
    }

    // 8. Newly discovered MCP directory crawlers and scanners classify as crawler_bot
    for ua in [
        "NestDaddy-MCP-Directory/1.0 (+https://nestdaddy.com/mcp/servers)",
        "KitScout-LiveCheck/0.1 (+https://kitscout.dev; MCP registry health check)",
        "OxyServices/1.0 (+https://oxy.so)",
        "clawex (clawex.chat@gmail.com)",
        "KeelMCPAuthSurvey/1.0 (+read-only auth discovery survey; no credentials)",
        "Deno/2.1.4 (variant; SupabaseEdgeRuntime/1.77.8; ref=virupvwhtkpkjsiskckg)",
        "Mozilla/5.0 (Linux; Android 6.0.1) Chrome/154.0 Mobile Safari/537.36 (compatible; Google-InspectionTool/1.0)",
    ] {
        assert!(Storage::is_crawler_bot_ua(ua), "expected crawler_bot for {ua}");
    }
}
