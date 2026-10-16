use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::HeaderMap;
use axum::middleware::Next;
use axum::response::Response;

use crate::config::{ClientIpHeader, ClientIpSource};

const X_FORWARDED_FOR: &str = "x-forwarded-for";
const CF_CONNECTING_IP: &str = "cf-connecting-ip";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientIp(pub Option<IpAddr>);

pub fn of(request: &Request) -> Option<IpAddr> {
    request
        .extensions()
        .get::<ClientIp>()
        .and_then(|ClientIp(ip)| *ip)
}

pub async fn resolve(
    State(source): State<Arc<ClientIpSource>>,
    mut request: Request,
    next: Next,
) -> Response {
    let ip = client_ip(&request, &source);
    request.extensions_mut().insert(ClientIp(ip));
    next.run(request).await
}

pub fn client_ip(request: &Request, source: &ClientIpSource) -> Option<IpAddr> {
    let edge = forwarded_for(request.headers(), source.trusted_proxy_hops)
        .or_else(|| {
            request
                .extensions()
                .get::<ConnectInfo<SocketAddr>>()
                .map(|ConnectInfo(address)| address.ip())
        })
        .map(|ip| ip.to_canonical())?;

    match source.header {
        ClientIpHeader::XForwardedFor => Some(edge),
        ClientIpHeader::CfConnectingIp => {
            let from_cloudflare = source
                .cloudflare_ranges
                .iter()
                .any(|range| range.contains(edge));
            Some(
                from_cloudflare
                    .then(|| cf_connecting_ip(request.headers()))
                    .flatten()
                    .map_or(edge, |ip| ip.to_canonical()),
            )
        }
    }
}

fn cf_connecting_ip(headers: &HeaderMap) -> Option<IpAddr> {
    headers
        .get(CF_CONNECTING_IP)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| parse(value.trim()))
}

fn forwarded_for(headers: &HeaderMap, trusted_proxy_hops: usize) -> Option<IpAddr> {
    let from_the_right = trusted_proxy_hops.checked_sub(1)?;

    headers
        .get_all(X_FORWARDED_FOR)
        .iter()
        .rev()
        .flat_map(|value| value.as_bytes().rsplit(|byte| *byte == b','))
        .nth(from_the_right)
        .and_then(|address| std::str::from_utf8(address).ok())
        .and_then(|value| parse(value.trim()))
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
    use crate::config::IpRange;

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

    fn forwarded(trusted_proxy_hops: usize) -> ClientIpSource {
        ClientIpSource {
            header: ClientIpHeader::XForwardedFor,
            trusted_proxy_hops,
            cloudflare_ranges: Vec::new(),
        }
    }

    fn cloudflare() -> ClientIpSource {
        ClientIpSource {
            header: ClientIpHeader::CfConnectingIp,
            trusted_proxy_hops: 0,
            cloudflare_ranges: vec![
                IpRange::parse("173.245.48.0/20").unwrap(),
                IpRange::parse("2400:cb00::/32").unwrap(),
            ],
        }
    }

    const CLOUDFLARE_PEER: &str = "173.245.48.5:443";

    #[test]
    fn without_trusted_proxies_x_forwarded_for_is_ignored() {
        let request = request(&[("x-forwarded-for", "203.0.113.7")], Some("10.0.0.2:5000"));

        assert_eq!(client_ip(&request, &forwarded(0)), ip("10.0.0.2"));
    }

    #[test]
    fn behind_one_proxy_takes_the_address_it_appended() {
        let request = request(
            &[("x-forwarded-for", "198.51.100.66, 203.0.113.7")],
            Some("10.0.0.2:5000"),
        );

        assert_eq!(client_ip(&request, &forwarded(1)), ip("203.0.113.7"));
    }

    #[test]
    fn counts_the_hops_from_the_right() {
        let request = request(
            &[("x-forwarded-for", "198.51.100.66, 203.0.113.7, 10.0.0.1")],
            Some("10.0.0.2:5000"),
        );

        assert_eq!(client_ip(&request, &forwarded(2)), ip("203.0.113.7"));
    }

    #[test]
    fn reads_every_x_forwarded_for_header_in_order() {
        let request = request(
            &[
                ("x-forwarded-for", "198.51.100.66"),
                ("x-forwarded-for", "203.0.113.7"),
            ],
            Some("10.0.0.2:5000"),
        );

        assert_eq!(client_ip(&request, &forwarded(1)), ip("203.0.113.7"));
    }

    #[test]
    fn a_forged_address_left_of_the_proxies_is_never_taken() {
        let request = request(
            &[("x-forwarded-for", "1.2.3.4, 5.6.7.8, 203.0.113.7")],
            Some("10.0.0.2:5000"),
        );

        assert_eq!(client_ip(&request, &forwarded(1)), ip("203.0.113.7"));
    }

    #[test]
    fn falls_back_to_the_connection_with_fewer_addresses_than_hops() {
        let request = request(&[("x-forwarded-for", "203.0.113.7")], Some("10.0.0.2:5000"));

        assert_eq!(client_ip(&request, &forwarded(2)), ip("10.0.0.2"));
    }

    #[test]
    fn accepts_an_address_with_port_and_ipv6() {
        assert_eq!(
            client_ip(
                &request(&[("x-forwarded-for", "203.0.113.7:4321")], None),
                &forwarded(1)
            ),
            ip("203.0.113.7")
        );
        assert_eq!(
            client_ip(
                &request(&[("x-forwarded-for", "2001:db8::1")], None),
                &forwarded(1)
            ),
            ip("2001:db8::1")
        );
        assert_eq!(
            client_ip(
                &request(&[("x-forwarded-for", "[2001:db8::1]:4321")], None),
                &forwarded(1)
            ),
            ip("2001:db8::1")
        );
    }

    #[test]
    fn an_ipv4_mapped_ipv6_address_is_the_ipv4_address() {
        assert_eq!(
            client_ip(
                &request(&[("x-forwarded-for", "::ffff:203.0.113.7")], None),
                &forwarded(1)
            ),
            ip("203.0.113.7")
        );
        assert_eq!(
            client_ip(&request(&[], Some("[::ffff:10.0.0.2]:5000")), &forwarded(0)),
            ip("10.0.0.2")
        );
    }

    #[test]
    fn takes_cf_connecting_ip_when_configured() {
        let request = request(
            &[
                ("cf-connecting-ip", "198.51.100.4"),
                ("x-forwarded-for", "203.0.113.7"),
            ],
            Some(CLOUDFLARE_PEER),
        );

        assert_eq!(client_ip(&request, &cloudflare()), ip("198.51.100.4"));
    }

    #[test]
    fn ignores_the_header_that_is_not_configured() {
        let request = request(&[("x-forwarded-for", "203.0.113.7")], Some("10.0.0.2:5000"));

        assert_eq!(client_ip(&request, &cloudflare()), ip("10.0.0.2"));
    }

    #[test]
    fn falls_back_to_the_connection_without_the_header() {
        let request = request(&[], Some("10.0.0.2:5000"));

        assert_eq!(client_ip(&request, &forwarded(1)), ip("10.0.0.2"));
    }

    #[test]
    fn falls_back_to_the_connection_when_the_counted_address_is_not_an_address() {
        let request = request(
            &[("x-forwarded-for", "203.0.113.7, unknown")],
            Some("10.0.0.2:5000"),
        );

        assert_eq!(client_ip(&request, &forwarded(1)), ip("10.0.0.2"));
    }

    #[test]
    fn is_unknown_without_header_and_connection() {
        assert_eq!(client_ip(&request(&[], None), &forwarded(1)), None);
    }

    #[test]
    fn an_empty_address_left_by_a_trailing_comma_falls_back_to_the_connection() {
        for chain in ["203.0.113.7,", "203.0.113.7, ", ",", " "] {
            let request = request(&[("x-forwarded-for", chain)], Some("10.0.0.2:5000"));

            assert_eq!(
                client_ip(&request, &forwarded(1)),
                ip("10.0.0.2"),
                "{chain:?}"
            );
        }
    }

    #[test]
    fn a_chain_spread_over_several_lines_is_counted_as_one_list() {
        let request = request(
            &[
                ("x-forwarded-for", "1.2.3.4, 198.51.100.66"),
                ("x-forwarded-for", "203.0.113.7"),
                ("x-forwarded-for", "10.0.0.1"),
            ],
            Some("10.0.0.2:5000"),
        );

        assert_eq!(client_ip(&request, &forwarded(1)), ip("10.0.0.1"));
        assert_eq!(client_ip(&request, &forwarded(2)), ip("203.0.113.7"));
        assert_eq!(client_ip(&request, &forwarded(3)), ip("198.51.100.66"));
        assert_eq!(client_ip(&request, &forwarded(4)), ip("1.2.3.4"));
        assert_eq!(client_ip(&request, &forwarded(5)), ip("10.0.0.2"));
    }

    #[test]
    fn a_hop_count_larger_than_the_chain_never_panics_and_falls_back() {
        let request = request(&[("x-forwarded-for", "203.0.113.7")], Some("10.0.0.2:5000"));

        assert_eq!(client_ip(&request, &forwarded(usize::MAX)), ip("10.0.0.2"));
    }

    #[test]
    fn a_value_that_is_not_text_falls_back_to_the_connection() {
        let mut request = request(&[], Some("10.0.0.2:5000"));
        request.headers_mut().insert(
            X_FORWARDED_FOR,
            axum::http::HeaderValue::from_bytes(b"203.0.113.7, \xff\xfe").unwrap(),
        );

        assert_eq!(client_ip(&request, &forwarded(1)), ip("10.0.0.2"));
    }

    #[test]
    fn garbage_in_the_counted_position_falls_back_instead_of_trusting_the_left() {
        for garbage in [
            "unknown",
            "_hidden",
            "203.0.113.7.8",
            "203.0.113",
            "203.0.113.256",
            "0x7f.0.0.1",
            "203.000.113.007",
            "2001:db8::1::2",
            "[2001:db8::1]",
            "fe80::1%eth0",
            "203.0.113.7 198.51.100.4",
            "for=203.0.113.7",
            "'; DROP TABLE audit.request_records; --",
        ] {
            let chain = format!("198.51.100.66, {garbage}");
            let request = request(&[("x-forwarded-for", &chain)], Some("10.0.0.2:5000"));

            assert_eq!(
                client_ip(&request, &forwarded(1)),
                ip("10.0.0.2"),
                "{garbage}"
            );
        }
    }

    #[test]
    fn ipv6_is_read_in_every_written_form() {
        for (written, expected) in [
            ("2001:db8::1", "2001:db8::1"),
            ("2001:0DB8:0000:0000:0000:0000:0000:0001", "2001:db8::1"),
            ("[2001:db8::1]:443", "2001:db8::1"),
            ("::1", "::1"),
        ] {
            let request = request(&[("x-forwarded-for", written)], None);

            assert_eq!(
                client_ip(&request, &forwarded(1)),
                ip(expected),
                "{written}"
            );
        }
    }

    #[test]
    fn every_written_form_of_an_ipv4_mapped_address_is_the_ipv4_address() {
        for written in [
            "::ffff:203.0.113.7",
            "::FFFF:203.0.113.7",
            "::ffff:cb00:7107",
            "0:0:0:0:0:ffff:203.0.113.7",
            "[::ffff:203.0.113.7]:443",
        ] {
            let request = request(&[("x-forwarded-for", written)], None);

            assert_eq!(
                client_ip(&request, &forwarded(1)),
                ip("203.0.113.7"),
                "{written}"
            );
        }
    }

    #[test]
    fn an_ipv4_compatible_address_is_not_taken_for_an_ipv4_address() {
        let request = request(&[("x-forwarded-for", "::203.0.113.7")], None);

        assert_eq!(client_ip(&request, &forwarded(1)), ip("::203.0.113.7"));
    }

    #[test]
    fn a_long_chain_is_counted_from_the_right() {
        let mut chain = "1.1.1.1, ".repeat(50_000);
        chain.push_str("203.0.113.7");
        let request = request(&[("x-forwarded-for", &chain)], Some("10.0.0.2:5000"));

        assert_eq!(client_ip(&request, &forwarded(1)), ip("203.0.113.7"));
    }

    #[test]
    fn other_forwarding_headers_are_never_read() {
        let request = request(
            &[
                ("forwarded", "for=203.0.113.7"),
                ("x-real-ip", "203.0.113.8"),
                ("true-client-ip", "203.0.113.9"),
                ("x-client-ip", "203.0.113.10"),
                ("cf-connecting-ip", "203.0.113.11"),
            ],
            Some("10.0.0.2:5000"),
        );

        assert_eq!(client_ip(&request, &forwarded(1)), ip("10.0.0.2"));
    }

    #[test]
    fn cloudflare_mode_counts_the_hops_to_find_the_address_that_reached_the_proxy() {
        let behind_traefik = ClientIpSource {
            trusted_proxy_hops: 1,
            ..cloudflare()
        };
        let from_cloudflare = request(
            &[
                ("cf-connecting-ip", " 198.51.100.4 "),
                ("x-forwarded-for", "1.2.3.4, 173.245.48.9"),
            ],
            Some("10.0.0.2:5000"),
        );
        let around_cloudflare = request(
            &[
                ("cf-connecting-ip", "198.51.100.4"),
                ("x-forwarded-for", "173.245.48.9, 203.0.113.7"),
            ],
            Some("10.0.0.2:5000"),
        );

        assert_eq!(
            client_ip(&from_cloudflare, &behind_traefik),
            ip("198.51.100.4")
        );
        assert_eq!(
            client_ip(&around_cloudflare, &behind_traefik),
            ip("203.0.113.7")
        );
    }

    #[test]
    fn cloudflare_mode_without_hops_checks_the_connection() {
        let from_cloudflare = request(
            &[("cf-connecting-ip", "198.51.100.4")],
            Some(CLOUDFLARE_PEER),
        );
        let from_cloudflare_v6 = request(
            &[("cf-connecting-ip", "198.51.100.4")],
            Some("[2400:cb00:2049::1]:443"),
        );
        let mapped = request(
            &[("cf-connecting-ip", "198.51.100.4")],
            Some("[::ffff:173.245.48.5]:443"),
        );

        assert_eq!(
            client_ip(&from_cloudflare, &cloudflare()),
            ip("198.51.100.4")
        );
        assert_eq!(
            client_ip(&from_cloudflare_v6, &cloudflare()),
            ip("198.51.100.4")
        );
        assert_eq!(client_ip(&mapped, &cloudflare()), ip("198.51.100.4"));
    }

    #[test]
    fn cloudflare_mode_without_ranges_never_takes_the_header() {
        let no_ranges = ClientIpSource {
            cloudflare_ranges: Vec::new(),
            ..cloudflare()
        };
        let request = request(
            &[("cf-connecting-ip", "198.51.100.4")],
            Some(CLOUDFLARE_PEER),
        );

        assert_eq!(client_ip(&request, &no_ranges), ip("173.245.48.5"));
    }

    #[test]
    fn cloudflare_mode_reads_an_ipv4_mapped_or_ipv6_value_and_ignores_garbage() {
        assert_eq!(
            client_ip(
                &request(
                    &[("cf-connecting-ip", "::ffff:198.51.100.4")],
                    Some(CLOUDFLARE_PEER)
                ),
                &cloudflare()
            ),
            ip("198.51.100.4")
        );
        assert_eq!(
            client_ip(
                &request(
                    &[("cf-connecting-ip", "2001:db8::4")],
                    Some(CLOUDFLARE_PEER)
                ),
                &cloudflare()
            ),
            ip("2001:db8::4")
        );
        assert_eq!(
            client_ip(
                &request(
                    &[
                        ("cf-connecting-ip", "unknown"),
                        ("x-forwarded-for", "203.0.113.7")
                    ],
                    Some(CLOUDFLARE_PEER)
                ),
                &cloudflare()
            ),
            ip("173.245.48.5")
        );
    }

    #[test]
    fn a_cloudflare_header_sent_from_outside_cloudflare_is_ignored() {
        let request = request(&[("cf-connecting-ip", "192.0.2.99")], Some("10.0.0.2:5000"));

        assert_eq!(client_ip(&request, &cloudflare()), ip("10.0.0.2"));
        assert_eq!(client_ip(&request, &forwarded(1)), ip("10.0.0.2"));
    }

    fn cloudflare_with_hops(trusted_proxy_hops: usize) -> ClientIpSource {
        ClientIpSource {
            trusted_proxy_hops,
            ..cloudflare()
        }
    }

    #[test]
    fn cloudflare_mode_with_two_hops_judges_the_second_address_from_the_right() {
        let source = cloudflare_with_hops(2);
        let through_two_proxies = request(
            &[
                ("cf-connecting-ip", "198.51.100.4"),
                ("x-forwarded-for", "1.2.3.4, 173.245.48.9, 10.0.0.7"),
            ],
            Some("10.0.0.2:5000"),
        );
        let outside_the_ranges = request(
            &[
                ("cf-connecting-ip", "198.51.100.4"),
                ("x-forwarded-for", "173.245.48.9, 203.0.113.7, 10.0.0.7"),
            ],
            Some("10.0.0.2:5000"),
        );

        assert_eq!(client_ip(&through_two_proxies, &source), ip("198.51.100.4"));
        assert_eq!(client_ip(&outside_the_ranges, &source), ip("203.0.113.7"));
    }

    #[test]
    fn cloudflare_mode_with_hops_judges_the_forwarded_address_and_not_the_peer() {
        let peer_in_the_ranges = request(
            &[
                ("cf-connecting-ip", "198.51.100.4"),
                ("x-forwarded-for", "203.0.113.7"),
            ],
            Some(CLOUDFLARE_PEER),
        );

        assert_eq!(
            client_ip(&peer_in_the_ranges, &cloudflare_with_hops(1)),
            ip("203.0.113.7")
        );
    }

    #[test]
    fn cloudflare_mode_without_hops_never_reads_x_forwarded_for_to_find_cloudflare() {
        let forged = request(
            &[
                ("cf-connecting-ip", "198.51.100.4"),
                ("x-forwarded-for", "173.245.48.9"),
            ],
            Some("10.0.0.2:5000"),
        );

        assert_eq!(client_ip(&forged, &cloudflare_with_hops(0)), ip("10.0.0.2"));
    }

    #[test]
    fn cloudflare_mode_falls_back_to_the_peer_for_a_chain_that_cannot_be_read() {
        let from_the_proxy = request(
            &[
                ("cf-connecting-ip", "198.51.100.4"),
                ("x-forwarded-for", "173.245.48.9, garbage"),
            ],
            Some("10.0.0.2:5000"),
        );
        let from_cloudflare = request(
            &[
                ("cf-connecting-ip", "198.51.100.4"),
                ("x-forwarded-for", "garbage"),
            ],
            Some(CLOUDFLARE_PEER),
        );

        assert_eq!(
            client_ip(&from_the_proxy, &cloudflare_with_hops(1)),
            ip("10.0.0.2")
        );
        assert_eq!(
            client_ip(&from_cloudflare, &cloudflare_with_hops(1)),
            ip("198.51.100.4")
        );
    }

    #[test]
    fn cloudflare_mode_takes_the_trusted_address_when_the_header_is_missing_or_not_an_address() {
        for headers in [
            vec![],
            vec![("cf-connecting-ip", "")],
            vec![("cf-connecting-ip", "unknown")],
            vec![("cf-connecting-ip", "198.51.100.4, 192.0.2.1")],
            vec![("cf-connecting-ip", "198.51.100.256")],
        ] {
            let request = request(&headers, Some(CLOUDFLARE_PEER));

            assert_eq!(
                client_ip(&request, &cloudflare()),
                ip("173.245.48.5"),
                "{headers:?}"
            );
        }
    }

    #[test]
    fn cloudflare_mode_reads_the_header_in_every_written_form_from_inside_the_ranges() {
        for (written, expected) in [
            ("198.51.100.4", "198.51.100.4"),
            ("198.51.100.4:443", "198.51.100.4"),
            ("2001:db8::4", "2001:db8::4"),
            ("[2001:db8::4]:443", "2001:db8::4"),
            ("::ffff:198.51.100.4", "198.51.100.4"),
        ] {
            let request = request(&[("cf-connecting-ip", written)], Some(CLOUDFLARE_PEER));

            assert_eq!(
                client_ip(&request, &cloudflare()),
                ip(expected),
                "{written}"
            );
        }
    }

    #[test]
    fn a_cloudflare_range_in_the_header_does_not_make_the_sender_cloudflare() {
        let request = request(
            &[("cf-connecting-ip", "173.245.48.9")],
            Some("203.0.113.7:5000"),
        );

        assert_eq!(client_ip(&request, &cloudflare()), ip("203.0.113.7"));
    }

    #[test]
    fn the_mode_that_is_not_configured_never_reads_the_other_headers_with_cloudflare_ranges_set() {
        let source = ClientIpSource {
            header: ClientIpHeader::XForwardedFor,
            trusted_proxy_hops: 1,
            ..cloudflare()
        };
        let request = request(
            &[
                ("cf-connecting-ip", "198.51.100.4"),
                ("x-forwarded-for", "198.51.100.66, 173.245.48.9"),
            ],
            Some("10.0.0.2:5000"),
        );

        assert_eq!(client_ip(&request, &source), ip("173.245.48.9"));
    }
}
