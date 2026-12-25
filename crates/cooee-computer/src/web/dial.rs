use std::{
    fmt,
    net::{SocketAddr, SocketAddrV4},
    time::Duration,
};

use tokio::{
    net::{TcpStream, lookup_host},
    time::timeout,
};

const PATIENCE: Duration = Duration::from_secs(15);

#[derive(Debug, PartialEq, Eq)]
pub(super) enum No {
    Unknown(String),
    NotPublic(String),
    Unreachable(String),
}

impl No {
    pub(super) const fn status(&self) -> &'static str {
        match self {
            Self::NotPublic(_) => "403 Forbidden",
            Self::Unknown(_) | Self::Unreachable(_) => "502 Bad Gateway",
        }
    }
}

impl fmt::Display for No {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(host) => write!(f, "no IPv4 address found for {host}"),
            Self::NotPublic(host) => write!(
                f,
                "{host} is not a public website; this computer reaches only those, on ports 80 and 443"
            ),
            Self::Unreachable(host) => write!(f, "{host} did not answer"),
        }
    }
}

pub(super) async fn dial(
    host: &str,
    port: u16,
    may: fn(SocketAddrV4) -> bool,
) -> Result<TcpStream, No> {
    let found = timeout(PATIENCE, lookup_host((host, port))).await;
    let found: Vec<SocketAddrV4> = found
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|a| match a {
            SocketAddr::V4(a) => Some(a),
            SocketAddr::V6(_) => None,
        })
        .collect();
    if found.is_empty() {
        return Err(No::Unknown(host.to_owned()));
    }
    if !found.iter().all(|a| may(*a)) {
        return Err(No::NotPublic(host.to_owned()));
    }
    for to in found {
        if let Ok(Ok(open)) = timeout(PATIENCE, TcpStream::connect(to)).await {
            return Ok(open);
        }
    }
    Err(No::Unreachable(host.to_owned()))
}
