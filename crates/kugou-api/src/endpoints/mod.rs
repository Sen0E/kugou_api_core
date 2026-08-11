use std::{collections::BTreeMap, str::FromStr};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use url::Url;

use crate::{
    ClientConfig, Error, Platform, Session,
    protocol::{clock::Clock, krc, signature},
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
}

pub(crate) fn prepare(
    endpoint: EndpointId,
    raw_params: &Value,
    config: &ClientConfig,
    session: &Session,
    clock: &dyn Clock,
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
    for (key, value) in endpoint_query(endpoint, params, config.platform, session)? {
        query.insert(key, value);
    }
    let body = serialize_body(parts.body)?;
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
    }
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
