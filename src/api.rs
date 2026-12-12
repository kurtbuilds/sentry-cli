use anyhow::{Context, Result, bail};
use reqwest::Method;
use reqwest::blocking::Client as Http;
use serde_json::Value;

pub struct Client {
    http: Http,
    base: String,
    pub org: String,
}

impl Client {
    pub fn new(url: &str, org: String, token: &str) -> Result<Self> {
        let mut headers = reqwest::header::HeaderMap::new();
        let mut auth = reqwest::header::HeaderValue::from_str(&format!("Bearer {token}"))
            .context("auth token contains invalid characters")?;
        auth.set_sensitive(true);
        headers.insert(reqwest::header::AUTHORIZATION, auth);
        let http = Http::builder()
            .default_headers(headers)
            .user_agent(concat!("sentry-cli-rs/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            http,
            base: format!("{}/api/0", url.trim_end_matches('/')),
            org,
        })
    }

    fn request(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<Value>,
    ) -> Result<Value> {
        let url = format!("{}/{}", self.base, path);
        let mut req = self.http.request(method.clone(), &url).query(query);
        if let Some(body) = body {
            req = req.json(&body);
        }
        let res = req.send().with_context(|| format!("{method} {url}"))?;
        let status = res.status();
        let text = res.text()?;
        if !status.is_success() {
            let detail = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| {
                    v.get("detail").map(|d| match d {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                })
                .unwrap_or_else(|| text.chars().take(300).collect());
            bail!("{method} {url} failed: {status}: {detail}");
        }
        if text.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).with_context(|| format!("invalid JSON from {url}"))
    }

    fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value> {
        self.request(Method::GET, path, query, None)
    }

    /// Numeric ID of a project, given its slug.
    pub fn project_id(&self, slug: &str) -> Result<String> {
        let p = self.get(&format!("projects/{}/{}/", self.org, slug), &[])?;
        p["id"]
            .as_str()
            .map(str::to_string)
            .with_context(|| format!("project {slug} has no id"))
    }

    pub fn list_issues(
        &self,
        mut query: Vec<(&str, String)>,
        project: Option<&str>,
    ) -> Result<Value> {
        let project = match project {
            Some(slug) => self.project_id(slug)?,
            None => "-1".to_string(), // all projects
        };
        query.push(("project", project));
        self.get(&format!("organizations/{}/issues/", self.org), &query)
    }

    /// Accepts a numeric issue ID or a short ID like `RUST-12`; returns the numeric ID.
    pub fn issue_id(&self, id: &str) -> Result<String> {
        if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(id.to_string());
        }
        let r = self
            .get(&format!("organizations/{}/shortids/{}/", self.org, id), &[])
            .with_context(|| format!("could not find issue {id}"))?;
        r["groupId"]
            .as_str()
            .map(str::to_string)
            .with_context(|| format!("could not find issue {id}"))
    }

    pub fn issue(&self, id: &str) -> Result<Value> {
        self.get(&format!("organizations/{}/issues/{}/", self.org, id), &[])
    }

    pub fn latest_event(&self, id: &str) -> Result<Value> {
        self.get(
            &format!("organizations/{}/issues/{}/events/latest/", self.org, id),
            &[],
        )
    }

    pub fn update_issue(&self, id: &str, body: Value) -> Result<Value> {
        self.request(
            Method::PUT,
            &format!("organizations/{}/issues/{}/", self.org, id),
            &[],
            Some(body),
        )
    }
}
