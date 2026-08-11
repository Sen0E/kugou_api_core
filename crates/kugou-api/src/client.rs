use std::sync::{Arc, RwLock};

use serde_json::Value;

use crate::{
    ApiResponse, CaptchaSentRequest, ClientConfig, EndpointId, Error, LoginCellphoneRequest,
    LoginQrCheckRequest, LyricRequest, SearchRequest, Session, UserPlaylistRequest, endpoints,
    protocol::{
        clock::{Clock, SystemClock},
        cookie,
        device::{RandomSource, SystemRandom},
    },
    transport::{ReqwestTransport, Transport},
};

#[derive(Clone)]
pub struct Client {
    config: ClientConfig,
    session: Arc<RwLock<Session>>,
    transport: Arc<dyn Transport>,
    clock: Arc<dyn Clock>,
    random: Arc<dyn RandomSource>,
}

impl Client {
    /// Create a production client backed by one pooled rustls HTTP client.
    ///
    /// # Errors
    ///
    /// Returns an error when device generation, proxy parsing, or HTTP client
    /// construction fails.
    pub fn new(config: ClientConfig, session: Option<Session>) -> Result<Self, Error> {
        let transport = Arc::new(ReqwestTransport::new(&config)?);
        let session = match session {
            Some(session) => session,
            None => Session::generate(&SystemRandom)?,
        };
        Ok(Self::with_transport_clock_and_random(
            config,
            session,
            transport,
            Arc::new(SystemClock),
            Arc::new(SystemRandom),
        ))
    }

    /// Construct a client with injected infrastructure for offline tests and
    /// platform-specific transports.
    #[must_use]
    pub fn with_transport_and_clock(
        config: ClientConfig,
        session: Session,
        transport: Arc<dyn Transport>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self::with_transport_clock_and_random(
            config,
            session,
            transport,
            clock,
            Arc::new(SystemRandom),
        )
    }

    /// Construct a fully deterministic client for protocol fixture tests.
    #[must_use]
    pub fn with_transport_clock_and_random(
        config: ClientConfig,
        session: Session,
        transport: Arc<dyn Transport>,
        clock: Arc<dyn Clock>,
        random: Arc<dyn RandomSource>,
    ) -> Self {
        Self {
            config,
            session: Arc::new(RwLock::new(session)),
            transport,
            clock,
            random,
        }
    }

    #[must_use]
    pub fn session_snapshot(&self) -> Session {
        self.session
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Call one compile-time registered endpoint.
    ///
    /// Dropping this future cancels the underlying request. Binding layers can
    /// map their request handles to future/task cancellation.
    ///
    /// # Errors
    ///
    /// Returns validation, transport, decoding, verification, or upstream
    /// business errors without converting them into synthetic HTTP statuses.
    pub async fn call_raw(
        &self,
        endpoint: EndpointId,
        params: Value,
    ) -> Result<ApiResponse<Value>, Error> {
        let session = self.session_snapshot();
        let endpoint_request = endpoints::prepare(
            endpoint,
            &params,
            &self.config,
            &session,
            self.clock.as_ref(),
            self.random.as_ref(),
        )?;
        let response = self.transport.execute(endpoint_request.prepared).await?;
        self.merge_response_cookies(&response.set_cookies);

        if !(200..300).contains(&response.status) {
            let body = serde_json::from_slice::<Value>(&response.body).unwrap_or_else(|_| {
                Value::String(String::from_utf8_lossy(&response.body).into_owned())
            });
            return Err(Error::Upstream {
                code: Some(i64::from(response.status)),
                message: format!("upstream returned HTTP {}", response.status),
                body: Some(body),
            });
        }
        let mut body =
            endpoints::decode_response(&endpoint_request.response_transform, &response.body)?;
        if endpoint == EndpointId::Lyric {
            endpoints::postprocess_lyric(
                &mut body,
                endpoint_request.decode_lyric,
                endpoint_request.lyric_format,
            )?;
        }

        let failed = body.get("status").and_then(Value::as_i64) == Some(0)
            || body
                .get("error_code")
                .and_then(Value::as_i64)
                .is_some_and(|code| code != 0);
        if failed {
            if let Some(ssa_code) = response.ssa_code {
                return Err(Error::VerificationRequired {
                    ssa_code,
                    challenge: Some(body),
                });
            }
            return Err(Error::Upstream {
                code: body
                    .get("error_code")
                    .or_else(|| body.get("status"))
                    .and_then(Value::as_i64),
                message: body
                    .get("msg")
                    .or_else(|| body.get("error_msg"))
                    .or_else(|| body.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or("upstream request failed")
                    .to_owned(),
                body: Some(body),
            });
        }
        self.merge_response_body_session(endpoint, &body);

        Ok(ApiResponse {
            upstream_status: response.status,
            body,
            set_cookies: response.set_cookies,
            ssa_code: response.ssa_code,
            request_id: response.request_id,
        })
    }

    /// Search using a typed request facade.
    ///
    /// # Errors
    ///
    /// Propagates errors from [`Self::call_raw`].
    pub async fn search(&self, request: SearchRequest) -> Result<ApiResponse<Value>, Error> {
        self.call_raw(EndpointId::Search, request.into_params())
            .await
    }

    /// Fetch and optionally decode lyrics using a typed request facade.
    ///
    /// # Errors
    ///
    /// Propagates errors from [`Self::call_raw`].
    pub async fn lyric(&self, request: LyricRequest) -> Result<ApiResponse<Value>, Error> {
        self.call_raw(EndpointId::Lyric, request.into_params())
            .await
    }

    /// Fetch the upstream server clock.
    ///
    /// # Errors
    ///
    /// Propagates errors from [`Self::call_raw`].
    pub async fn server_now(&self) -> Result<ApiResponse<Value>, Error> {
        self.call_raw(EndpointId::ServerNow, serde_json::json!({}))
            .await
    }

    /// Create a QR login key and QR image payload.
    ///
    /// # Errors
    ///
    /// Propagates errors from [`Self::call_raw`].
    pub async fn login_qr_key(&self) -> Result<ApiResponse<Value>, Error> {
        self.call_raw(EndpointId::LoginQrKey, serde_json::json!({}))
            .await
    }

    /// Poll a QR login key. A successful authorization is merged into Session.
    ///
    /// # Errors
    ///
    /// Propagates errors from [`Self::call_raw`].
    pub async fn login_qr_check(
        &self,
        request: LoginQrCheckRequest,
    ) -> Result<ApiResponse<Value>, Error> {
        self.call_raw(EndpointId::LoginQrCheck, request.into_params())
            .await
    }

    /// Register the current device fingerprint and merge a returned `dfid`.
    ///
    /// # Errors
    ///
    /// Propagates request preparation, transport, crypto, and upstream errors.
    pub async fn register_dev(&self, overrides: Value) -> Result<ApiResponse<Value>, Error> {
        self.call_raw(EndpointId::RegisterDev, overrides).await
    }

    /// Request an SMS verification code. This performs a real upstream send.
    ///
    /// # Errors
    ///
    /// Rejects invalid mobile numbers and propagates transport/upstream errors.
    pub async fn captcha_sent(
        &self,
        request: CaptchaSentRequest,
    ) -> Result<ApiResponse<Value>, Error> {
        self.call_raw(EndpointId::CaptchaSent, request.into_params())
            .await
    }

    /// Log in with a mobile number and SMS verification code.
    ///
    /// # Errors
    ///
    /// Propagates validation, crypto, transport, and upstream errors.
    pub async fn login_cellphone(
        &self,
        request: LoginCellphoneRequest,
    ) -> Result<ApiResponse<Value>, Error> {
        self.call_raw(EndpointId::LoginCellphone, request.into_params())
            .await
    }

    /// Refresh the authenticated Session with its current token.
    ///
    /// # Errors
    ///
    /// Rejects anonymous Sessions and propagates crypto/transport errors.
    pub async fn login_token(&self) -> Result<ApiResponse<Value>, Error> {
        self.call_raw(EndpointId::LoginToken, serde_json::json!({}))
            .await
    }

    /// List devices associated with the authenticated account.
    ///
    /// # Errors
    ///
    /// Rejects anonymous Sessions and propagates crypto/transport errors.
    pub async fn login_device(&self) -> Result<ApiResponse<Value>, Error> {
        self.call_raw(EndpointId::LoginDevice, serde_json::json!({}))
            .await
    }

    /// Fetch the authenticated user's profile.
    ///
    /// # Errors
    ///
    /// Rejects anonymous Sessions and propagates crypto/transport errors.
    pub async fn user_detail(&self) -> Result<ApiResponse<Value>, Error> {
        self.call_raw(EndpointId::UserDetail, serde_json::json!({}))
            .await
    }

    /// Fetch VIP state for the authenticated Session.
    ///
    /// # Errors
    ///
    /// Returns an argument error for an anonymous Session and otherwise
    /// propagates errors from [`Self::call_raw`].
    pub async fn user_vip_detail(&self) -> Result<ApiResponse<Value>, Error> {
        self.call_raw(EndpointId::UserVipDetail, serde_json::json!({}))
            .await
    }

    /// Fetch created and collected playlists for the authenticated Session.
    ///
    /// # Errors
    ///
    /// Returns an argument error for an anonymous Session and otherwise
    /// propagates errors from [`Self::call_raw`].
    pub async fn user_playlist(
        &self,
        request: UserPlaylistRequest,
    ) -> Result<ApiResponse<Value>, Error> {
        self.call_raw(EndpointId::UserPlaylist, request.into_params())
            .await
    }

    fn merge_response_body_session(&self, endpoint: EndpointId, body: &Value) {
        let should_merge = match endpoint {
            EndpointId::LoginQrCheck => {
                body.pointer("/data/status").and_then(Value::as_i64) == Some(4)
            }
            EndpointId::LoginCellphone | EndpointId::LoginToken | EndpointId::RegisterDev => {
                body.get("status").and_then(Value::as_i64) == Some(1)
            }
            _ => false,
        };
        if !should_merge {
            return;
        }

        let token = body
            .pointer("/data/token")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty());
        let user_id = body.pointer("/data/userid").and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|value| value.parse().ok()))
        });
        let dfid = body
            .pointer("/data/dfid")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty());
        if token.is_none() && user_id.is_none() && dfid.is_none() {
            return;
        }

        let mut session = self
            .session
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(token) = token {
            session.token = Some(token.to_owned());
        }
        if let Some(user_id) = user_id {
            session.user_id = Some(user_id);
        }
        if let Some(dfid) = dfid {
            session.dfid = Some(dfid.to_owned());
        }
        for key in ["t1", "vip_type", "vip_token"] {
            if let Some(value) = body.pointer(&format!("/data/{key}")) {
                let value = value
                    .as_str()
                    .map_or_else(|| value.to_string(), ToOwned::to_owned);
                session.extra_cookies.insert(key.into(), value);
            }
        }
    }

    fn merge_response_cookies(&self, set_cookies: &[String]) {
        let mut session = self
            .session
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for header in set_cookies {
            for (name, value) in cookie::parse(header) {
                match name.as_str() {
                    "token" => session.token = Some(value),
                    "userid" => session.user_id = value.parse().ok(),
                    "dfid" => session.dfid = Some(value),
                    "KUGOU_API_MID" => session.mid = value,
                    "KUGOU_API_GUID" => session.guid = value,
                    "KUGOU_API_DEV" => session.dev = value,
                    "KUGOU_API_MAC" => session.mac = value,
                    "KUGOU_API_WEBGL" => session.webgl = Some(value),
                    _ => {
                        session.extra_cookies.insert(name, value);
                    }
                }
            }
        }
    }
}
