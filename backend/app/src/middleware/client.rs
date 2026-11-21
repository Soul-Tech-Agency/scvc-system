use std::net::{IpAddr, SocketAddr};

use axum::extract::ConnectInfo;
use axum::http::HeaderMap;
use axum::http::header::USER_AGENT;
use axum::http::request::Parts;

use crate::config::ClientIpHeader;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientAddress {
    pub ip: Option<IpAddr>,
    pub user_agent: Option<String>,
}

impl ClientAddress {
    pub fn from_parts(parts: &Parts, header: ClientIpHeader) -> Self {
        let connection = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ConnectInfo(address)| address.ip());
        Self {
            ip: header_ip(&parts.headers, header).or(connection),
            user_agent: parts
                .headers
                .get(USER_AGENT)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string),
        }
    }
}

fn header_ip(headers: &HeaderMap, header: ClientIpHeader) -> Option<IpAddr> {
    let value = headers.get(header.name())?.to_str().ok()?;
    let candidate = match header {
        ClientIpHeader::XForwardedFor => value.rsplit(',').next()?,
        ClientIpHeader::CfConnectingIp => value,
    };
    candidate.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::Request;

    use super::*;

    fn parts(headers: &[(&str, &str)], connection: Option<&str>) -> Parts {
        let mut builder = Request::builder().uri("/");
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let (mut parts, _) = builder.body(Body::empty()).unwrap().into_parts();
        if let Some(address) = connection {
            parts
                .extensions
                .insert(ConnectInfo(address.parse::<SocketAddr>().unwrap()));
        }
        parts
    }

    fn ip(value: &str) -> Option<IpAddr> {
        Some(value.parse().unwrap())
    }

    #[test]
    fn takes_the_last_x_forwarded_for_address() {
        let parts = parts(
            &[("x-forwarded-for", "10.0.0.1, 203.0.113.7")],
            Some("10.0.0.2:5000"),
        );

        let client = ClientAddress::from_parts(&parts, ClientIpHeader::XForwardedFor);

        assert_eq!(client.ip, ip("203.0.113.7"));
    }

    #[test]
    fn ignores_an_address_forged_by_the_client() {
        let parts = parts(
            &[("x-forwarded-for", "198.51.100.99, 203.0.113.7")],
            Some("10.0.0.2:5000"),
        );

        let client = ClientAddress::from_parts(&parts, ClientIpHeader::XForwardedFor);

        assert_eq!(client.ip, ip("203.0.113.7"));
    }

    #[test]
    fn takes_cf_connecting_ip() {
        let parts = parts(
            &[
                ("cf-connecting-ip", "2001:db8::1"),
                ("x-forwarded-for", "203.0.113.7"),
            ],
            None,
        );

        let client = ClientAddress::from_parts(&parts, ClientIpHeader::CfConnectingIp);

        assert_eq!(client.ip, ip("2001:db8::1"));
    }

    #[test]
    fn ignores_the_header_not_configured() {
        let parts = parts(
            &[("cf-connecting-ip", "198.51.100.1")],
            Some("10.0.0.2:5000"),
        );

        let client = ClientAddress::from_parts(&parts, ClientIpHeader::XForwardedFor);

        assert_eq!(client.ip, ip("10.0.0.2"));
    }

    #[test]
    fn falls_back_to_the_connection_when_the_header_is_not_an_ip() {
        let parts = parts(&[("x-forwarded-for", "unknown")], Some("10.0.0.2:5000"));

        let client = ClientAddress::from_parts(&parts, ClientIpHeader::XForwardedFor);

        assert_eq!(client.ip, ip("10.0.0.2"));
    }

    #[test]
    fn has_no_ip_without_header_or_connection() {
        let client = ClientAddress::from_parts(&parts(&[], None), ClientIpHeader::XForwardedFor);

        assert_eq!(client.ip, None);
    }

    #[test]
    fn reads_the_user_agent() {
        let parts = parts(&[("user-agent", "Mozilla/5.0")], None);

        let client = ClientAddress::from_parts(&parts, ClientIpHeader::XForwardedFor);

        assert_eq!(client.user_agent.as_deref(), Some("Mozilla/5.0"));
    }
}
