use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, Request};

use crate::config::ClientIpHeader;

pub fn client_ip(request: &Request, source: ClientIpHeader) -> Option<IpAddr> {
    let header = match source {
        ClientIpHeader::XForwardedFor => "x-forwarded-for",
        ClientIpHeader::CfConnectingIp => "cf-connecting-ip",
    };

    request
        .headers()
        .get(header)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .and_then(|value| parse(value.trim()))
        .or_else(|| {
            request
                .extensions()
                .get::<ConnectInfo<SocketAddr>>()
                .map(|ConnectInfo(address)| address.ip())
        })
}

fn parse(value: &str) -> Option<IpAddr> {
    value
        .parse::<IpAddr>()
        .ok()
        .or_else(|| value.parse::<SocketAddr>().ok().map(|address| address.ip()))
}

#[cfg(test)]
mod tests {
    use axum::body::Body;

    use super::*;

    fn request(headers: &[(&str, &str)], connection: Option<&str>) -> Request {
        let mut builder = Request::builder().uri("/");
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let mut request = builder.body(Body::empty()).unwrap();
        if let Some(address) = connection {
            request
                .extensions_mut()
                .insert(ConnectInfo(address.parse::<SocketAddr>().unwrap()));
        }
        request
    }

    fn ip(value: &str) -> Option<IpAddr> {
        Some(value.parse().unwrap())
    }

    #[test]
    fn takes_the_first_address_of_x_forwarded_for() {
        let request = request(
            &[("x-forwarded-for", "203.0.113.7, 10.0.0.1")],
            Some("10.0.0.2:5000"),
        );

        assert_eq!(
            client_ip(&request, ClientIpHeader::XForwardedFor),
            ip("203.0.113.7")
        );
    }

    #[test]
    fn accepts_an_address_with_port_and_ipv6() {
        assert_eq!(
            client_ip(
                &request(&[("x-forwarded-for", "203.0.113.7:4321")], None),
                ClientIpHeader::XForwardedFor
            ),
            ip("203.0.113.7")
        );
        assert_eq!(
            client_ip(
                &request(&[("x-forwarded-for", "2001:db8::1")], None),
                ClientIpHeader::XForwardedFor
            ),
            ip("2001:db8::1")
        );
    }

    #[test]
    fn takes_cf_connecting_ip_when_configured() {
        let request = request(
            &[
                ("cf-connecting-ip", "198.51.100.4"),
                ("x-forwarded-for", "203.0.113.7"),
            ],
            None,
        );

        assert_eq!(
            client_ip(&request, ClientIpHeader::CfConnectingIp),
            ip("198.51.100.4")
        );
    }

    #[test]
    fn ignores_the_header_that_is_not_configured() {
        let request = request(&[("x-forwarded-for", "203.0.113.7")], Some("10.0.0.2:5000"));

        assert_eq!(
            client_ip(&request, ClientIpHeader::CfConnectingIp),
            ip("10.0.0.2")
        );
    }

    #[test]
    fn falls_back_to_the_connection_without_the_header() {
        let request = request(&[], Some("10.0.0.2:5000"));

        assert_eq!(
            client_ip(&request, ClientIpHeader::XForwardedFor),
            ip("10.0.0.2")
        );
    }

    #[test]
    fn falls_back_to_the_connection_when_the_header_is_not_an_address() {
        let request = request(&[("x-forwarded-for", "unknown")], Some("10.0.0.2:5000"));

        assert_eq!(
            client_ip(&request, ClientIpHeader::XForwardedFor),
            ip("10.0.0.2")
        );
    }

    #[test]
    fn is_unknown_without_header_and_connection() {
        assert_eq!(
            client_ip(&request(&[], None), ClientIpHeader::XForwardedFor),
            None
        );
    }
}
