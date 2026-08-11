use std::{
    collections::{BTreeMap, VecDeque},
    str::FromStr as _,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use base64::Engine as _;
use kugou_api::{
    CaptchaSentRequest, Client, ClientConfig, EndpointId, Error, LoginCellphoneRequest,
    LyricRequest, Method, Platform, PreparedRequest, SearchRequest, Session, Transport,
    TransportResponse,
    protocol::{
        clock::FixedClock,
        crypto::{login_aes_encrypt, playlist_aes_encrypt},
        device::FixedRandom,
    },
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Fixture {
    clock_seconds: u64,
    session: Session,
    standard: EndpointFixtures,
    lite: EndpointFixtures,
}

#[derive(Deserialize)]
struct EndpointFixtures {
    server_now: RequestFixture,
    search: RequestFixture,
    login_qr_key: RequestFixture,
    login_qr_check: RequestFixture,
    user_vip_detail: RequestFixture,
    user_playlist: RequestFixture,
    lyric: RequestFixture,
}

#[derive(Deserialize)]
struct RequestFixture {
    method: String,
    url: String,
    body_utf8: String,
    headers: BTreeMap<String, String>,
}

#[derive(Default)]
struct MockTransport {
    requests: Mutex<Vec<PreparedRequest>>,
    responses: Mutex<VecDeque<Result<TransportResponse, Error>>>,
}

impl MockTransport {
    fn with_responses(responses: Vec<TransportResponse>) -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into_iter().map(Ok).collect()),
        }
    }

    fn take_requests(&self) -> Vec<PreparedRequest> {
        std::mem::take(&mut *self.requests.lock().unwrap())
    }
}

#[async_trait]
impl Transport for MockTransport {
    async fn execute(&self, request: PreparedRequest) -> Result<TransportResponse, Error> {
        self.requests.lock().unwrap().push(request);
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Ok(json_response(&json!({}))))
    }
}

fn fixture() -> Fixture {
    serde_json::from_str(include_str!("../../../tests/fixtures/requests.json")).unwrap()
}

fn json_response(body: &Value) -> TransportResponse {
    TransportResponse {
        status: 200,
        body: serde_json::to_vec(&body).unwrap(),
        ..TransportResponse::default()
    }
}

fn client(platform: Platform, fixture: &Fixture, transport: Arc<MockTransport>) -> Client {
    Client::with_transport_and_clock(
        ClientConfig {
            platform,
            ..ClientConfig::default()
        },
        fixture.session.clone(),
        transport,
        Arc::new(FixedClock::from_millis(fixture.clock_seconds * 1_000)),
    )
}

#[tokio::test]
async fn prepared_requests_match_javascript_for_both_platforms() {
    let fixture = fixture();
    assert_platform_requests(Platform::Standard, &fixture, &fixture.standard).await;
    assert_platform_requests(Platform::Lite, &fixture, &fixture.lite).await;
}

async fn assert_platform_requests(
    platform: Platform,
    fixture: &Fixture,
    expected: &EndpointFixtures,
) {
    let transport = Arc::new(MockTransport::default());
    let client = client(platform, fixture, Arc::clone(&transport));

    client.server_now().await.unwrap();
    client
        .call_raw(
            EndpointId::Search,
            json!({
                "keywords": "海阔 天空",
                "page": 2,
                "pagesize": 20,
                "type": "song"
            }),
        )
        .await
        .unwrap();
    client.login_qr_key().await.unwrap();
    client
        .login_qr_check(kugou_api::LoginQrCheckRequest::new("fixture-qr-key"))
        .await
        .unwrap();
    client.user_vip_detail().await.unwrap();
    client
        .user_playlist(kugou_api::UserPlaylistRequest {
            page: 2,
            page_size: 20,
        })
        .await
        .unwrap();
    client
        .call_raw(
            EndpointId::Lyric,
            json!({
                "id": "fixture-id",
                "accesskey": "fixture-access-key",
                "client": "android",
                "fmt": "krc",
                "decode": false
            }),
        )
        .await
        .unwrap();

    let requests = transport.take_requests();
    assert_request(&requests[0], &expected.server_now);
    assert_request(&requests[1], &expected.search);
    assert_request(&requests[2], &expected.login_qr_key);
    assert_request(&requests[3], &expected.login_qr_check);
    assert_request(&requests[4], &expected.user_vip_detail);
    assert_request(&requests[5], &expected.user_playlist);
    assert_request(&requests[6], &expected.lyric);
}

fn assert_request(actual: &PreparedRequest, expected: &RequestFixture) {
    assert_eq!(
        actual.method,
        if expected.method == "GET" {
            Method::Get
        } else {
            Method::Post
        }
    );
    assert_eq!(actual.url, expected.url);
    assert_eq!(actual.body, expected.body_utf8.as_bytes());
    for (name, value) in &expected.headers {
        assert_eq!(actual.headers.get(name), Some(value), "header {name}");
    }
}

#[tokio::test]
async fn request_helpers_decode_lyrics_and_merge_session_cookies() {
    let fixture = fixture();
    let protocol: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/protocol.json")).unwrap();
    let encoded_krc = protocol["krc"]["encoded_base64"].as_str().unwrap();
    let expected_lyrics = protocol["krc"]["decoded_utf8"].as_str().unwrap();
    let transport = Arc::new(MockTransport::with_responses(vec![
        TransportResponse {
            status: 200,
            body: br#"{"status":1,"data":{"total":1}}"#.to_vec(),
            set_cookies: vec!["token=updated-token; Path=/; HttpOnly".into()],
            request_id: Some("request-1".into()),
            ..TransportResponse::default()
        },
        json_response(&json!({
            "status": 1,
            "contenttype": 0,
            "content": encoded_krc
        })),
    ]));
    let client = client(Platform::Standard, &fixture, transport);

    let search = client.search(SearchRequest::new("测试")).await.unwrap();
    assert_eq!(search.request_id.as_deref(), Some("request-1"));
    assert_eq!(
        client.session_snapshot().token.as_deref(),
        Some("updated-token")
    );

    let lyric = client
        .lyric(LyricRequest::new("fixture-id", "fixture-access-key"))
        .await
        .unwrap();
    assert_eq!(lyric.body["decodeContent"].as_str(), Some(expected_lyrics));
}

#[tokio::test]
async fn qr_login_merges_authorized_token_and_user_id_into_session() {
    let fixture = fixture();
    let transport = Arc::new(MockTransport::with_responses(vec![
        json_response(&json!({
            "status": 1,
            "error_code": 0,
            "data": { "status": 1 }
        })),
        json_response(&json!({
            "status": 1,
            "error_code": 0,
            "data": {
                "status": 4,
                "token": "authorized-token",
                "userid": "987654"
            }
        })),
    ]));
    let client = client(Platform::Standard, &fixture, transport);

    client
        .login_qr_check(kugou_api::LoginQrCheckRequest::new("waiting-key"))
        .await
        .unwrap();
    assert_eq!(
        client.session_snapshot().token.as_deref(),
        Some("fixture-token")
    );

    client
        .login_qr_check(kugou_api::LoginQrCheckRequest::new("authorized-key"))
        .await
        .unwrap();
    let session = client.session_snapshot();
    assert_eq!(session.token.as_deref(), Some("authorized-token"));
    assert_eq!(session.user_id, Some(987_654));
}

#[tokio::test]
async fn authenticated_user_endpoints_reject_anonymous_sessions_locally() {
    let mut fixture = fixture();
    fixture.session.token = None;
    fixture.session.user_id = None;
    let transport = Arc::new(MockTransport::default());
    let client = client(Platform::Standard, &fixture, Arc::clone(&transport));

    assert!(matches!(
        client.user_vip_detail().await,
        Err(Error::InvalidArgument { field, .. }) if field == "session.token"
    ));
    assert!(matches!(
        client
            .user_playlist(kugou_api::UserPlaylistRequest::default())
            .await,
        Err(Error::InvalidArgument { field, .. }) if field == "session.token"
    ));
    assert!(matches!(
        client.login_token().await,
        Err(Error::InvalidArgument { field, .. }) if field == "session.token"
    ));
    assert!(matches!(
        client.login_device().await,
        Err(Error::InvalidArgument { field, .. }) if field == "session.token"
    ));
    assert!(matches!(
        client.user_detail().await,
        Err(Error::InvalidArgument { field, .. }) if field == "session.token"
    ));
    assert!(transport.take_requests().is_empty());
}

#[tokio::test]
async fn authentication_batch_encrypts_requests_and_updates_session() {
    let fixture = fixture();
    let temporary_key = "1111111111111111";
    let phone_secrets = login_aes_encrypt(
        br#"{"token":"phone-token","userid":314,"vip_token":"vip"}"#,
        temporary_key,
    )
    .unwrap();
    let refresh_secrets = login_aes_encrypt(
        br#"{"token":"refreshed-token","userid":314,"t1":"next-t1"}"#,
        temporary_key,
    )
    .unwrap();
    let registered = playlist_aes_encrypt(
        br#"{"status":1,"data":{"dfid":"registered-dfid"}}"#,
        "111111",
    )
    .unwrap();
    let transport = Arc::new(MockTransport::with_responses(vec![
        json_response(&json!({ "status": 1 })),
        json_response(&json!({
            "status": 1,
            "data": { "secu_params": phone_secrets, "t1": "phone-t1" }
        })),
        json_response(&json!({
            "status": 1,
            "data": { "secu_params": refresh_secrets }
        })),
        json_response(&json!({ "status": 1, "data": [] })),
        json_response(&json!({ "status": 1, "data": { "nickname": "fixture" } })),
        TransportResponse {
            status: 200,
            body: base64::engine::general_purpose::STANDARD
                .decode(registered)
                .unwrap(),
            ..TransportResponse::default()
        },
    ]));
    let client = Client::with_transport_clock_and_random(
        ClientConfig::default(),
        fixture.session,
        Arc::clone(&transport) as Arc<dyn Transport>,
        Arc::new(FixedClock::from_millis(1_700_000_000_123)),
        Arc::new(FixedRandom::new(vec![0]).unwrap()),
    );

    client
        .captcha_sent(CaptchaSentRequest::new("13800138000"))
        .await
        .unwrap();
    let phone = client
        .login_cellphone(LoginCellphoneRequest::new("13800138000", "123456"))
        .await
        .unwrap();
    assert_eq!(phone.body["data"]["token"], "phone-token");
    client.login_token().await.unwrap();
    client.login_device().await.unwrap();
    client.user_detail().await.unwrap();
    client
        .register_dev(json!({ "brand": "TestBrand" }))
        .await
        .unwrap();

    let session = client.session_snapshot();
    assert_eq!(session.token.as_deref(), Some("refreshed-token"));
    assert_eq!(session.user_id, Some(314));
    assert_eq!(session.dfid.as_deref(), Some("registered-dfid"));
    assert_eq!(
        session.extra_cookies.get("t1").map(String::as_str),
        Some("next-t1")
    );

    let requests = transport.take_requests();
    assert!(requests[0].url.contains("/v7/send_mobile_code"));
    assert!(requests[1].url.contains("/v7/login_by_verifycode"));
    assert_eq!(
        serde_json::from_slice::<Value>(&requests[1].body).unwrap()["mobile"],
        "13*****0"
    );
    assert!(requests[2].url.contains("/v5/login_by_token"));
    assert!(requests[3].url.contains("/v2/get_dev"));
    assert!(requests[4].url.contains("/v3/get_my_info"));
    assert_eq!(requests[5].body.len() % 4, 0);
    assert!(requests[5].url.contains("/risk/v2/r_register_dev"));
}

#[tokio::test]
async fn maps_upstream_and_verification_failures() {
    let fixture = fixture();
    let transport = Arc::new(MockTransport::with_responses(vec![
        json_response(&json!({ "status": 1, "error_code": 152, "error_msg": "Parameter Error" })),
        TransportResponse {
            status: 200,
            body: br#"{"status":0,"msg":"verify"}"#.to_vec(),
            ssa_code: Some("challenge-code".into()),
            ..TransportResponse::default()
        },
        TransportResponse {
            status: 503,
            body: br#"{"message":"unavailable"}"#.to_vec(),
            ..TransportResponse::default()
        },
    ]));
    let client = client(Platform::Standard, &fixture, transport);

    assert!(matches!(
        client.server_now().await,
        Err(Error::Upstream {
            code: Some(152),
            message,
            ..
        }) if message == "Parameter Error"
    ));
    assert!(matches!(
        client.server_now().await,
        Err(Error::VerificationRequired { ssa_code, .. }) if ssa_code == "challenge-code"
    ));
    assert!(matches!(
        client.server_now().await,
        Err(Error::Upstream {
            code: Some(503),
            ..
        })
    ));
}

#[test]
fn endpoint_registry_rejects_arbitrary_names() {
    assert_eq!(EndpointId::from_str("search").unwrap(), EndpointId::Search);
    assert_eq!(
        EndpointId::from_str("login_qr_key").unwrap(),
        EndpointId::LoginQrKey
    );
    assert_eq!(
        EndpointId::from_str("login_qr_check").unwrap(),
        EndpointId::LoginQrCheck
    );
    assert_eq!(
        EndpointId::from_str("user_vip_detail").unwrap(),
        EndpointId::UserVipDetail
    );
    assert_eq!(
        EndpointId::from_str("user_playlist").unwrap(),
        EndpointId::UserPlaylist
    );
    for endpoint in [
        "register_dev",
        "captcha_sent",
        "login_cellphone",
        "login_token",
        "login_device",
        "user_detail",
    ] {
        assert_eq!(EndpointId::from_str(endpoint).unwrap().as_str(), endpoint);
    }
    assert!(matches!(
        EndpointId::from_str("https://example.com"),
        Err(Error::UnsupportedEndpoint { .. })
    ));
}
