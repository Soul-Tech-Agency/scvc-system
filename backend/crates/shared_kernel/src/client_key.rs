use std::net::{IpAddr, Ipv6Addr};

const IPV6_NETWORK_MASK: u128 = u128::MAX << 64;

/// What counts as one client by its address: an IPv4 address, or the /64 network of an IPv6 one,
/// which a single line has whole.
pub fn client_key(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(address) => IpAddr::V6(Ipv6Addr::from(u128::from(address) & IPV6_NETWORK_MASK)),
        address => address,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(value: &str) -> IpAddr {
        value.parse().unwrap()
    }

    #[test]
    fn an_ipv6_client_is_counted_by_its_64_network() {
        assert_eq!(
            client_key(ip("2001:db8:aa:bb:1:2:3:4")),
            ip("2001:db8:aa:bb::")
        );
        assert_eq!(
            client_key(ip("2001:db8:aa:bb:ffff:ffff:ffff:ffff")),
            client_key(ip("2001:db8:aa:bb::1"))
        );
        assert_ne!(
            client_key(ip("2001:db8:aa:bb::1")),
            client_key(ip("2001:db8:aa:bc::1"))
        );
    }

    #[test]
    fn an_ipv4_client_is_counted_by_its_full_address() {
        assert_eq!(client_key(ip("203.0.113.7")), ip("203.0.113.7"));
        assert_ne!(client_key(ip("203.0.113.7")), client_key(ip("203.0.113.8")));
    }

    #[test]
    fn an_ipv4_mapped_ipv6_client_is_counted_as_its_ipv4_address() {
        assert_eq!(client_key(ip("::ffff:203.0.113.7")), ip("203.0.113.7"));
        assert_ne!(
            client_key(ip("::ffff:203.0.113.7")),
            client_key(ip("::ffff:203.0.113.8"))
        );
    }
}
