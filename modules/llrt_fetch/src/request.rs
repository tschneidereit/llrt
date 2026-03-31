// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0
use std::sync::RwLock;

#[cfg(not(feature = "wasm-http"))]
use llrt_abort::AbortSignal;
#[cfg(not(feature = "wasm-http"))]
use llrt_http::Agent;
use llrt_json::parse::json_parse;
use llrt_url::{url_class::URL, url_search_params::URLSearchParams};
use llrt_utils::{bytes::ObjectBytes, object::ObjectExt, result::ResultExt};
use rquickjs::{
    atom::PredefinedAtom, class::Trace, function::Opt, ArrayBuffer, Class, Ctx, Exception, FromJs,
    IntoJs, Null, Object, Result, TypedArray, Value,
};

use super::{
    headers::{Headers, HeadersGuard, HEADERS_KEY_CONTENT_TYPE},
    strip_bom, Blob, FormData, MIME_TYPE_FORM_DATA, MIME_TYPE_FORM_URLENCODED,
    MIME_TYPE_OCTET_STREAM, MIME_TYPE_TEXT,
};

#[derive(Clone, Default, PartialEq)]
pub enum RequestMode {
    #[default]
    Cors,
    NoCors,
    SameOrigin,
    Navigate,
}

impl TryFrom<String> for RequestMode {
    type Error = String;

    fn try_from(s: String) -> std::result::Result<Self, Self::Error> {
        Ok(match s.to_ascii_lowercase().as_str() {
            "cors" => RequestMode::Cors,
            "no-cors" => RequestMode::NoCors,
            "same-origin" => RequestMode::SameOrigin,
            "navigate" => RequestMode::Navigate,
            _ => return Err(["Invalid requrest mode: ", s.as_str()].concat()),
        })
    }
}

impl RequestMode {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Cors => "cors",
            Self::NoCors => "no-cors",
            Self::SameOrigin => "same-origin",
            Self::Navigate => "navigate",
        }
    }
}

#[allow(dead_code)]
#[derive(rquickjs::JsLifetime)]
enum BodyVariant<'js> {
    Provided(Option<Value<'js>>),
    Empty,
}

#[rquickjs::class]
#[derive(rquickjs::JsLifetime)]
pub struct Request<'js> {
    url: String,
    method: String,
    cache: String,
    headers: Option<Class<'js, Headers>>,
    body: RwLock<BodyVariant<'js>>,
    #[cfg(not(feature = "wasm-http"))]
    signal: Option<Class<'js, AbortSignal<'js>>>,
    mode: RequestMode,
    keepalive: bool,
    #[cfg(not(feature = "wasm-http"))]
    agent: Option<Class<'js, Agent>>,
}

fn validate_request_url<'js>(ctx: &Ctx<'js>, url: &str) -> Result<()> {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://:") || lower.starts_with("https://:") {
        return Err(Exception::throw_type(ctx, "Invalid URL"));
    }

    if let Some(scheme_idx) = lower.find("://") {
        let after_scheme = &url[scheme_idx + 3..];
        let authority = after_scheme.split('/').next().unwrap_or(after_scheme);
        if let Some(at_idx) = authority.rfind('@') {
            let userinfo = &authority[..at_idx];
            if userinfo.contains(':') || !userinfo.is_empty() {
                return Err(Exception::throw_type(ctx, "Input URL has credentials"));
            }
        }
    }

    Ok(())
}

fn is_http_method_token(method: &str) -> bool {
    !method.is_empty()
        && method.bytes().all(|byte| {
            matches!(byte,
                b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' |
                b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~' |
                b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z'
            )
        })
}

fn is_simple_method(method: &str) -> bool {
    matches!(method, "GET" | "HEAD" | "POST")
}

impl<'js> Trace<'js> for Request<'js> {
    fn trace<'a>(&self, tracer: rquickjs::class::Tracer<'a, 'js>) {
        if let Some(headers) = &self.headers {
            headers.trace(tracer);
        }
        let body = self.body.read().unwrap();
        let body = &*body;
        if let BodyVariant::Provided(Some(body)) = body {
            body.trace(tracer);
        }
        #[cfg(not(feature = "wasm-http"))]
        if let Some(signal) = &self.signal {
            signal.trace(tracer);
        }
    }
}

#[rquickjs::methods(rename_all = "camelCase")]
impl<'js> Request<'js> {
    #[qjs(constructor)]
    pub fn new(ctx: Ctx<'js>, input: Value<'js>, options: Opt<Value<'js>>) -> Result<Self> {
        let mut request = Self {
            url: "".into(),
            method: "GET".into(),
            cache: "default".into(),
            headers: None,
            body: RwLock::new(BodyVariant::Empty),
            #[cfg(not(feature = "wasm-http"))]
            signal: None,
            mode: RequestMode::Cors,
            keepalive: false,
            #[cfg(not(feature = "wasm-http"))]
            agent: None,
        };

        if input.is_string() {
            request.url = input.get()?;
        } else if let Ok(url) = URL::from_js(&ctx, input.clone()) {
            request.url = url.to_string();
        } else if input.is_object() {
            assign_request(&mut request, ctx.clone(), unsafe {
                input.as_object().unwrap_unchecked()
            })?;
        }
        if let Some(options) = options.0 {
            if let Some(obj) = options.as_object() {
                assign_request(&mut request, ctx.clone(), obj)?;
            }
        }
        if request.headers.is_none() {
            let guard = if request.mode == RequestMode::NoCors {
                HeadersGuard::RequestNoCors
            } else {
                HeadersGuard::Request
            };
            let headers = Headers::from_value(&ctx, Null.into_js(&ctx)?, guard)?;
            let headers = Class::instance(ctx.clone(), headers)?;
            request.headers = Some(headers);
        }

        validate_request_url(&ctx, &request.url)?;

        Ok(request)
    }

    #[qjs(get)]
    fn url(&self) -> String {
        self.url.clone()
    }

    #[qjs(get)]
    fn method(&self) -> String {
        self.method.clone()
    }

    #[qjs(get)]
    fn headers(&self) -> Option<Class<'js, Headers>> {
        self.headers.clone()
    }

    #[qjs(get, rename = PredefinedAtom::SymbolToStringTag)]
    pub fn to_string_tag(&self) -> &'static str {
        stringify!(Request)
    }

    //TODO should implement readable stream
    #[qjs(get)]
    fn body(&self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        let body = self.body.read().unwrap();
        let body = &*body;
        match body {
            BodyVariant::Provided(value) => value.into_js(&ctx),
            BodyVariant::Empty => Null.into_js(&ctx),
        }
    }

    #[qjs(get)]
    fn keepalive(&self) -> bool {
        self.keepalive
    }

    #[qjs(get)]
    fn signal(&self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        #[cfg(not(feature = "wasm-http"))]
        {
            if let Some(signal) = &self.signal {
                return Ok(signal.clone().into_value());
            }
        }
        rquickjs::Null.into_js(&ctx)
    }

    #[qjs(get)]
    fn body_used(&self) -> bool {
        let body = self.body.read().unwrap();
        let body = &*body;
        match body {
            BodyVariant::Provided(value) => value.is_none(),
            BodyVariant::Empty => false,
        }
    }

    #[qjs(get)]
    fn mode(&self) -> &str {
        self.mode.as_str()
    }

    #[qjs(get)]
    fn destination(&self) -> &'static str {
        ""
    }

    #[qjs(get)]
    fn referrer(&self) -> &'static str {
        "about:client"
    }

    #[qjs(get, rename = "referrerPolicy")]
    fn referrer_policy(&self) -> &'static str {
        ""
    }

    #[qjs(get)]
    fn cache(&self) -> String {
        self.cache.clone()
    }

    #[qjs(get)]
    fn credentials(&self) -> &'static str {
        "same-origin"
    }

    #[qjs(get)]
    fn redirect(&self) -> &'static str {
        "follow"
    }

    #[qjs(get)]
    fn duplex(&self) -> &'static str {
        "half"
    }

    #[qjs(get)]
    fn integrity(&self) -> &'static str {
        ""
    }

    #[qjs(get, rename = "isReloadNavigation")]
    fn is_reload_navigation(&self) -> bool {
        false
    }

    #[qjs(get, rename = "isHistoryNavigation")]
    fn is_history_navigation(&self) -> bool {
        false
    }

    #[qjs(get)]
    fn agent(&self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        #[cfg(not(feature = "wasm-http"))]
        {
            if let Some(agent) = &self.agent {
                return Ok(agent.clone().into_value());
            }
        }
        rquickjs::Null.into_js(&ctx)
    }

    pub async fn text(&mut self, ctx: Ctx<'js>) -> Result<String> {
        if let Some(bytes) = self.take_bytes(&ctx).await? {
            return Ok(String::from_utf8_lossy(&strip_bom(bytes)).to_string());
        }
        Ok("".into())
    }

    pub async fn json(&mut self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        if let Some(bytes) = self.take_bytes(&ctx).await? {
            return json_parse(&ctx, strip_bom(bytes));
        }
        Err(Exception::throw_syntax(&ctx, "JSON input is empty"))
    }

    async fn array_buffer(&mut self, ctx: Ctx<'js>) -> Result<ArrayBuffer<'js>> {
        if let Some(bytes) = self.take_bytes(&ctx).await? {
            return ArrayBuffer::new(ctx, bytes);
        }
        ArrayBuffer::new(ctx, Vec::<u8>::new())
    }

    async fn bytes(&mut self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        if let Some(bytes) = self.take_bytes(&ctx).await? {
            return TypedArray::new(ctx, bytes).map(|m| m.into_value());
        }
        TypedArray::new(ctx, Vec::<u8>::new()).map(|m| m.into_value())
    }

    async fn blob(&mut self, ctx: Ctx<'js>) -> Result<Blob> {
        let mime_type = self.get_header_value(&ctx, HEADERS_KEY_CONTENT_TYPE)?;

        if let Some(bytes) = self.take_bytes(&ctx).await? {
            return Ok(Blob::from_bytes(bytes, mime_type));
        }
        Ok(Blob::from_bytes(Vec::<u8>::new(), mime_type))
    }

    async fn form_data(&self, ctx: Ctx<'js>) -> Result<FormData> {
        let mime_type = self
            .get_header_value(&ctx, HEADERS_KEY_CONTENT_TYPE)?
            .unwrap_or(MIME_TYPE_OCTET_STREAM.into());
        let mime_lower = mime_type.to_ascii_lowercase();

        if mime_lower.starts_with("application/x-www-form-urlencoded") {
            let form_data = FormData::default();
            if let Some(bytes) = self.take_bytes(&ctx).await? {
                for (name, value) in url::form_urlencoded::parse(&bytes).into_owned() {
                    form_data.append(ctx.clone(), name, value.into_js(&ctx)?)?;
                }
            }
            return Ok(form_data);
        }

        if !mime_lower.starts_with("multipart/form-data") {
            return Err(Exception::throw_type(
                &ctx,
                "Content-Type was not one of multipart/form-data",
            ));
        }

        if let Some(bytes) = self.take_bytes(&ctx).await? {
            let form_data = FormData::from_multipart_bytes(&ctx, &mime_type, bytes)?;
            return Ok(form_data);
        }
        Err(Exception::throw_type(
            &ctx,
            "Failed to parse multipart form data",
        ))
    }

    fn clone(&mut self, ctx: Ctx<'js>) -> Result<Self> {
        let headers = if let Some(headers) = &self.headers {
            Some(Class::<Headers>::instance(
                ctx.clone(),
                headers.borrow().clone(),
            )?)
        } else {
            None
        };

        //not async so should not block
        let body = self.body.read().unwrap();
        let body = &*body;
        let body = match body {
            BodyVariant::Provided(provided) => BodyVariant::Provided(provided.clone()),
            BodyVariant::Empty => BodyVariant::Empty,
        };

        Ok(Self {
            url: self.url.clone(),
            method: self.method.clone(),
            cache: self.cache.clone(),
            headers,
            body: RwLock::new(body),
            #[cfg(not(feature = "wasm-http"))]
            signal: self.signal.clone(),
            mode: self.mode.clone(),
            keepalive: self.keepalive,
            #[cfg(not(feature = "wasm-http"))]
            agent: self.agent.clone(),
        })
    }
}

impl<'js> Request<'js> {
    #[allow(clippy::await_holding_lock)] //clippy complains about guard being held across await points but we drop the guard before awaiting
    #[allow(clippy::readonly_write_lock)] //clippy complains about lock being read only but we mutate the value
    async fn take_bytes(&self, ctx: &Ctx<'js>) -> Result<Option<Vec<u8>>> {
        let mut body_guard = self.body.write().unwrap();
        let body = &mut *body_guard;
        let bytes = match body {
            BodyVariant::Provided(provided) => {
                let provided = provided
                    .take()
                    .ok_or(Exception::throw_message(ctx, "Already read"))?;
                drop(body_guard);
                if let Some(blob) = provided.as_object().and_then(Class::<Blob>::from_object) {
                    let blob = blob.borrow();
                    blob.get_bytes()
                } else {
                    let bytes = ObjectBytes::from(ctx, &provided)?;
                    bytes.as_bytes(ctx)?.to_vec()
                }
            },
            BodyVariant::Empty => return Ok(None),
        };

        Ok(Some(bytes))
    }

    fn get_headers(&self, ctx: &Ctx<'js>) -> Result<Option<Headers>> {
        self.headers()
            .map(|headers| Headers::from_js(ctx, headers.into_value()))
            .transpose()
            .or_throw(ctx)
    }

    fn get_header_value(&self, ctx: &Ctx<'js>, key: &str) -> Result<Option<String>> {
        Ok(self.get_headers(ctx)?.and_then(|headers| {
            headers
                .iter()
                .find_map(|(k, v)| (k == key).then(|| v.to_string()))
        }))
    }
}

fn assign_request<'js>(request: &mut Request<'js>, ctx: Ctx<'js>, obj: &Object<'js>) -> Result<()> {
    if let Some(url) = obj.get_optional("url")? {
        request.url = url;
    }
    if let Some(method) = obj.get_optional::<_, String>("method")? {
        let method = method.to_ascii_uppercase();
        if !is_http_method_token(&method) {
            return Err(Exception::throw_type(&ctx, "Invalid HTTP method"));
        }
        if let "CONNECT" | "TRACE" | "TRACK" = method.as_str() {
            return Err(Exception::throw_type(&ctx, "This method is not allowed."));
        }
        request.method = method;
    }
    if let Some(mode) = obj.get_optional::<_, String>("mode")? {
        request.mode = mode
            .try_into()
            .map_err(|_| Exception::throw_type(&ctx, "Invalid request mode"))?;
        if request.mode == RequestMode::Navigate {
            return Err(Exception::throw_type(
                &ctx,
                "Failed to construct 'Request': mode 'navigate' is not valid for Request",
            ));
        }
    }
    if request.mode == RequestMode::NoCors && !is_simple_method(&request.method) {
        return Err(Exception::throw_type(
            &ctx,
            "Failed to construct 'Request': mode 'no-cors' disallows non-simple methods",
        ));
    }
    if let Some(credentials) = obj.get_optional::<_, String>("credentials")? {
        if !matches!(credentials.as_str(), "omit" | "same-origin" | "include") {
            return Err(Exception::throw_type(
                &ctx,
                "Failed to construct 'Request': invalid credentials value",
            ));
        }
    }
    if let Some(redirect) = obj.get_optional::<_, String>("redirect")? {
        if !matches!(redirect.as_str(), "follow" | "error" | "manual") {
            return Err(Exception::throw_type(
                &ctx,
                "Failed to construct 'Request': invalid redirect value",
            ));
        }
    }
    if let Some(referrer_policy) = obj.get_optional::<_, String>("referrerPolicy")? {
        if !matches!(
            referrer_policy.as_str(),
            "" | "no-referrer" | "no-referrer-when-downgrade" | "same-origin" | "origin" | "strict-origin" | "origin-when-cross-origin" | "strict-origin-when-cross-origin" | "unsafe-url"
        ) {
            return Err(Exception::throw_type(
                &ctx,
                "Failed to construct 'Request': invalid referrerPolicy value",
            ));
        }
    }
    if let Some(referrer) = obj.get_optional::<_, String>("referrer")? {
        if !referrer.is_empty() && referrer != "about:client" {
            let _ = URL::from_str(ctx.clone(), &referrer)?;
        }
    }
    if let Some(cache) = obj.get_optional::<_, String>("cache")? {
        if !matches!(
            cache.as_str(),
            "default"
                | "no-store"
                | "reload"
                | "no-cache"
                | "force-cache"
                | "only-if-cached"
        ) {
            return Err(Exception::throw_type(
                &ctx,
                "Failed to construct 'Request': invalid cache value",
            ));
        }
        request.cache = cache;
    }
    if request.cache == "only-if-cached" && request.mode != RequestMode::SameOrigin {
        return Err(Exception::throw_type(
            &ctx,
            "Failed to construct 'Request': 'only-if-cached' requires 'same-origin' mode",
        ));
    }
    if let Some(keepalive) = obj.get_optional::<_, Value>("keepalive")? {
        request.keepalive = if let Some(b) = keepalive.as_bool() {
            b
        } else if let Some(n) = keepalive.as_number() {
            n != 0.0
        } else {
            false
        }
    }

    if let Some(window) = obj.get_optional::<_, Value>("window")? {
        if !window.is_null() && !window.is_undefined() {
            return Err(Exception::throw_type(
                &ctx,
                "Failed to construct 'Request': 'window' option must be null",
            ));
        }
    }

    if let Some(priority) = obj.get_optional::<_, String>("priority")? {
        if !matches!(priority.as_str(), "high" | "low" | "auto") {
            return Err(Exception::throw_type(
                &ctx,
                "Failed to construct 'Request': invalid priority value",
            ));
        }
    }

    if let Some(signal) = obj.get_optional::<_, Value>("signal")? {
        if !signal.is_undefined() && !signal.is_null() {
            #[cfg(not(feature = "wasm-http"))]
            {
                let signal = AbortSignal::from_js(&ctx, signal).map_err(|_| {
                    Exception::throw_type(
                        &ctx,
                        "Failed to construct 'Request': 'signal' property is not an AbortSignal",
                    )
                })?;
                request.signal = Some(Class::instance(ctx.clone(), signal)?);
            }
        }
    }

    let mut content_type: Option<String> = None;

    if let Some(body) = obj.get_optional::<_, Value>("body")? {
        if !body.is_undefined() && !body.is_null() {
            if let "GET" | "HEAD" = request.method.as_str() {
                return Err(Exception::throw_type(
                    &ctx,
                    "Failed to construct 'Request': Request with GET/HEAD method cannot have body.",
                ));
            }

            let body = if body.is_string() {
                content_type = Some(MIME_TYPE_TEXT.into());
                BodyVariant::Provided(Some(body))
            } else if let Some(obj) = body.as_object() {
                if let Some(blob) = Class::<Blob>::from_object(obj) {
                    let blob = blob.borrow();
                    if !blob.mime_type().is_empty() {
                        content_type = Some(blob.mime_type());
                    }
                    BodyVariant::Provided(Some(body))
                } else if let Some(fd) = Class::<FormData>::from_object(obj) {
                    let fd = fd.borrow();
                    let (multipart_body, boundary) = fd.to_multipart_bytes(&ctx)?;
                    content_type = Some([MIME_TYPE_FORM_DATA, &boundary].concat());
                    BodyVariant::Provided(Some(multipart_body.into_js(&ctx)?))
                } else if obj.instance_of::<URLSearchParams>() {
                    content_type = Some(MIME_TYPE_FORM_URLENCODED.into());
                    BodyVariant::Provided(Some(body))
                } else {
                    BodyVariant::Provided(Some(body))
                }
            } else {
                BodyVariant::Provided(Some(body))
            };

            if let BodyVariant::Provided(Some(value)) = &body {
                if let Some(stream_obj) = value.as_object() {
                    if stream_obj.contains_key("getReader")? {
                        let is_locked = stream_obj
                            .get_optional::<_, bool>("locked")?
                            .unwrap_or(false);
                        if is_locked {
                            return Err(Exception::throw_type(
                                &ctx,
                                "Failed to construct 'Request': stream body is locked",
                            ));
                        }
                        if request.keepalive {
                            return Err(Exception::throw_type(
                                &ctx,
                                "Failed to construct 'Request': keepalive cannot be used with stream body",
                            ));
                        }
                    }
                }
            }

            request.body = RwLock::new(body);
        }
    }

    let headers = {
        let guard = if request.mode == RequestMode::NoCors {
            HeadersGuard::RequestNoCors
        } else {
            HeadersGuard::Request
        };
        let mut headers = Headers::from_value(
            &ctx,
            obj.get_optional("headers")?
                .unwrap_or_else(|| Null.into_js(&ctx).unwrap()),
            guard,
        )?;

        for forbidden in [
            "accept-charset",
            "accept-encoding",
            "access-control-request-headers",
            "access-control-request-method",
            "connection",
            "content-length",
            "cookie",
            "cookie2",
            "date",
            "dnt",
            "expect",
            "host",
            "keep-alive",
            "origin",
            "referer",
            "te",
            "trailer",
            "transfer-encoding",
            "upgrade",
            "via",
            "set-cookie",
        ] {
            headers.delete(ctx.clone(), forbidden.to_string())?;
        }

        if !headers.has(ctx.clone(), HEADERS_KEY_CONTENT_TYPE.into())? {
            if let Some(value) = content_type {
                headers.set(
                    ctx.clone(),
                    HEADERS_KEY_CONTENT_TYPE.into(),
                    value.into_js(&ctx)?,
                )?;
            }
        }
        Class::instance(ctx, headers)?
    };
    request.headers = Some(headers);

    #[cfg(not(feature = "wasm-http"))]
    if let Some(agent_opt) = obj.get_optional("agent")? {
        request.agent = Some(agent_opt);
    }

    Ok(())
}
