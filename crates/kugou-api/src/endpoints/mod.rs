use std::{collections::BTreeMap, str::FromStr};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use url::Url;

use crate::{
    ClientConfig, Error, Platform, Session,
    protocol::{
        clock::Clock,
        crypto::{
            LITE_RSA_PUBLIC_KEY_PEM, STANDARD_RSA_PUBLIC_KEY_PEM, aes_cbc_encrypt_hex,
            login_aes_encrypt, playlist_aes_encrypt, rsa_pkcs1v15_encrypt, rsa_raw_encrypt,
        },
        device::{RandomSource, random_alphanumeric},
        krc, signature,
    },
    transport::{Method, PreparedRequest},
};

const GATEWAY: &str = "https://gateway.kugou.com";
const LOGIN_USER: &str = "https://login-user.kugou.com";
const SOURCE_APP_ID: u32 = 2919;
const DEFAULT_USER_AGENT: &str = "Android15-1070-11083-46-0-DiscoveryDRADProtocol-wifi";

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum EndpointId {
    ServerNow,
    Search,
    Lyric,
    LoginQrKey,
    LoginQrCheck,
    RegisterDev,
    CaptchaSent,
    LoginCellphone,
    LoginToken,
    LoginDevice,
    UserDetail,
    UserVipDetail,
    UserPlaylist,
}

impl EndpointId {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ServerNow => "server_now",
            Self::Search => "search",
            Self::Lyric => "lyric",
            Self::LoginQrKey => "login_qr_key",
            Self::LoginQrCheck => "login_qr_check",
            Self::RegisterDev => "register_dev",
            Self::CaptchaSent => "captcha_sent",
            Self::LoginCellphone => "login_cellphone",
            Self::LoginToken => "login_token",
            Self::LoginDevice => "login_device",
            Self::UserDetail => "user_detail",
            Self::UserVipDetail => "user_vip_detail",
            Self::UserPlaylist => "user_playlist",
        }
    }
}

impl FromStr for EndpointId {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "server_now" => Ok(Self::ServerNow),
            "search" => Ok(Self::Search),
            "lyric" => Ok(Self::Lyric),
            "login_qr_key" => Ok(Self::LoginQrKey),
            "login_qr_check" => Ok(Self::LoginQrCheck),
            "register_dev" => Ok(Self::RegisterDev),
            "captcha_sent" => Ok(Self::CaptchaSent),
            "login_cellphone" => Ok(Self::LoginCellphone),
            "login_token" => Ok(Self::LoginToken),
            "login_device" => Ok(Self::LoginDevice),
            "user_detail" => Ok(Self::UserDetail),
            "user_vip_detail" => Ok(Self::UserVipDetail),
            "user_playlist" => Ok(Self::UserPlaylist),
            _ => Err(Error::UnsupportedEndpoint {
                endpoint: value.to_owned(),
            }),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SearchRequest {
    pub keywords: String,
    pub page: u32,
    pub page_size: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct LoginQrCheckRequest {
    pub key: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct CaptchaSentRequest {
    pub mobile: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct LoginCellphoneRequest {
    pub mobile: String,
    pub code: String,
}

impl CaptchaSentRequest {
    #[must_use]
    pub fn new(mobile: impl Into<String>) -> Self {
        Self {
            mobile: mobile.into(),
        }
    }

    pub(crate) fn into_params(self) -> Value {
        json!({ "mobile": self.mobile })
    }
}

impl LoginCellphoneRequest {
    #[must_use]
    pub fn new(mobile: impl Into<String>, code: impl Into<String>) -> Self {
        Self {
            mobile: mobile.into(),
            code: code.into(),
        }
    }

    pub(crate) fn into_params(self) -> Value {
        json!({ "mobile": self.mobile, "code": self.code })
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct UserPlaylistRequest {
    pub page: u32,
    pub page_size: u32,
}

impl Default for UserPlaylistRequest {
    fn default() -> Self {
        Self {
            page: 1,
            page_size: 30,
        }
    }
}

impl UserPlaylistRequest {
    pub(crate) fn into_params(self) -> Value {
        json!({ "page": self.page, "pagesize": self.page_size })
    }
}

impl LoginQrCheckRequest {
    #[must_use]
    pub fn new(key: impl Into<String>) -> Self {
        Self { key: key.into() }
    }

    pub(crate) fn into_params(self) -> Value {
        json!({ "key": self.key })
    }
}

impl SearchRequest {
    #[must_use]
    pub fn new(keywords: impl Into<String>) -> Self {
        Self {
            keywords: keywords.into(),
            page: 1,
            page_size: 30,
        }
    }

    pub(crate) fn into_params(self) -> Value {
        json!({
            "keywords": self.keywords,
            "page": self.page,
            "pagesize": self.page_size,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LyricFormat {
    #[default]
    Krc,
    Lrc,
}

#[derive(Clone, Debug, Serialize)]
pub struct LyricRequest {
    pub id: String,
    pub access_key: String,
    pub client: String,
    pub format: LyricFormat,
    pub decode: bool,
}

impl LyricRequest {
    #[must_use]
    pub fn new(id: impl Into<String>, access_key: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            access_key: access_key.into(),
            client: "android".into(),
            format: LyricFormat::Krc,
            decode: true,
        }
    }

    pub(crate) fn into_params(self) -> Value {
        json!({
            "id": self.id,
            "accesskey": self.access_key,
            "client": self.client,
            "fmt": self.format,
            "decode": self.decode,
        })
    }
}

pub(crate) struct EndpointRequest {
    pub prepared: PreparedRequest,
    pub decode_lyric: bool,
    pub lyric_format: LyricFormat,
    pub response_transform: ResponseTransform,
}

#[derive(Clone, Debug)]
pub(crate) enum ResponseTransform {
    Json,
    LoginAes { temporary_key: String },
    PlaylistAes { temporary_key: String },
}

pub(crate) fn decode_response(transform: &ResponseTransform, bytes: &[u8]) -> Result<Value, Error> {
    match transform {
        ResponseTransform::Json => serde_json::from_slice(bytes).map_err(|_| Error::Decode),
        ResponseTransform::PlaylistAes { temporary_key } => {
            let plaintext = crate::protocol::crypto::playlist_aes_decrypt(bytes, temporary_key)?;
            serde_json::from_slice(&plaintext).map_err(|_| Error::Decode)
        }
        ResponseTransform::LoginAes { temporary_key } => {
            let mut body: Value = serde_json::from_slice(bytes).map_err(|_| Error::Decode)?;
            let encrypted = body
                .pointer("/data/secu_params")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            if let Some(encrypted) = encrypted {
                let plaintext =
                    crate::protocol::crypto::login_aes_decrypt(&encrypted, temporary_key)?;
                let decrypted: Value = serde_json::from_slice(&plaintext).unwrap_or_else(|_| {
                    Value::String(String::from_utf8_lossy(&plaintext).into_owned())
                });
                if let Some(data) = body.get_mut("data").and_then(Value::as_object_mut) {
                    if let Some(values) = decrypted.as_object() {
                        data.extend(values.clone());
                    } else {
                        data.insert("token".into(), decrypted);
                    }
                }
            }
            Ok(body)
        }
    }
}

pub(crate) fn prepare(
    endpoint: EndpointId,
    raw_params: &Value,
    config: &ClientConfig,
    session: &Session,
    clock: &dyn Clock,
    random: &dyn RandomSource,
) -> Result<EndpointRequest, Error> {
    let params = raw_params
        .as_object()
        .ok_or_else(|| Error::InvalidArgument {
            field: "params".into(),
            message: "expected a JSON object".into(),
        })?;
    let parts = match endpoint {
        EndpointId::ServerNow => prepare_server_now(params, session)?,
        EndpointId::Search => prepare_search(),
        EndpointId::Lyric => prepare_lyric(params)?,
        EndpointId::LoginQrKey | EndpointId::LoginQrCheck => prepare_qr_login(endpoint),
        EndpointId::RegisterDev => prepare_register_dev(params, config.platform, session, random)?,
        EndpointId::CaptchaSent => prepare_captcha_sent(params)?,
        EndpointId::LoginCellphone => {
            prepare_login_cellphone(params, config.platform, session, clock, random)?
        }
        EndpointId::LoginToken => prepare_login_token(config.platform, session, clock, random)?,
        EndpointId::LoginDevice => prepare_login_device(config.platform, session, clock, random)?,
        EndpointId::UserDetail => prepare_user_detail(config.platform, session, clock)?,
        EndpointId::UserVipDetail => prepare_user_vip_detail(session)?,
        EndpointId::UserPlaylist => prepare_user_playlist(params, session)?,
    };
    let clienttime = clock.unix_seconds();
    let mut query = match parts.profile {
        RequestProfile::AndroidSigned | RequestProfile::WebSigned => {
            default_query(config.platform, session, clienttime)
        }
        RequestProfile::Public => Map::new(),
    };
    for (key, value) in parts.extra_query {
        query.insert(key, value);
    }
    for (key, value) in endpoint_query(endpoint, params, config.platform, session)? {
        query.insert(key, value);
    }
    let body = match parts.raw_body {
        Some(body) => body,
        None => serialize_body(parts.body)?,
    };
    match parts.profile {
        RequestProfile::AndroidSigned => {
            let signature = signature::android(config.platform, &query, Some(&body));
            query.insert("signature".into(), Value::String(signature));
        }
        RequestProfile::WebSigned => {
            let signature = signature::web(&query);
            query.insert("signature".into(), Value::String(signature));
        }
        RequestProfile::Public => {}
    }

    let url = build_url(parts.base_url, &parts.path, &query)?;
    let mut request_headers = BTreeMap::from([(
        "user-agent".into(),
        config
            .user_agent
            .as_deref()
            .unwrap_or(DEFAULT_USER_AGENT)
            .into(),
    )]);
    if !matches!(parts.profile, RequestProfile::Public) {
        request_headers.extend([
            ("clienttime".into(), clienttime.to_string()),
            ("dfid".into(), session.dfid.as_deref().unwrap_or("-").into()),
            ("kg-rc".into(), "1".into()),
            ("kg-rec".into(), "1".into()),
            ("kg-rf".into(), "B9EDA08A64250DEFFBCADDEE00F8F25F".into()),
            ("kg-thash".into(), "5d816a0".into()),
            ("mid".into(), session.mid.clone()),
        ]);
    }
    request_headers.extend(parts.headers);

    Ok(EndpointRequest {
        prepared: PreparedRequest {
            method: parts.method,
            url,
            headers: request_headers,
            body,
        },
        decode_lyric: parts.decode_lyric,
        lyric_format: parts.lyric_format,
        response_transform: parts.response_transform,
    })
}

#[derive(Clone, Copy)]
enum RequestProfile {
    AndroidSigned,
    WebSigned,
    Public,
}

struct EndpointParts {
    method: Method,
    base_url: &'static str,
    path: String,
    body: Option<Value>,
    headers: BTreeMap<String, String>,
    decode_lyric: bool,
    lyric_format: LyricFormat,
    profile: RequestProfile,
    raw_body: Option<Vec<u8>>,
    response_transform: ResponseTransform,
    extra_query: Map<String, Value>,
}

fn prepare_server_now(
    params: &Map<String, Value>,
    session: &Session,
) -> Result<EndpointParts, Error> {
    let user_id = optional_u64(params, "userid")?
        .or(session.user_id)
        .unwrap_or(0);
    let token = optional_string(params, "token")?
        .or_else(|| session.token.clone())
        .unwrap_or_default();
    Ok(EndpointParts {
        method: Method::Post,
        base_url: GATEWAY,
        path: "/v1/server_now".into(),
        body: Some(json!({ "token": token, "userid": user_id })),
        headers: BTreeMap::from([("x-router".into(), "usercenter.kugou.com".into())]),
        decode_lyric: false,
        lyric_format: LyricFormat::Krc,
        profile: RequestProfile::AndroidSigned,
        raw_body: None,
        response_transform: ResponseTransform::Json,
        extra_query: Map::new(),
    })
}

fn prepare_search() -> EndpointParts {
    EndpointParts {
        method: Method::Get,
        base_url: "https://songsearch.kugou.com",
        path: "/song_search_v2".into(),
        body: None,
        headers: BTreeMap::new(),
        decode_lyric: false,
        lyric_format: LyricFormat::Krc,
        profile: RequestProfile::Public,
        raw_body: None,
        response_transform: ResponseTransform::Json,
        extra_query: Map::new(),
    }
}

fn prepare_qr_login(endpoint: EndpointId) -> EndpointParts {
    EndpointParts {
        method: Method::Get,
        base_url: LOGIN_USER,
        path: match endpoint {
            EndpointId::LoginQrKey => "/v2/qrcode",
            EndpointId::LoginQrCheck => "/v2/get_userinfo_qrcode",
            _ => unreachable!("QR login preparation requires a QR endpoint"),
        }
        .into(),
        body: None,
        headers: BTreeMap::new(),
        decode_lyric: false,
        lyric_format: LyricFormat::Krc,
        profile: RequestProfile::WebSigned,
        raw_body: None,
        response_transform: ResponseTransform::Json,
        extra_query: Map::new(),
    }
}

fn prepare_captcha_sent(params: &Map<String, Value>) -> Result<EndpointParts, Error> {
    let mobile = validated_mobile(params)?;
    Ok(json_post_parts(
        "https://login.user.kugou.com",
        "/v7/send_mobile_code",
        json!({ "businessid": 5, "mobile": mobile, "plat": 3 }),
    ))
}

fn prepare_login_cellphone(
    params: &Map<String, Value>,
    platform: Platform,
    session: &Session,
    clock: &dyn Clock,
    random: &dyn RandomSource,
) -> Result<EndpointParts, Error> {
    let mobile = validated_mobile(params)?;
    let code = required_string(params, "code")?;
    let now = clock.unix_millis();
    let temporary_key = random_alphanumeric(random, 16)?.to_lowercase();
    let login_plaintext = serde_json::to_vec(&json!({ "mobile": mobile, "code": code }))
        .map_err(|_| Error::Internal)?;
    let encrypted = login_aes_encrypt(&login_plaintext, &temporary_key)?;
    let pk = raw_rsa_json(
        platform,
        &json!({ "clienttime_ms": now, "key": temporary_key }),
    )?
    .to_uppercase();
    let masked = format!("{}*****{}", &mobile[..2], &mobile[10..11]);
    let (t1, t2) = lite_device_proofs(platform, session, now)?;
    let mut body = json!({
        "plat": 1,
        "support_multi": 1,
        "t1": t1,
        "t2": t2,
        "clienttime_ms": now,
        "mobile": masked,
        "key": signature::sign_params_key(
            platform,
            &now.to_string(),
            platform.app_id(),
            platform.client_version(),
        ),
        "pk": pk,
        "params": encrypted,
    });
    let object = body.as_object_mut().expect("JSON object");
    if let Some(user_id) = session.user_id.filter(|value| *value != 0) {
        object.insert("userid".into(), json!(user_id));
    }
    if platform == Platform::Lite {
        object.insert(
            "dfid".into(),
            json!(
                session
                    .dfid
                    .clone()
                    .unwrap_or(random_alphanumeric(random, 24)?)
            ),
        );
        object.insert("dev".into(), json!(session.dev));
        object.insert("gitversion".into(), json!("5f0b7c4"));
    } else {
        object.insert("t3".into(), json!("MCwwLDAsMCwwLDAsMCwwLDA="));
    }
    let mut parts = json_post_parts(
        "https://loginserviceretry.kugou.com",
        "/v7/login_by_verifycode",
        body,
    );
    parts.headers.insert("support-calm".into(), "1".into());
    parts.headers.insert(
        "user-agent".into(),
        "Android16-1070-11440-130-0-LOGIN-wifi".into(),
    );
    parts.response_transform = ResponseTransform::LoginAes { temporary_key };
    Ok(parts)
}

fn prepare_login_token(
    platform: Platform,
    session: &Session,
    clock: &dyn Clock,
    random: &dyn RandomSource,
) -> Result<EndpointParts, Error> {
    let (token, user_id) = authenticated_session(session)?;
    let now = clock.unix_millis();
    let (key, iv) = match platform {
        Platform::Standard => ("90b8382a1bb4ccdcf063102053fd75b8", "f063102053fd75b8"),
        Platform::Lite => ("c24f74ca2820225badc01946dba4fdf7", "adc01946dba4fdf7"),
    };
    let token_plaintext = serde_json::to_vec(&json!({ "clienttime": now / 1_000, "token": token }))
        .map_err(|_| Error::Internal)?;
    let p3 = aes_cbc_encrypt_hex(&token_plaintext, key, iv)?;
    let temporary_key = random_alphanumeric(random, 16)?.to_lowercase();
    let encrypted_params = login_aes_encrypt(b"{}", &temporary_key)?;
    let pk = raw_rsa_json(
        platform,
        &json!({ "clienttime_ms": now, "key": temporary_key }),
    )?;
    let (t1, t2) = lite_device_proofs(platform, session, now)?;
    let mut body = json!({
        "dfid": session.dfid.as_deref().unwrap_or("-"),
        "p3": p3,
        "plat": 1,
        "t1": t1,
        "t2": t2,
        "t3": "MCwwLDAsMCwwLDAsMCwwLDA=",
        "pk": pk,
        "params": encrypted_params,
        "userid": user_id,
        "clienttime_ms": now,
    });
    if platform == Platform::Lite {
        body.as_object_mut()
            .expect("JSON object")
            .insert("dev".into(), json!(session.dev));
    }
    let mut parts = json_post_parts("https://login.user.kugou.com", "/v5/login_by_token", body);
    parts.response_transform = ResponseTransform::LoginAes { temporary_key };
    Ok(parts)
}

fn prepare_login_device(
    platform: Platform,
    session: &Session,
    clock: &dyn Clock,
    random: &dyn RandomSource,
) -> Result<EndpointParts, Error> {
    let (token, user_id) = authenticated_session(session)?;
    let now = clock.unix_millis();
    let temporary_key = random_alphanumeric(random, 16)?.to_lowercase();
    let token_plaintext =
        serde_json::to_vec(&json!({ "token": token })).map_err(|_| Error::Internal)?;
    let encrypted = login_aes_encrypt(&token_plaintext, &temporary_key)?;
    let pk = raw_rsa_json(
        platform,
        &json!({ "clienttime_ms": now, "key": temporary_key }),
    )?
    .to_uppercase();
    Ok(json_post_parts(
        "https://userinfoservice.kugou.com",
        "/v2/get_dev",
        json!({
            "plat": 1,
            "userid": user_id,
            "clienttime_ms": now,
            "pk": pk,
            "params": encrypted,
        }),
    ))
}

fn prepare_user_detail(
    platform: Platform,
    session: &Session,
    clock: &dyn Clock,
) -> Result<EndpointParts, Error> {
    let (token, user_id) = authenticated_session(session)?;
    let now = clock.unix_seconds();
    let p = raw_rsa_json(platform, &json!({ "token": token, "clienttime": now }))?.to_uppercase();
    let mut parts = json_post_parts(
        GATEWAY,
        "/v3/get_my_info",
        json!({ "visit_time": now, "usertype": 1, "p": p, "userid": user_id }),
    );
    parts
        .headers
        .insert("x-router".into(), "usercenter.kugou.com".into());
    Ok(parts)
}

fn prepare_register_dev(
    params: &Map<String, Value>,
    platform: Platform,
    session: &Session,
    random: &dyn RandomSource,
) -> Result<EndpointParts, Error> {
    let temporary_key = random_alphanumeric(random, 6)?.to_lowercase();
    let device = json!({
        "availableRamSize": value_or(params, "availableRamSize", json!(4_983_533_568_u64)),
        "availableRomSize": value_or(params, "availableRomSize", json!(48_114_719)),
        "availableSDSize": value_or(params, "availableSDSize", json!(48_114_717)),
        "basebandVer": value_or(params, "basebandVer", json!("")),
        "batteryLevel": value_or(params, "batteryLevel", json!(100)),
        "batteryStatus": value_or(params, "batteryStatus", json!(3)),
        "brand": value_or(params, "brand", json!("Redmi")),
        "buildSerial": value_or(params, "buildSerial", json!("unknown")),
        "device": value_or(params, "device", json!("marble")),
        "imei": value_or(params, "imei", json!(session.guid)),
        "imsi": value_or(params, "imsi", json!("")),
        "manufacturer": value_or(params, "manufacturer", json!("Xiaomi")),
        "uuid": value_or(params, "uuid", json!(session.guid)),
        "accelerometer": value_or(params, "accelerometer", json!(false)),
        "accelerometerValue": value_or(params, "accelerometerValue", json!("")),
        "gravity": value_or(params, "gravity", json!(false)),
        "gravityValue": value_or(params, "gravityValue", json!("")),
        "gyroscope": value_or(params, "gyroscope", json!(false)),
        "gyroscopeValue": value_or(params, "gyroscopeValue", json!("")),
        "light": value_or(params, "light", json!(false)),
        "lightValue": value_or(params, "lightValue", json!("")),
        "magnetic": value_or(params, "magnetic", json!(false)),
        "magneticValue": value_or(params, "magneticValue", json!("")),
        "orientation": value_or(params, "orientation", json!(false)),
        "orientationValue": value_or(params, "orientationValue", json!("")),
        "pressure": value_or(params, "pressure", json!(false)),
        "pressureValue": value_or(params, "pressureValue", json!("")),
        "step_counter": value_or(params, "step_counter", json!(false)),
        "step_counterValue": value_or(params, "step_counterValue", json!("")),
        "temperature": value_or(params, "temperature", json!(false)),
        "temperatureValue": value_or(params, "temperatureValue", json!("")),
    });
    let plaintext = serde_json::to_vec(&device).map_err(|_| Error::Internal)?;
    let encrypted = playlist_aes_encrypt(&plaintext, &temporary_key)?;
    let rsa_payload = serde_json::to_vec(&json!({
        "aes": temporary_key,
        "uid": session.user_id.unwrap_or(0),
        "token": session.token.as_deref().unwrap_or(""),
    }))
    .map_err(|_| Error::Internal)?;
    let pem = platform_rsa_key(platform);
    let p = hex::encode(rsa_pkcs1v15_encrypt(
        &mut rand_core::OsRng,
        &rsa_payload,
        pem,
    )?);
    Ok(EndpointParts {
        method: Method::Post,
        base_url: "https://userservice.kugou.com",
        path: "/risk/v2/r_register_dev".into(),
        body: None,
        headers: BTreeMap::from([(
            "content-type".into(),
            "application/x-www-form-urlencoded".into(),
        )]),
        decode_lyric: false,
        lyric_format: LyricFormat::Krc,
        profile: RequestProfile::AndroidSigned,
        raw_body: Some(encrypted.into_bytes()),
        response_transform: ResponseTransform::PlaylistAes { temporary_key },
        extra_query: Map::from_iter([
            ("part".into(), json!(1)),
            ("platid".into(), json!(1)),
            ("p".into(), json!(p)),
        ]),
    })
}

fn json_post_parts(base_url: &'static str, path: &'static str, body: Value) -> EndpointParts {
    EndpointParts {
        method: Method::Post,
        base_url,
        path: path.into(),
        body: Some(body),
        headers: BTreeMap::new(),
        decode_lyric: false,
        lyric_format: LyricFormat::Krc,
        profile: RequestProfile::AndroidSigned,
        raw_body: None,
        response_transform: ResponseTransform::Json,
        extra_query: Map::new(),
    }
}

fn platform_rsa_key(platform: Platform) -> &'static str {
    match platform {
        Platform::Standard => STANDARD_RSA_PUBLIC_KEY_PEM,
        Platform::Lite => LITE_RSA_PUBLIC_KEY_PEM,
    }
}

fn raw_rsa_json(platform: Platform, value: &Value) -> Result<String, Error> {
    let bytes = serde_json::to_vec(value).map_err(|_| Error::Internal)?;
    Ok(hex::encode(rsa_raw_encrypt(
        &bytes,
        platform_rsa_key(platform),
    )?))
}

fn lite_device_proofs(
    platform: Platform,
    session: &Session,
    now: u64,
) -> Result<(Value, Value), Error> {
    if platform == Platform::Standard {
        return Ok((json!(0), json!(0)));
    }
    let t1_plain = format!(
        "{}|{now}",
        session.extra_cookies.get("t1").map_or("", String::as_str)
    );
    let t2_plain = format!(
        "{}|0f607264fc6318a92b9e13c65db7cd3c|{}|{}|{now}",
        session.guid, session.mac, session.dev
    );
    Ok((
        json!(aes_cbc_encrypt_hex(
            t1_plain.as_bytes(),
            "5e4ef500e9597fe004bd09a46d8add98",
            "04bd09a46d8add98",
        )?),
        json!(aes_cbc_encrypt_hex(
            t2_plain.as_bytes(),
            "fd14b35e3f81af3817a20ae7adae7020",
            "17a20ae7adae7020",
        )?),
    ))
}

fn validated_mobile(params: &Map<String, Value>) -> Result<String, Error> {
    let mobile = required_string(params, "mobile")?;
    if mobile.len() != 11 || !mobile.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Error::InvalidArgument {
            field: "mobile".into(),
            message: "expected an 11-digit mainland China mobile number".into(),
        });
    }
    Ok(mobile)
}

fn value_or(params: &Map<String, Value>, key: &str, default: Value) -> Value {
    params.get(key).cloned().unwrap_or(default)
}

fn prepare_user_vip_detail(session: &Session) -> Result<EndpointParts, Error> {
    authenticated_session(session)?;
    Ok(EndpointParts {
        method: Method::Get,
        base_url: "https://kugouvip.kugou.com",
        path: "/v1/get_union_vip".into(),
        body: None,
        headers: BTreeMap::new(),
        decode_lyric: false,
        lyric_format: LyricFormat::Krc,
        profile: RequestProfile::AndroidSigned,
        raw_body: None,
        response_transform: ResponseTransform::Json,
        extra_query: Map::new(),
    })
}

fn prepare_user_playlist(
    params: &Map<String, Value>,
    session: &Session,
) -> Result<EndpointParts, Error> {
    let (token, user_id) = authenticated_session(session)?;
    let page = page_param(params)?;
    let page_size = page_size_param(params)?;
    Ok(EndpointParts {
        method: Method::Post,
        base_url: GATEWAY,
        path: "/v7/get_all_list".into(),
        body: Some(json!({
            "userid": user_id,
            "token": token,
            "total_ver": 979,
            "type": 2,
            "page": page,
            "pagesize": page_size
        })),
        headers: BTreeMap::from([("x-router".into(), "cloudlist.service.kugou.com".into())]),
        decode_lyric: false,
        lyric_format: LyricFormat::Krc,
        profile: RequestProfile::AndroidSigned,
        raw_body: None,
        response_transform: ResponseTransform::Json,
        extra_query: Map::new(),
    })
}

fn authenticated_session(session: &Session) -> Result<(&str, u64), Error> {
    let token = session
        .token
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| Error::InvalidArgument {
            field: "session.token".into(),
            message: "authenticated endpoint requires a login Session".into(),
        })?;
    let user_id =
        session
            .user_id
            .filter(|value| *value != 0)
            .ok_or_else(|| Error::InvalidArgument {
                field: "session.user_id".into(),
                message: "authenticated endpoint requires a login Session".into(),
            })?;
    Ok((token, user_id))
}

fn prepare_lyric(params: &Map<String, Value>) -> Result<EndpointParts, Error> {
    required_string(params, "id")?;
    required_string(params, "accesskey")?;
    let format = match optional_string(params, "fmt")?.as_deref() {
        Some("lrc") => LyricFormat::Lrc,
        _ => LyricFormat::Krc,
    };
    Ok(EndpointParts {
        method: Method::Get,
        base_url: "https://lyrics.kugou.com",
        path: "/download".into(),
        body: None,
        headers: BTreeMap::new(),
        decode_lyric: optional_bool(params, "decode")?.unwrap_or(false),
        lyric_format: format,
        profile: RequestProfile::AndroidSigned,
        raw_body: None,
        response_transform: ResponseTransform::Json,
        extra_query: Map::new(),
    })
}

fn endpoint_query(
    endpoint: EndpointId,
    params: &Map<String, Value>,
    platform: Platform,
    session: &Session,
) -> Result<Map<String, Value>, Error> {
    let query = match endpoint {
        EndpointId::ServerNow => Map::from_iter([("plat".into(), json!(3))]),
        EndpointId::Search => Map::from_iter([
            (
                "keyword".into(),
                json!(required_string(params, "keywords")?),
            ),
            (
                "page".into(),
                json!(
                    optional_u64(params, "page")?
                        .filter(|value| *value != 0)
                        .unwrap_or(1)
                ),
            ),
            (
                "pagesize".into(),
                json!(
                    optional_u64(params, "pagesize")?
                        .filter(|value| *value != 0)
                        .unwrap_or(30)
                ),
            ),
            ("userid".into(), json!(-1)),
            ("clientver".into(), json!("")),
            ("platform".into(), json!("WebFilter")),
            ("filter".into(), json!(2)),
            ("iscorrection".into(), json!(1)),
            ("privilege_filter".into(), json!(0)),
        ]),
        EndpointId::Lyric => Map::from_iter([
            ("ver".into(), json!(1)),
            (
                "client".into(),
                json!(optional_string(params, "client")?.unwrap_or_else(|| "android".into())),
            ),
            ("id".into(), json!(required_string(params, "id")?)),
            (
                "accesskey".into(),
                json!(required_string(params, "accesskey")?),
            ),
            (
                "fmt".into(),
                json!(optional_string(params, "fmt")?.unwrap_or_else(|| "krc".into())),
            ),
            ("charset".into(), json!("utf8")),
        ]),
        EndpointId::LoginQrKey => Map::from_iter([
            ("appid".into(), json!(1001)),
            ("type".into(), json!(1)),
            ("plat".into(), json!(4)),
            (
                "qrcode_txt".into(),
                json!(format!(
                    "https://h5.kugou.com/apps/loginQRCode/html/index.html?appid={}&",
                    platform.app_id()
                )),
            ),
            ("srcappid".into(), json!(SOURCE_APP_ID)),
        ]),
        EndpointId::LoginQrCheck => Map::from_iter([
            ("plat".into(), json!(4)),
            ("appid".into(), json!(platform.app_id())),
            ("srcappid".into(), json!(SOURCE_APP_ID)),
            ("qrcode".into(), json!(required_string(params, "key")?)),
        ]),
        EndpointId::UserDetail => Map::from_iter([("plat".into(), json!(1))]),
        EndpointId::RegisterDev
        | EndpointId::CaptchaSent
        | EndpointId::LoginCellphone
        | EndpointId::LoginToken
        | EndpointId::LoginDevice => Map::new(),
        EndpointId::UserVipDetail => Map::from_iter([("busi_type".into(), json!("concept"))]),
        EndpointId::UserPlaylist => {
            let (token, user_id) = authenticated_session(session)?;
            Map::from_iter([
                ("plat".into(), json!(1)),
                ("userid".into(), json!(user_id)),
                ("token".into(), json!(token)),
            ])
        }
    };
    Ok(query)
}

fn page_param(params: &Map<String, Value>) -> Result<u64, Error> {
    Ok(optional_u64(params, "page")?
        .filter(|value| *value != 0)
        .unwrap_or(1))
}

fn page_size_param(params: &Map<String, Value>) -> Result<u64, Error> {
    Ok(optional_u64(params, "pagesize")?
        .filter(|value| *value != 0)
        .unwrap_or(30))
}

fn default_query(platform: Platform, session: &Session, clienttime: u64) -> Map<String, Value> {
    let mut params = Map::from_iter([
        ("dfid".into(), json!(session.dfid.as_deref().unwrap_or("-"))),
        ("mid".into(), json!(session.mid)),
        ("uuid".into(), json!("-")),
        ("appid".into(), json!(platform.app_id())),
        ("clientver".into(), json!(platform.client_version())),
        ("clienttime".into(), json!(clienttime)),
    ]);
    if let Some(token) = &session.token {
        if !token.is_empty() {
            params.insert("token".into(), json!(token));
        }
    }
    if let Some(user_id) = session.user_id.filter(|value| *value != 0) {
        params.insert("userid".into(), json!(user_id));
    }
    params
}

fn serialize_body(body: Option<Value>) -> Result<Vec<u8>, Error> {
    body.map_or_else(
        || Ok(Vec::new()),
        |body| serde_json::to_vec(&body).map_err(|_| Error::Internal),
    )
}

fn build_url(base: &str, path: &str, params: &Map<String, Value>) -> Result<String, Error> {
    let mut url = Url::parse(base).map_err(|_| Error::Internal)?;
    url.set_path(path);
    {
        let mut query = url.query_pairs_mut();
        for (key, value) in params {
            query.append_pair(key, &query_value(value));
        }
    }
    let encoded = url.to_string();
    Ok(encoded
        .replace("%3A", ":")
        .replace("%24", "$")
        .replace("%2C", ",")
        .replace("%5B", "[")
        .replace("%5D", "]"))
}

fn query_value(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        _ => value.to_string(),
    }
}

fn required_string(params: &Map<String, Value>, field: &str) -> Result<String, Error> {
    optional_string(params, field)?
        .filter(|value| !value.is_empty())
        .ok_or_else(|| Error::InvalidArgument {
            field: field.into(),
            message: "must be a non-empty string".into(),
        })
}

fn optional_string(params: &Map<String, Value>, field: &str) -> Result<Option<String>, Error> {
    params
        .get(field)
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| Error::InvalidArgument {
                    field: field.into(),
                    message: "must be a string".into(),
                })
        })
        .transpose()
}

fn optional_u64(params: &Map<String, Value>, field: &str) -> Result<Option<u64>, Error> {
    params
        .get(field)
        .map(|value| {
            value.as_u64().ok_or_else(|| Error::InvalidArgument {
                field: field.into(),
                message: "must be a non-negative integer".into(),
            })
        })
        .transpose()
}

fn optional_bool(params: &Map<String, Value>, field: &str) -> Result<Option<bool>, Error> {
    params
        .get(field)
        .map(|value| {
            value.as_bool().ok_or_else(|| Error::InvalidArgument {
                field: field.into(),
                message: "must be a boolean".into(),
            })
        })
        .transpose()
}

pub(crate) fn postprocess_lyric(
    body: &mut Value,
    decode: bool,
    format: LyricFormat,
) -> Result<(), Error> {
    if !decode {
        return Ok(());
    }
    let Some(content) = body.get("content").and_then(Value::as_str) else {
        return Ok(());
    };
    let content_type = body
        .get("contenttype")
        .and_then(|value| value.as_u64().or_else(|| value.as_str()?.parse().ok()))
        .unwrap_or(0);
    let decoded = if matches!(format, LyricFormat::Lrc) || content_type != 0 {
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(content)
            .map_err(|_| Error::Decode)?;
        String::from_utf8(bytes).map_err(|_| Error::Decode)?
    } else {
        krc::decode_base64(content)?
    };
    if let Some(object) = body.as_object_mut() {
        object.insert("decodeContent".into(), Value::String(decoded));
    }
    Ok(())
}
