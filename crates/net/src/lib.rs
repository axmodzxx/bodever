//! HTTPS client for bodever (rustls with bundled root certificates, so no system cert store is needed).

pub mod jre;

use bodever_core::install::Http;
use std::io::Read;
use std::time::Duration;

pub struct UreqHttp {
    agent: ureq::Agent,
}

impl UreqHttp {
    pub fn new() -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(60))
            .user_agent(concat!("bodever/", env!("CARGO_PKG_VERSION")))
            .build();
        UreqHttp { agent }
    }
}

impl Default for UreqHttp {
    fn default() -> Self {
        Self::new()
    }
}

impl Http for UreqHttp {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        let mut last = String::new();
        for attempt in 0..3u64 {
            match self.agent.get(url).call() {
                Ok(resp) => {
                    let mut buf = Vec::new();
                    match resp.into_reader().take(2 << 30).read_to_end(&mut buf) {
                        Ok(_) => return Ok(buf),
                        Err(e) => last = format!("{url}: read error: {e}"),
                    }
                }
                // Client errors (except 429) will not fix themselves; don't retry.
                Err(ureq::Error::Status(code, _)) if (400..500).contains(&code) && code != 429 => {
                    return Err(format!("{url}: HTTP {code}"));
                }
                Err(e) => last = format!("{url}: {e}"),
            }
            std::thread::sleep(Duration::from_millis(400 * (attempt + 1)));
        }
        Err(last)
    }
}
