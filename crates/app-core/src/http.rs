//! Sends `client-core` requests to the server over HTTPS.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use client_core::{Method, Request, Response};

use crate::error::AppError;

/// The server's origin. It is also the server identity bound into every
/// login, so it never changes at run time.
pub const ORIGIN: &str = "https://api.blackboxus.workers.dev";

/// The platform named in the User-Agent.
const fn platform() -> &'static str {
    if cfg!(target_os = "android") {
        "Android"
    } else if cfg!(target_os = "ios") {
        "iPhone"
    } else if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "Mac"
    } else {
        "Linux"
    }
}

/// Largest answer read from the server.
const MAX_BODY: u64 = 4 << 20;

/// Largest answer to a batch: up to 2 MiB of answers plus the last one
/// (spec section 12.7), with room for the JSON around them.
const MAX_BATCH_BODY: u64 = 8 << 20;

/// Sends one request and returns the server's answer.
pub trait Transport {
    /// Sends `request` and returns the answer, whatever its status.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Offline`] if the server cannot be reached.
    fn send(&self, request: &Request) -> Result<Response, AppError>;

    /// Sends reads that don't depend on each other, and returns their
    /// answers in the same order. A server that can batches them into one
    /// round trip; otherwise they're sent one after another.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Offline`] if the server cannot be reached.
    fn send_many(&self, requests: &[Request]) -> Result<Vec<Response>, AppError> {
        requests.iter().map(|r| self.send(r)).collect()
    }

    /// This install's random device ID, sent when signing in so the server
    /// can tell a device the account has used before from a new one.
    fn device(&self) -> Option<String> {
        None
    }
}

/// The body of a batch of `requests`, or `None` if they can't be batched:
/// fewer than two, too many, not all reads, or not the same session.
#[must_use]
pub fn batch_request(requests: &[Request]) -> Option<Request> {
    let first = requests.first()?;
    let authorization = first.authorization.clone()?;
    if requests.len() < 2
        || requests.len() > wire::MAX_BATCH
        || requests
            .iter()
            .any(|r| r.method != Method::Get || r.authorization.as_ref() != Some(&authorization))
    {
        return None;
    }
    let body = wire::BatchRequest {
        requests: requests.iter().map(|r| r.path.clone()).collect(),
    };
    Some(Request {
        method: Method::Post,
        path: "/v1/batch".into(),
        body: Some(serde_json::to_string(&body).ok()?),
        authorization: Some(authorization),
    })
}

/// What became of a batch.
#[derive(Debug, PartialEq, Eq)]
pub enum Batched {
    /// One answer per read; `None` for a read the server left to be sent
    /// again on its own.
    Answers(Vec<Option<Response>>),
    /// The server doesn't serve batches (one from before they existed).
    Unsupported,
    /// Something went wrong with this batch: send the reads one by one.
    OneByOne,
    /// The batch itself failed, for example with an expired session: this
    /// is the answer to each read.
    Failed(Response),
}

/// Reads the answer to a batch of `count` reads.
#[must_use]
pub fn batch_answers(answer: Response, count: usize) -> Batched {
    match answer.status {
        200 => {}
        404 | 501 => return Batched::Unsupported,
        // Each read would fail the same way.
        401 | 429 => return Batched::Failed(answer),
        _ => return Batched::OneByOne,
    }
    let parsed: Option<wire::BatchResponse> = serde_json::from_slice(&answer.body).ok();
    match parsed {
        Some(batch) if batch.responses.len() == count => Batched::Answers(
            batch
                .responses
                .into_iter()
                .map(|one| {
                    (one.status != 0).then(|| Response {
                        status: one.status,
                        retry_after: one.retry_after,
                        body: one.body.into_bytes(),
                    })
                })
                .collect(),
        ),
        // Not an answer to this batch.
        _ => Batched::OneByOne,
    }
}

/// The real transport.
#[derive(Debug)]
pub struct Https {
    agent: ureq::Agent,
    base: String,
    /// Cleared once the server has said it doesn't serve batches.
    batches: AtomicBool,
    /// This install's device ID ([`Transport::device`]), once known.
    device: std::sync::RwLock<Option<String>>,
}

impl Https {
    /// A transport to [`ORIGIN`].
    ///
    /// Debug builds can be pointed at a local test server with
    /// `BLACKBOXUS_API_URL=http://127.0.0.1:8787`; release builds ignore it.
    pub fn new() -> Self {
        let base = if cfg!(debug_assertions) {
            std::env::var("BLACKBOXUS_API_URL").unwrap_or_else(|_| ORIGIN.into())
        } else {
            ORIGIN.into()
        };
        let local = base.starts_with("http://127.0.0.1:") || base.starts_with("http://localhost:");
        let agent = ureq::Agent::config_builder()
            .https_only(!local)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .timeout_connect(Some(Duration::from_secs(10)))
            // Only the platform and the version: the server shows them in
            // the account's list of signed-in devices.
            .user_agent(format!(
                "BlackBoxus/{} ({})",
                env!("CARGO_PKG_VERSION"),
                platform()
            ))
            .build()
            .into();
        Self {
            agent,
            base,
            batches: AtomicBool::new(true),
            device: std::sync::RwLock::new(None),
        }
    }
}

/// The longest an update may take to download.
const DOWNLOAD_TIME: Duration = Duration::from_secs(15 * 60);

impl Https {
    /// Downloads `path` from the server into `out`, at most `limit` bytes,
    /// with a long timeout, and returns the SHA-256 of what was written
    /// and its length. Only for update files: answers aren't parsed.
    ///
    /// # Errors
    ///
    /// [`AppError::Offline`] if it can't be fetched, [`AppError::Storage`]
    /// if it can't be written, [`AppError::InvalidRequest`] if larger
    /// than `limit` or not a 200 answer.
    pub fn download(
        &self,
        path: &str,
        limit: u64,
        out: &mut impl std::io::Write,
    ) -> Result<([u8; 32], u64), AppError> {
        use sha2::Digest as _;
        let local = self.base.starts_with("http://127.0.0.1:")
            || self.base.starts_with("http://localhost:");
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(!local)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(DOWNLOAD_TIME))
            .timeout_connect(Some(Duration::from_secs(10)))
            .user_agent(format!(
                "BlackBoxus/{} ({})",
                env!("CARGO_PKG_VERSION"),
                platform()
            ))
            .build()
            .into();
        let mut answer = agent
            .get(format!("{}{path}", self.base))
            .call()
            .map_err(|_| AppError::Offline)?;
        if answer.status().as_u16() != 200 {
            return Err(AppError::Offline);
        }
        let mut reader = answer.body_mut().as_reader().take(limit.saturating_add(1));
        let mut hash = sha2::Sha256::new();
        let mut size = 0_u64;
        let mut buffer = vec![0_u8; 64 * 1024];
        loop {
            let n = reader.read(&mut buffer).map_err(|_| AppError::Offline)?;
            if n == 0 {
                break;
            }
            let chunk = buffer.get(..n).ok_or(AppError::Internal)?;
            hash.update(chunk);
            out.write_all(chunk).map_err(|_| AppError::Storage)?;
            size = size.saturating_add(u64::try_from(n).map_err(|_| AppError::Internal)?);
            if size > limit {
                return Err(AppError::InvalidRequest);
            }
        }
        out.flush().map_err(|_| AppError::Storage)?;
        Ok((hash.finalize().into(), size))
    }

    /// The server's base URL.
    #[must_use]
    pub fn base(&self) -> &str {
        &self.base
    }
}

impl Https {
    /// Names this install with `id` when signing in; set once.
    pub fn set_device(&self, id: String) {
        *self
            .device
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(id);
    }
}

impl Default for Https {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for Https {
    fn send(&self, request: &Request) -> Result<Response, AppError> {
        self.exchange(request, MAX_BODY)
    }

    fn device(&self) -> Option<String> {
        self.device
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn send_many(&self, requests: &[Request]) -> Result<Vec<Response>, AppError> {
        let one_by_one = |requests: &[Request]| -> Result<Vec<Response>, AppError> {
            requests.iter().map(|r| self.send(r)).collect()
        };
        if !self.batches.load(Ordering::Relaxed) {
            return one_by_one(requests);
        }
        let Some(batch) = batch_request(requests) else {
            return one_by_one(requests);
        };
        match batch_answers(self.exchange(&batch, MAX_BATCH_BODY)?, requests.len()) {
            Batched::Answers(answers) => answers
                .into_iter()
                .zip(requests)
                .map(|(answer, request)| answer.map_or_else(|| self.send(request), Ok))
                .collect(),
            Batched::Unsupported => {
                self.batches.store(false, Ordering::Relaxed);
                one_by_one(requests)
            }
            Batched::OneByOne => one_by_one(requests),
            Batched::Failed(answer) => Ok(vec![answer; requests.len()]),
        }
    }
}

impl Https {
    fn exchange(&self, request: &Request, limit: u64) -> Result<Response, AppError> {
        let url = format!("{}{}", self.base, request.path);
        let result = match (request.method, &request.body) {
            (Method::Get, _) => {
                let mut r = self.agent.get(&url);
                if let Some(auth) = &request.authorization {
                    r = r.header("Authorization", auth);
                }
                r.call()
            }
            (Method::Delete, _) => {
                let mut r = self.agent.delete(&url);
                if let Some(auth) = &request.authorization {
                    r = r.header("Authorization", auth);
                }
                r.call()
            }
            (method, body) => {
                let mut r = match method {
                    Method::Put => self.agent.put(&url),
                    _ => self.agent.post(&url),
                };
                if let Some(auth) = &request.authorization {
                    r = r.header("Authorization", auth);
                }
                match body {
                    Some(json) => r
                        .header("Content-Type", "application/json")
                        .send(json.as_bytes()),
                    None => r.send_empty(),
                }
            }
        };
        let mut answer = result.map_err(|_| AppError::Offline)?;
        let status = answer.status().as_u16();
        let retry_after = answer
            .headers()
            .get("Retry-After")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse().ok());
        let mut body = Vec::new();
        answer
            .body_mut()
            .as_reader()
            .take(limit)
            .read_to_end(&mut body)
            .map_err(|_| AppError::Offline)?;
        Ok(Response {
            status,
            retry_after,
            body,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(path: &str, auth: Option<&str>) -> Request {
        Request {
            method: Method::Get,
            path: path.into(),
            body: None,
            authorization: auth.map(Into::into),
        }
    }

    fn answer(status: u16, body: &str) -> Response {
        Response {
            status,
            retry_after: None,
            body: body.as_bytes().to_vec(),
        }
    }

    #[test]
    fn only_reads_with_one_session_are_batched() {
        let a = get("/v1/vaults", Some("Bearer a"));
        let b = get("/v1/shares", Some("Bearer a"));
        let batch = batch_request(&[a.clone(), b.clone()]).unwrap();
        assert_eq!(batch.method, Method::Post);
        assert_eq!(batch.path, "/v1/batch");
        assert_eq!(batch.authorization.as_deref(), Some("Bearer a"));
        assert_eq!(
            batch.body.as_deref(),
            Some(r#"{"requests":["/v1/vaults","/v1/shares"]}"#)
        );

        assert_eq!(batch_request(std::slice::from_ref(&a)), None);
        assert_eq!(
            batch_request(&[a.clone(), get("/v1/shares", Some("Bearer b"))]),
            None
        );
        assert_eq!(batch_request(&[a.clone(), get("/v1/shares", None)]), None);
        let mut write = b;
        write.method = Method::Post;
        assert_eq!(batch_request(&[a.clone(), write]), None);
        assert_eq!(batch_request(&vec![a; wire::MAX_BATCH + 1]), None);
    }

    #[test]
    fn batch_answers_are_unpacked_in_order() {
        let body = r#"{"responses":[{"status":200,"body":"{\"vaults\":[]}"},{"status":429,"body":"{\"error\":\"rate_limited\"}","retry_after":30},{"status":0,"body":""}]}"#;
        let Batched::Answers(answers) = batch_answers(answer(200, body), 3) else {
            panic!("not unpacked");
        };
        assert_eq!(answers[0], Some(answer(200, r#"{"vaults":[]}"#)));
        let limited = answers[1].as_ref().unwrap();
        assert_eq!((limited.status, limited.retry_after), (429, Some(30)));
        assert_eq!(answers[2], None);
    }

    #[test]
    fn batches_fall_back_to_one_by_one() {
        // A server from before batches.
        assert_eq!(batch_answers(answer(404, "{}"), 2), Batched::Unsupported);
        assert_eq!(batch_answers(answer(501, "{}"), 2), Batched::Unsupported);
        // A wrong count or a body that isn't a batch answer.
        let one = r#"{"responses":[{"status":200,"body":"{}"}]}"#;
        assert_eq!(batch_answers(answer(200, one), 2), Batched::OneByOne);
        assert_eq!(batch_answers(answer(200, "nonsense"), 2), Batched::OneByOne);
        assert_eq!(batch_answers(answer(500, "{}"), 2), Batched::OneByOne);
        // An expired session fails every read.
        let expired = answer(401, r#"{"error":"unauthenticated"}"#);
        assert_eq!(batch_answers(expired.clone(), 2), Batched::Failed(expired));
    }
}
