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
const DEFAULT_USER_AGENT: &str = "Android15-1070-11083-46-0-DiscoveryDRADProtocol-wifi";

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum EndpointId {
    ServerNow,
    Search,
    Lyric,
}

impl EndpointId {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ServerNow => "server_now",
            Self::Search => "search",
            Self::Lyric => "lyric",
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
            _ => Err(Error::UnsupportedEndpoint {
                endpoint: value.to_owned(),
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchType {
    #[default]
    Song,
    Special,
    Lyric,
    Album,
    Author,
    Mv,
}

impl SearchType {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Song => "song",
            Self::Special => "special",
            Self::Lyric => "lyric",
            Self::Album => "album",
            Self::Author => "author",
            Self::Mv => "mv",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SearchRequest {
    pub keywords: String,
    pub page: u32,
    pub page_size: u32,
    pub kind: SearchType,
}

impl SearchRequest {
    #[must_use]
    pub fn new(keywords: impl Into<String>) -> Self {
        Self {
            keywords: keywords.into(),
            page: 1,
            page_size: 30,
            kind: SearchType::Song,
        }
    }

    pub(crate) fn into_params(self) -> Value {
        json!({
            "keywords": self.keywords,
            "page": self.page,
            "pagesize": self.page_size,
            "type": self.kind,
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
    let clienttime = clock.unix_seconds();
    let mut query = default_query(config.platform, session, clienttime);
    let (method, base_url, path, body, headers, decode_lyric, lyric_format) = match endpoint {
        EndpointId::ServerNow => prepare_server_now(params, session)?,
        EndpointId::Search => prepare_search(params),
        EndpointId::Lyric => prepare_lyric(params)?,
    };
    for (key, value) in endpoint_query(endpoint, params)? {
        query.insert(key, value);
    }
    let body = serialize_body(body)?;
    let signature = signature::android(config.platform, &query, Some(&body));
    query.insert("signature".into(), Value::String(signature));

    let url = build_url(base_url, &path, &query)?;
    let mut request_headers = BTreeMap::from([
        ("clienttime".into(), clienttime.to_string()),
        ("dfid".into(), session.dfid.as_deref().unwrap_or("-").into()),
        ("kg-rc".into(), "1".into()),
        ("kg-rec".into(), "1".into()),
        ("kg-rf".into(), "B9EDA08A64250DEFFBCADDEE00F8F25F".into()),
        ("kg-thash".into(), "5d816a0".into()),
        ("mid".into(), session.mid.clone()),
        (
            "user-agent".into(),
            config
                .user_agent
                .as_deref()
                .unwrap_or(DEFAULT_USER_AGENT)
                .into(),
        ),
    ]);
    request_headers.extend(headers);

    Ok(EndpointRequest {
        prepared: PreparedRequest {
            method,
            url,
            headers: request_headers,
            body,
        },
        decode_lyric,
        lyric_format,
    })
}

type EndpointParts = (
    Method,
    &'static str,
    String,
    Option<Value>,
    BTreeMap<String, String>,
    bool,
    LyricFormat,
);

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
    Ok((
        Method::Post,
        GATEWAY,
        "/v1/server_now".into(),
        Some(json!({ "token": token, "userid": user_id })),
        BTreeMap::from([("x-router".into(), "usercenter.kugou.com".into())]),
        false,
        LyricFormat::Krc,
    ))
}

fn prepare_search(params: &Map<String, Value>) -> EndpointParts {
    let kind = search_type(params.get("type"));
    (
        Method::Get,
        GATEWAY,
        format!(
            "/{}/search/{}",
            if matches!(kind, SearchType::Song) {
                "v3"
            } else {
                "v1"
            },
            kind.as_str()
        ),
        None,
        BTreeMap::from([("x-router".into(), "complexsearch.kugou.com".into())]),
        false,
        LyricFormat::Krc,
    )
}

fn prepare_lyric(params: &Map<String, Value>) -> Result<EndpointParts, Error> {
    required_string(params, "id")?;
    required_string(params, "accesskey")?;
    let format = match optional_string(params, "fmt")?.as_deref() {
        Some("lrc") => LyricFormat::Lrc,
        _ => LyricFormat::Krc,
    };
    Ok((
        Method::Get,
        "https://lyrics.kugou.com",
        "/download".into(),
        None,
        BTreeMap::new(),
        optional_bool(params, "decode")?.unwrap_or(false),
        format,
    ))
}

fn endpoint_query(
    endpoint: EndpointId,
    params: &Map<String, Value>,
) -> Result<Map<String, Value>, Error> {
    let query = match endpoint {
        EndpointId::ServerNow => Map::from_iter([("plat".into(), json!(3))]),
        EndpointId::Search => Map::from_iter([
            ("albumhide".into(), json!(0)),
            ("iscorrection".into(), json!(1)),
            (
                "keyword".into(),
                json!(optional_string(params, "keywords")?.unwrap_or_default()),
            ),
            ("nocollect".into(), json!(0)),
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
            ("platform".into(), json!("AndroidFilter")),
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
    };
    Ok(query)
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
    Ok(url.into())
}

fn query_value(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        _ => value.to_string(),
    }
}

fn search_type(value: Option<&Value>) -> SearchType {
    match value.and_then(Value::as_str) {
        Some("special") => SearchType::Special,
        Some("lyric") => SearchType::Lyric,
        Some("album") => SearchType::Album,
        Some("author") => SearchType::Author,
        Some("mv") => SearchType::Mv,
        _ => SearchType::Song,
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
