//! HTTP calls to the PC (plain HTTP on the LAN, `sonbola_core::protocol`) and finding the PC again by mDNS.

use std::time::{Duration, Instant};

use serde_json::Value;
use sonbola_core::protocol::{ApiError, HEADER_API, HEADER_APP_VERSION, MDNS_SERVICE};

use crate::error::{ClientError, Result};

#[derive(Clone, Copy, Debug)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

pub struct Http {
    agent: ureq::Agent,
    pub api_version: u32,
    pub app_version: String,
}

impl Http {
    pub fn new(api_version: u32, app_version: String) -> Http {
        let agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_global(Some(Duration::from_secs(15)))
            .http_status_as_error(false)
            .build()
            .into();
        Http { agent, api_version, app_version }
    }

    pub fn call(
        &self,
        host: &str,
        port: u16,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<&Value>,
    ) -> Result<Value> {
        let url = format!("http://{host}:{port}{path}");
        let api = self.api_version.to_string();
        let auth = token.map(|t| format!("Bearer {t}"));
        macro_rules! headers {
            ($req:expr) => {{
                let req = $req.header(HEADER_API, &api).header(HEADER_APP_VERSION, &self.app_version);
                match &auth {
                    Some(a) => req.header("authorization", a),
                    None => req,
                }
            }};
        }
        let empty = Value::Null;
        let res = match method {
            Method::Get => headers!(self.agent.get(&url)).call(),
            Method::Delete => headers!(self.agent.delete(&url)).call(),
            Method::Post => headers!(self.agent.post(&url)).send_json(body.unwrap_or(&empty)),
            Method::Put => headers!(self.agent.put(&url)).send_json(body.unwrap_or(&empty)),
        };
        let mut res = res.map_err(|e| ClientError::Network(e.to_string()))?;
        let status = res.status().as_u16();
        let text = res.body_mut().read_to_string().map_err(|e| ClientError::Network(e.to_string()))?;
        if (200..300).contains(&status) {
            return Ok(if text.is_empty() { Value::Null } else { serde_json::from_str(&text)? });
        }
        let err: Option<ApiError> = serde_json::from_str(&text).ok();
        Err(ClientError::Api {
            status,
            message: err.as_ref().map(|e| e.error.clone()).unwrap_or_else(|| format!("خطأ من الحاسوب ({status})")),
            app_version: err.and_then(|e| e.app_version),
        })
    }
}

/// Looks for the PC with `server_id` on the local network; returns its IPv4 address.
/// On Android this needs a Wi-Fi multicast lock held by the app (MainActivity).
pub fn discover(server_id: &str, timeout: Duration) -> Option<String> {
    let daemon = mdns_sd::ServiceDaemon::new().ok()?;
    let rx = daemon.browse(MDNS_SERVICE).ok()?;
    let deadline = Instant::now() + timeout;
    let mut found = None;
    while let Ok(event) = rx.recv_deadline(deadline) {
        if let mdns_sd::ServiceEvent::ServiceResolved(info) = event {
            if info.get_property_val_str("serverId") == Some(server_id) {
                found = info.get_addresses_v4().into_iter().next().map(|ip| ip.to_string());
                if found.is_some() {
                    break;
                }
            }
        }
    }
    let _ = daemon.shutdown();
    found
}
