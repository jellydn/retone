//! Local AI: an OpenAI-compatible endpoint (Ollama, LM Studio, llama.cpp's llama-server) on this
//! Mac, or, after the user
//! turns it on, on a private network address (LAN or Tailscale).
//!
//! Only loopback and private addresses are accepted. The check runs in the HTTP client's
//! resolver, on the addresses it then connects to, so a host name cannot resolve to a public
//! address after the check. No proxy and no redirects, so the text cannot be sent on elsewhere.
//! An optional API key (llama-server `--api-key`) is sent as a Bearer token; it lives in the
//! Keychain, never in prefs. Retone stores no text (the server may log on its side).

use super::{Cancel, DEADLINE, ErrorKind, Failure, Progress, Retry, answer_cap};
use crate::i18n::Key;
use crate::styles::{self, Style};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::net::IpAddr;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

pub const OLLAMA: &str = "http://127.0.0.1:11434/v1";
pub const LM_STUDIO: &str = "http://127.0.0.1:1234/v1";
/// llama.cpp's `llama-server`: one loaded model, whose ID is often the GGUF file path; it
/// ignores the model name in requests.
pub const LLAMA_CPP: &str = "http://127.0.0.1:8080/v1";
/// Llama.app (llama.app), the menu-bar app from the llama.cpp team: its llama.cpp router lists
/// every installed model and loads the one a request names.
pub const LLAMA_APP: &str = "http://127.0.0.1:9931/v1";

/// A model that did well in `scripts/model-bench.sh`. `id` is its Hugging Face GGUF ID, which
/// Llama.app and llama-server load; `why` is the locale key of why it is recommended.
pub struct Recommended {
    pub name: &'static str,
    pub id: &'static str,
    pub file_gb: f32,
    pub why: Key,
}

/// The top 3 of bench/results/2026-11-27-thinking-off.md: fastest, smallest, best quality.
pub const RECOMMENDED: [Recommended; 3] = [
    Recommended {
        name: "Qwen2.5 3B Instruct",
        id: "Qwen/Qwen2.5-3B-Instruct-GGUF:Q4_K_M",
        file_gb: 2.1,
        why: key!("settings.recommended.fastest"),
    },
    Recommended {
        name: "Llama 3.2 3B Instruct",
        id: "bartowski/Llama-3.2-3B-Instruct-GGUF:Q4_K_M",
        file_gb: 2.0,
        why: key!("settings.recommended.smallest"),
    },
    Recommended {
        name: "Qwen2.5 7B Instruct",
        id: "Qwen/Qwen2.5-7B-Instruct-GGUF:Q4_K_M",
        file_gb: 4.7,
        why: key!("settings.recommended.quality"),
    },
];

/// The ID the server at `endpoint` knows the model by: Ollama pulls a Hugging Face GGUF as
/// `hf.co/ID`.
pub fn recommended_id(model: &Recommended, endpoint: &str) -> String {
    let ollama = endpoint.trim_end_matches('/').ends_with(":11434/v1");
    if ollama { format!("hf.co/{}", model.id) } else { model.id.to_string() }
}
/// Low, so a rewrite stays close to the text and the same text gives about the same answer.
const TEMPERATURE: f64 = 0.2;
/// A Retry asks for another answer: at the low temperature with the same prompt, llama-server
/// gives the same one again.
const RETRY_TEMPERATURE: f64 = 0.8;

/// Largest response body read, far above any capped answer; protects against a broken server.
const BODY_LIMIT: u64 = 1024 * 1024;

/// No reply by then: most often the server is loading the model, and the popup says so.
const SLOW_START: Duration = if cfg!(test) { Duration::from_millis(100) } else { Duration::from_secs(5) };
/// No reply by then: ask the server whether it loads the model at all. A healthy cold load of
/// Gemma 4 26B-A4B through Llama.app reported "loading" for 18 s; a router that could not start
/// its model reported "unloaded" and kept the request open until the deadline.
const LOAD_CHECK: Duration = if cfg!(test) { Duration::from_millis(300) } else { Duration::from_secs(15) };
/// The status check must not use up the rewrite's own deadline.
const STATUS_TIMEOUT: Duration = Duration::from_secs(3);

/// The API key for one request. Debug never prints it, so it cannot end up in a log line.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(pub String);

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ApiKey(***)")
    }
}

/// What a host is before any name lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Host {
    Loopback,
    Private,
    Public,
    /// A host name other than `localhost`: decided when the resolver looks it up.
    Name,
}

/// Splits `http(s)://host[:port]/path` and returns the authority and the host (IPv6 without
/// brackets). Err for anything Retone does not send to.
fn authority(url: &str) -> Result<(&str, &str), String> {
    let Some(rest) = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://")) else {
        return Err(t!("local.scheme").into());
    };
    let authority = rest.split('/').next().unwrap_or_default();
    // `http://127.0.0.1@example.com` would send the text to example.com.
    if authority.contains('@') {
        return Err(t!("local.user_name").into());
    }
    // IPv6 hosts are bracketed: `[::1]:8080`.
    let (host, port) = match authority.strip_prefix('[') {
        Some(v6) => match v6.split_once(']') {
            Some((host, after)) => (host, after.strip_prefix(':')),
            None => ("", None),
        },
        None => match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        },
    };
    let port_ok = port.is_none_or(|port| port.parse::<u16>().is_ok());
    let name_ok = !host.is_empty()
        && !host.starts_with(['-', '.'])
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'));
    if !port_ok || !name_ok {
        return Err(t!("local.invalid").into());
    }
    Ok((authority, host))
}

fn classify(host: &str) -> Host {
    if host.eq_ignore_ascii_case("localhost") {
        return Host::Loopback;
    }
    match host.parse::<IpAddr>() {
        Ok(ip) if ip.to_canonical().is_loopback() => Host::Loopback,
        Ok(ip) if is_private(ip) => Host::Private,
        Ok(_) => Host::Public,
        Err(_) if host.contains(':') => Host::Public,
        Err(_) => Host::Name,
    }
}

/// Private network ranges: RFC 1918, link-local, the CGNAT range Tailscale uses (100.64/10),
/// and IPv6 unique local (includes Tailscale's fd7a:115c:a1e0::/48) and link-local.
fn is_private(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_private() || v4.is_link_local() || (a == 100 && (b & 0xc0) == 64)
        }
        IpAddr::V6(v6) => v6.is_unique_local() || v6.is_unicast_link_local(),
    }
}

/// Whether the resolver may connect to `ip` for an endpoint whose host is loopback (only
/// loopback then) or not (loopback or private).
fn allowed(ip: IpAddr, loopback_only: bool) -> bool {
    let ip = ip.to_canonical();
    ip.is_loopback() || (!loopback_only && is_private(ip))
}

/// Checks a base URL such as `http://127.0.0.1:11434/v1` and returns it without a trailing `/`.
/// Addresses outside this Mac need `allow_network`, the user's opt-in.
pub fn validate_endpoint(url: &str, allow_network: bool) -> Result<String, String> {
    let url = url.trim().trim_end_matches('/');
    let (_, host) = authority(url)?;
    match classify(host) {
        Host::Loopback => Ok(url.to_string()),
        Host::Public => Err(t!("local.public").into()),
        Host::Private | Host::Name if allow_network => Ok(url.to_string()),
        Host::Private | Host::Name => Err(t!("local.needs_network").into()),
    }
}

/// The `host:port` of an endpoint outside this Mac, for the consent key and question; None for
/// loopback.
pub fn network_host(endpoint: &str) -> Option<&str> {
    let (authority, host) = authority(endpoint).ok()?;
    (classify(host) != Host::Loopback).then_some(authority)
}

/// Refuses a lookup unless every address it returns is allowed, so the connection can only go
/// to an address that passed the check.
#[derive(Debug)]
struct PrivateOnly {
    loopback_only: bool,
}

impl Resolver for PrivateOnly {
    fn resolve(&self, uri: &Uri, config: &Config, timeout: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let addrs = DefaultResolver::default().resolve(uri, config, timeout)?;
        if addrs.iter().all(|addr| allowed(addr.ip(), self.loopback_only)) {
            Ok(addrs)
        } else {
            Err(ureq::Error::Other(t!("local.not_private").into()))
        }
    }
}

fn agent(endpoint: &str) -> ureq::Agent {
    let loopback_only = network_host(endpoint).is_none();
    // The macOS trust store, so a LAN server with a certificate from the user's own CA works.
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(DEADLINE))
        .http_status_as_error(false)
        .proxy(None)
        .max_redirects(0)
        .tls_config(tls)
        .build();
    ureq::Agent::with_parts(config, DefaultConnector::default(), PrivateOnly { loopback_only })
}

/// Model IDs from `GET /models`, for the exact-ID picker in Settings.
pub fn list_models(endpoint: &str, allow_network: bool, key: Option<&ApiKey>) -> Result<Vec<String>, String> {
    let endpoint = validate_endpoint(endpoint, allow_network)?;
    let mut request = agent(&endpoint).get(format!("{endpoint}/models"));
    if let Some(ApiKey(key)) = key {
        request = request.header("Authorization", format!("Bearer {key}"));
    }
    let mut response = request.call().map_err(|e| unreachable_failure(&e).message)?;
    let status = response.status();
    let body: Value =
        response.body_mut().with_config().limit(BODY_LIMIT).read_json().map_err(|_| bad_answer().message)?;
    if !status.is_success() {
        return Err(status_message(status, &body));
    }
    let models = body["data"].as_array().ok_or_else(|| bad_answer().message)?;
    Ok(models.iter().filter_map(|model| model["id"].as_str().map(str::to_string)).collect())
}

/// One rewrite, streamed: `on_progress` gets `Waiting` when the server is slow to answer, then all
/// text so far after each chunk. A cancel stops the wait and the reading at the next chunk. A
/// server that ignores `stream` and sends one JSON answer still works.
// Each argument is one input of this request; a struct for them would be built in one place only.
#[allow(clippy::too_many_arguments)]
pub fn rewrite(
    endpoint: &str,
    model: &str,
    key: Option<&ApiKey>,
    style: &Style,
    text: &str,
    retry: Option<&Retry>,
    cancel: &Cancel,
    on_progress: &dyn Fn(Progress),
) -> Result<String, Failure> {
    // The opt-in was checked when the provider was built from the saved settings; this check
    // still refuses public addresses, and the resolver checks the addresses themselves.
    let endpoint = validate_endpoint(endpoint, true).map_err(|error| Failure::new(ErrorKind::Setup, error))?;
    let prompt = styles::build(style, text, retry.and_then(|retry| retry.previous.as_deref()));
    let mut body = json!({
        "model": model,
        "stream": true,
        "temperature": TEMPERATURE,
        // A model that thinks first took 5 to 50 s a rewrite, and Retone shows only the answer.
        // llama-server and Ollama turn thinking off for "none"; other servers ignore it.
        "reasoning_effort": "none",
        // LFM 2.5 24B-A2B ignores "none" and thought for 6 to 18 s; llama-server stops it with a
        // zero budget. Other servers ignore the field.
        "thinking_budget_tokens": 0,
        "messages": messages(&prompt),
    });
    if retry.is_some() {
        body["temperature"] = json!(RETRY_TEMPERATURE);
        // llama-server and Ollama read `seed`; a new one each time, so two retries differ too.
        body["seed"] = json!(new_seed());
    }
    let agent = agent(&endpoint);
    let auth = key.map(|ApiKey(key)| format!("Bearer {key}"));
    // On its own thread, so this one can check a slow server and see a cancel while it waits for
    // the reply. A thread left behind ends at the agent's deadline.
    let (reply, replied) = mpsc::channel();
    let (sender, url, header) = (agent.clone(), format!("{endpoint}/chat/completions"), auth.clone());
    std::thread::spawn(move || {
        let mut request = sender.post(url);
        if let Some(header) = header {
            request = request.header("Authorization", header);
        }
        reply.send(request.send_json(&body)).ok();
    });
    let started = rune_core::time::now();
    let (mut told, mut checked) = (false, false);
    let mut response = loop {
        match replied.recv_timeout(Duration::from_millis(100)) {
            Ok(result) => break result.map_err(|e| unreachable_failure(&e))?,
            Err(RecvTimeoutError::Disconnected) => return Err(Failure::new(ErrorKind::Other, t!("local.failed"))),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if cancel.is_cancelled() {
            return Err(Failure::cancelled());
        }
        let waited = started.elapsed();
        if !told && waited >= SLOW_START {
            told = true;
            on_progress(Progress::Waiting);
        }
        if !checked && waited >= LOAD_CHECK {
            checked = true;
            if model_status(&agent, &endpoint, model, auth.as_deref()).as_deref() == Some("unloaded") {
                return Err(Failure::new(ErrorKind::Unreachable, t!("local.not_loading")));
            }
        }
    };
    let status = response.status();
    let streamed = response.body().mime_type() == Some("text/event-stream");
    if !status.is_success() || !streamed {
        let body = response.body_mut().with_config().limit(BODY_LIMIT).read_json::<Value>();
        if !status.is_success() {
            // A proxy or server can send an HTML error page; the status still says what to fix.
            return Err(status_failure(status, &body.unwrap_or(Value::Null)));
        }
        let body = body.map_err(|_| bad_answer())?;
        let answer = body["choices"][0]["message"]["content"].as_str().ok_or_else(bad_answer)?;
        return finish(answer, text);
    }
    let reader = BufReader::new(response.body_mut().with_config().limit(BODY_LIMIT).reader());
    let mut answer = String::new();
    for line in reader.lines() {
        if cancel.is_cancelled() {
            return Err(Failure::cancelled());
        }
        let line = line.map_err(|_| Failure::new(ErrorKind::Unreachable, t!("local.stopped")))?;
        // Other lines are SSE comments, event names or blank separators.
        let Some(data) = line.strip_prefix("data:").map(str::trim) else { continue };
        if data == "[DONE]" {
            break;
        }
        let chunk: Value = serde_json::from_str(data).map_err(|_| bad_answer())?;
        if chunk.get("error").is_some() {
            return Err(status_failure(status, &chunk));
        }
        if let Some(delta) = chunk["choices"][0]["delta"]["content"].as_str() {
            answer.push_str(delta);
            // Stop a runaway model early instead of after the whole answer arrived.
            if answer.chars().count() > answer_cap(text) {
                return Err(Failure::too_long(styles::clean_answer(&answer)));
            }
            on_progress(Progress::Text(&answer));
        }
    }
    finish(&answer, text)
}

/// The model's state as llama-server's router (Llama.app) reports it in `/models`, such as
/// "loading" or "unloaded". Other servers report none, and keep the full deadline.
fn model_status(agent: &ureq::Agent, endpoint: &str, model: &str, auth: Option<&str>) -> Option<String> {
    let mut request = agent.get(format!("{endpoint}/models")).config().timeout_global(Some(STATUS_TIMEOUT)).build();
    if let Some(auth) = auth {
        request = request.header("Authorization", auth);
    }
    let mut response = request.call().ok()?;
    let body: Value = response.body_mut().with_config().limit(BODY_LIMIT).read_json().ok()?;
    let entry = body["data"].as_array()?.iter().find(|entry| entry["id"] == model)?;
    let status = &entry["status"];
    status["value"].as_str().or(status.as_str()).map(str::to_string)
}

fn finish(answer: &str, text: &str) -> Result<String, Failure> {
    let answer = styles::clean_answer(answer);
    if answer.chars().count() > answer_cap(text) {
        return Err(Failure::too_long(answer));
    }
    Ok(answer)
}

/// A seed that differs between retries. Not for security: it only picks another sample.
fn new_seed() -> u32 {
    let nanos = rune_core::time::system_now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    nanos ^ std::process::id()
}

/// System, then the style's example as an earlier user/assistant turn, then the real text. Ollama
/// and llama-server both accept this order.
fn messages(prompt: &styles::Prompt) -> Value {
    let mut messages = vec![json!({ "role": "system", "content": prompt.system })];
    if let Some((input, answer)) = &prompt.example {
        messages.push(json!({ "role": "user", "content": input }));
        messages.push(json!({ "role": "assistant", "content": answer }));
    }
    messages.push(json!({ "role": "user", "content": prompt.user }));
    Value::Array(messages)
}

/// The server's own message is short and names the model problem (llama-server: "Loading model"
/// while it starts); it should not echo the text, and `Provider::rewrite` redacts it anyway.
fn status_message(status: ureq::http::StatusCode, body: &Value) -> String {
    if status.as_u16() == 401 {
        return t!("local.unauthorized").into();
    }
    let detail = body["error"]["message"].as_str().or(body["error"].as_str()).unwrap_or(t!("provider.no_details"));
    t!("local.status", status = status, detail = detail)
}

/// A wrong API key is fixed in Settings; another status (such as "Loading model") may pass.
fn status_failure(status: ureq::http::StatusCode, body: &Value) -> Failure {
    let kind = if status.as_u16() == 401 { ErrorKind::Setup } else { ErrorKind::Other };
    Failure::new(kind, status_message(status, body))
}

/// A model ID for display: llama-server reports the GGUF file path, so only its file name is
/// shown. Other IDs stay whole, as `hf.co/user/model:q4` (Ollama) names a different model.
pub fn short_model_name(model: &str) -> &str {
    if !model.starts_with('/') {
        return model;
    }
    model.rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or(model)
}

fn unreachable_failure(error: &ureq::Error) -> Failure {
    match error {
        ureq::Error::Timeout(_) => {
            Failure::new(ErrorKind::Timeout, t!("provider.timeout", seconds = DEADLINE.as_secs()))
        }
        ureq::Error::ConnectionFailed | ureq::Error::Io(_) | ureq::Error::HostNotFound => {
            Failure::new(ErrorKind::Unreachable, t!("local.unreachable"))
        }
        ureq::Error::Other(_) => Failure::new(ErrorKind::Setup, t!("local.not_private")),
        ureq::Error::NativeTls(_) | ureq::Error::Tls(_) => Failure::new(ErrorKind::Setup, t!("local.tls")),
        _ => Failure::new(ErrorKind::Other, t!("local.failed")),
    }
}

fn bad_answer() -> Failure {
    Failure::new(ErrorKind::Other, t!("local.bad_answer"))
}

#[cfg(test)]
#[path = "local_tests.rs"]
mod tests;
