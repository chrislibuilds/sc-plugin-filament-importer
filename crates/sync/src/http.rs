//! Paced GETs with retries, shared by the sources. Both sites are free to use
//! and paid for by their maintainers: one request at a time, a second apart.

use std::thread::sleep;
use std::time::Duration;

use serde_json::Value;

const USER_AGENT: &str = "sc-filament-library/0.1";
const PAUSE: Duration = Duration::from_secs(1);
const ATTEMPTS: u32 = 4;
/// Longest `Retry-After` worth waiting for.
const MAX_WAIT: u64 = 120;
const MAX_BYTES: u64 = 64 * 1024 * 1024;

pub struct Client {
    agent: ureq::Agent,
}

impl Client {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(120)))
            .user_agent(USER_AGENT)
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
        }
    }

    /// Retried on 429, 5xx and network errors.
    pub fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        let mut last = String::new();
        for attempt in 1..=ATTEMPTS {
            sleep(PAUSE);
            let mut wait = 5 * u64::from(attempt);
            match self.agent.get(url).call() {
                Err(e) => last = e.to_string(),
                Ok(mut res) => {
                    let status = res.status().as_u16();
                    if status == 200 {
                        match res.body_mut().with_config().limit(MAX_BYTES).read_to_vec() {
                            Ok(body) => return Ok(body),
                            Err(e) => last = e.to_string(),
                        }
                    } else if status == 429 || status >= 500 {
                        last = format!("HTTP {status}");
                        let after = res
                            .headers()
                            .get("retry-after")
                            .and_then(|v| v.to_str().ok())
                            .and_then(|v| v.trim().parse::<u64>().ok());
                        match after {
                            Some(s) if s > MAX_WAIT => {
                                return Err(format!("{url}: {last}, retry after {s} s"))
                            }
                            Some(s) => wait = s,
                            None if status == 429 => wait = 60,
                            None => {}
                        }
                    } else {
                        return Err(format!("{url}: HTTP {status}"));
                    }
                }
            }
            if attempt < ATTEMPTS {
                eprintln!("{url}: {last}; retrying in {wait} s");
                sleep(Duration::from_secs(wait));
            }
        }
        Err(format!("{url}: {last}"))
    }

    pub fn get_json(&self, url: &str) -> Result<Value, String> {
        serde_json::from_slice(&self.get(url)?).map_err(|e| format!("{url}: bad JSON: {e}"))
    }
}
