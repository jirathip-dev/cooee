use std::net::{Ipv4Addr, SocketAddrV4};

const PORTS: [u16; 2] = [80, 443];

const NOT_PUBLIC: [(Ipv4Addr, u32); 15] = [
    (Ipv4Addr::UNSPECIFIED, 8),
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(100, 64, 0, 0), 10),
    (Ipv4Addr::new(127, 0, 0, 0), 8),
    (Ipv4Addr::new(169, 254, 0, 0), 16),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    (Ipv4Addr::new(192, 0, 0, 0), 24),
    (Ipv4Addr::new(192, 0, 2, 0), 24),
    (Ipv4Addr::new(192, 88, 99, 0), 24),
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    (Ipv4Addr::new(198, 18, 0, 0), 15),
    (Ipv4Addr::new(198, 51, 100, 0), 24),
    (Ipv4Addr::new(203, 0, 113, 0), 24),
    (Ipv4Addr::new(224, 0, 0, 0), 4),
    (Ipv4Addr::new(240, 0, 0, 0), 4),
];

/// Whether `to` is a web server on the public internet: not a home, tailnet or loopback address, and port 80 or 443.
#[must_use]
pub fn public(to: SocketAddrV4) -> bool {
    let ip = to.ip().to_bits();
    let inside = |&(net, len): &(Ipv4Addr, u32)| (ip ^ net.to_bits()).leading_zeros() >= len;
    PORTS.contains(&to.port()) && !NOT_PUBLIC.iter().any(inside)
}
