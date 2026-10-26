use std::net::SocketAddr;

use reqwest::Url;

#[derive(Debug, Clone)]
pub struct Config {
    pub bind_address: SocketAddr,
    pub public_url: Url,
    pub api_internal_url: Url,
    pub authorization_server: Url,
    pub introspection_secret: String,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let get = |name: &str| {
            lookup(name)
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| format!("{name} is required"))
        };
        let url = |name: &str| {
            let value = get(name)?;
            let url = Url::parse(value.trim()).map_err(|_| format!("{name}: expected a URL"))?;
            if url.host_str().is_none() || url.query().is_some() || url.fragment().is_some() {
                return Err(format!("{name}: expected a URL with a host and no query"));
            }
            Ok(url)
        };
        Ok(Self {
            bind_address: get("BIND_ADDRESS")?
                .trim()
                .parse()
                .map_err(|_| "BIND_ADDRESS: expected an ip:port such as 0.0.0.0:8081".to_owned())?,
            public_url: url("MCP_PUBLIC_URL")?,
            api_internal_url: url("API_INTERNAL_URL")?,
            authorization_server: url("API_PUBLIC_URL")?,
            introspection_secret: get("MCP_INTROSPECTION_SECRET")?,
        })
    }

    pub fn mcp_path(&self) -> &str {
        self.public_url.path()
    }

    pub fn resource(&self) -> &str {
        self.public_url.as_str()
    }

    pub fn resource_metadata_path(&self) -> String {
        match self.mcp_path() {
            "/" => "/.well-known/oauth-protected-resource".to_owned(),
            path => format!("/.well-known/oauth-protected-resource{path}"),
        }
    }

    pub fn resource_metadata_url(&self) -> String {
        let mut url = self.public_url.clone();
        url.set_path(&self.resource_metadata_path());
        url.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(public_url: &str) -> Result<Config, String> {
        Config::from_lookup(|name| {
            Some(
                match name {
                    "BIND_ADDRESS" => "127.0.0.1:8081",
                    "MCP_PUBLIC_URL" => public_url,
                    "API_INTERNAL_URL" => "http://api:8080",
                    "API_PUBLIC_URL" => "https://api.example.com",
                    "MCP_INTROSPECTION_SECRET" => "secret",
                    _ => return None,
                }
                .to_owned(),
            )
        })
    }

    #[test]
    fn metadata_url_appends_the_mcp_path() {
        let config = load("https://mcp.example.com/mcp").unwrap();
        assert_eq!(config.resource(), "https://mcp.example.com/mcp");
        assert_eq!(
            config.resource_metadata_url(),
            "https://mcp.example.com/.well-known/oauth-protected-resource/mcp"
        );
    }

    #[test]
    fn rejects_a_public_url_with_a_query() {
        assert!(load("https://mcp.example.com/mcp?x=1").is_err());
    }
}
