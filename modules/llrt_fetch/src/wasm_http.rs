// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0
//
// WASI HTTP client implementation using wasip3::http::client::send
// This replaces hyper/rustls for the wasm32-wasip2 target.
//
// This module requires a wit-bindgen component model async task context to be
// active. When using the wasip3::cli::command::export! macro (cdylib entry
// point), this context is set up automatically by the exported async run().

use std::collections::BTreeMap;

use wasip3::http::{
    client as wasi_client,
    types::{
        Fields as WasiFields, Method as WasiMethod, Request as WasiRequest,
        Response as WasiResponse, Scheme as WasiScheme,
    },
};
use wasip3::{wit_future, wit_stream};

/// Result of a WASI HTTP request, containing simple types
/// that can be easily converted to a Response.
pub struct WasiHttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, Vec<u8>>,
    pub body: Vec<u8>,
}

/// Send an HTTP request via WASI HTTP.
///
/// Must be called from within a wit-bindgen async task context (e.g. inside
/// an async function exported via wasip3::cli::command::export!).
pub async fn send_request(
    method: &str,
    url: &str,
    headers: &[(String, Vec<u8>)],
    body: Option<&[u8]>,
) -> Result<WasiHttpResponse, String> {
    let parsed = url::Url::parse(url).map_err(|e| format!("Invalid URL: {e}"))?;

    let scheme = match parsed.scheme() {
        "http" => WasiScheme::Http,
        "https" => WasiScheme::Https,
        other => WasiScheme::Other(other.to_string()),
    };

    let authority = match parsed.port() {
        Some(port) => format!("{}:{}", parsed.host_str().unwrap_or(""), port),
        None => parsed.host_str().unwrap_or("").to_string(),
    };

    let path_with_query = match parsed.query() {
        Some(q) => format!("{}?{}", parsed.path(), q),
        None => parsed.path().to_string(),
    };

    let wasi_method = match method {
        "GET" => WasiMethod::Get,
        "POST" => WasiMethod::Post,
        "PUT" => WasiMethod::Put,
        "DELETE" => WasiMethod::Delete,
        "PATCH" => WasiMethod::Patch,
        "HEAD" => WasiMethod::Head,
        "CONNECT" => WasiMethod::Connect,
        "OPTIONS" => WasiMethod::Options,
        "TRACE" => WasiMethod::Trace,
        other => WasiMethod::Other(other.to_string()),
    };

    // Build headers
    let header_entries: Vec<(String, Vec<u8>)> = headers
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let wasi_headers =
        WasiFields::from_list(&header_entries).map_err(|e| format!("Header error: {e:?}"))?;

    // Build body stream
    let body_stream = if let Some(body_bytes) = body {
        let (mut body_tx, body_rx) = wit_stream::new::<u8>();
        let body_bytes = body_bytes.to_vec();
        wit_bindgen::spawn(async move {
            body_tx.write_all(body_bytes).await;
        });
        Some(body_rx)
    } else {
        None
    };

    // Build trailers future (no trailers - drop writer to send default)
    let (trailers_writer, trailers_reader) = wit_future::new(|| Ok(None));
    drop(trailers_writer);

    let (request, _request_result) =
        WasiRequest::new(wasi_headers, body_stream, trailers_reader, None);

    request
        .set_method(&wasi_method)
        .map_err(|()| "Failed to set method".to_string())?;
    request
        .set_scheme(Some(&scheme))
        .map_err(|()| "Failed to set scheme".to_string())?;
    request
        .set_authority(Some(&authority))
        .map_err(|()| "Failed to set authority".to_string())?;
    request
        .set_path_with_query(Some(&path_with_query))
        .map_err(|()| "Failed to set path".to_string())?;

    // Send the request
    let response = wasi_client::send(request)
        .await
        .map_err(|e| format!("HTTP error: {e:?}"))?;

    // Read response metadata
    let status = response.get_status_code();
    let resp_headers = response.get_headers();
    let header_list = resp_headers.copy_all();

    let mut headers_map = BTreeMap::new();
    for (name, value) in header_list {
        headers_map.insert(name, value);
    }

    // Read response body
    let (result_writer, result_reader) = wit_future::new(|| Ok(()));
    let (body_stream, _trailers_future) =
        WasiResponse::consume_body(response, result_reader);

    let body_bytes: Vec<u8> = body_stream.collect().await;

    drop(result_writer);

    Ok(WasiHttpResponse {
        status,
        headers: headers_map,
        body: body_bytes,
    })
}
