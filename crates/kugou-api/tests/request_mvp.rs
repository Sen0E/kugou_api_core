use std::{
    collections::{BTreeMap, VecDeque},
    str::FromStr as _,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use kugou_api::{
    Client, ClientConfig, EndpointId, Error, LyricRequest, Method, Platform, PreparedRequest,
    SearchRequest, Session, Transport, TransportResponse, protocol::clock::FixedClock,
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
    assert_request(&requests[2], &expected.lyric);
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
async fn typed_facades_decode_lyrics_and_merge_session_cookies() {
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
async fn maps_upstream_and_verification_failures() {
    let fixture = fixture();
    let transport = Arc::new(MockTransport::with_responses(vec![
        json_response(&json!({ "status": 0, "error_code": 123, "msg": "rejected" })),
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
            code: Some(123),
            ..
        })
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
    assert!(matches!(
        EndpointId::from_str("https://example.com"),
        Err(Error::UnsupportedEndpoint { .. })
    ));
}
