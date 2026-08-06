use serde_json::{Map, Value};

use crate::{Platform, protocol::crypto::md5_hex};

const WEB_SALT: &str = "NVPh5oo715z5DIWAeQlhMDsWXXQV4hwt";
const STANDARD_SALT: &str = "OIlwieks28dk2k092lksi2UIkp";
const LITE_SALT: &str = "LnT6xpN3khm36zse0QzvmgTZ3waWdRSA";
const SIGN_SALT: &str = "R6snCXJgbCaj9WFRJKefTMIFp0ey6Gza";

#[must_use]
pub fn web(params: &Map<String, Value>) -> String {
    let mut pairs = params
        .iter()
        .map(|(key, value)| format!("{key}={}", js_coerce(value)))
        .collect::<Vec<_>>();
    pairs.sort();
    md5_hex(format!("{WEB_SALT}{}{WEB_SALT}", pairs.concat()).as_bytes())
}

#[must_use]
pub fn android(platform: Platform, params: &Map<String, Value>, body: Option<&[u8]>) -> String {
    let salt = platform_salt(platform);
    let mut keys = params.keys().collect::<Vec<_>>();
    keys.sort();

    let mut input = Vec::new();
    input.extend_from_slice(salt.as_bytes());
    for key in keys {
        input.extend_from_slice(key.as_bytes());
        input.push(b'=');
        input.extend_from_slice(android_value(&params[key]).as_bytes());
    }
    if let Some(body) = body {
        input.extend_from_slice(body);
    }
    input.extend_from_slice(salt.as_bytes());
    md5_hex(&input)
}

#[must_use]
pub fn register(params: &Map<String, Value>) -> String {
    let mut values = params.values().map(js_coerce).collect::<Vec<_>>();
    values.sort();
    md5_hex(format!("1014{}1014", values.concat()).as_bytes())
}

#[must_use]
pub fn sign_params(params: &Map<String, Value>, body: Option<&[u8]>) -> String {
    let mut keys = params.keys().collect::<Vec<_>>();
    keys.sort();
    let mut input = Vec::new();
    for key in keys {
        input.extend_from_slice(key.as_bytes());
        input.extend_from_slice(js_coerce(&params[key]).as_bytes());
    }
    if let Some(body) = body {
        input.extend_from_slice(body);
    }
    input.extend_from_slice(SIGN_SALT.as_bytes());
    md5_hex(&input)
}

#[must_use]
pub fn sign_key(platform: Platform, hash: &str, mid: &str, user_id: u64, app_id: u32) -> String {
    let salt = match platform {
        Platform::Standard => "57ae12eb6890223e355ccfcb74edf70d",
        Platform::Lite => "185672dd44712f60bb1736df5a377e82",
    };
    md5_hex(format!("{hash}{salt}{app_id}{mid}{user_id}").as_bytes())
}

#[must_use]
pub fn sign_cloud_key(hash: &str, pid: &str) -> String {
    md5_hex(format!("musicclound{hash}{pid}ebd1ac3134c880bda6a2194537843caa0162e2e7").as_bytes())
}

#[must_use]
pub fn sign_params_key(platform: Platform, data: &str, app_id: u32, client_version: u32) -> String {
    md5_hex(format!("{app_id}{}{client_version}{data}", platform_salt(platform)).as_bytes())
}

const fn platform_salt(platform: Platform) -> &'static str {
    match platform {
        Platform::Standard => STANDARD_SALT,
        Platform::Lite => LITE_SALT,
    }
}

fn android_value(value: &Value) -> String {
    match value {
        Value::Array(_) | Value::Object(_) | Value::Null => value.to_string(),
        _ => js_coerce(value),
    }
}

fn js_coerce(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => value.clone(),
        Value::Array(values) => values.iter().map(js_coerce).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}
