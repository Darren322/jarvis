//! Whether a well-known address on the internet takes a TCP connection. Only the
//! check lives here; what its answers prove is `features::internet`'s.

use std::{
    future::Future,
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    pin::pin,
    time::Duration,
};

use futures_util::future::{Either, select};
use tokio::net::TcpStream;

/// How long one connection may take. A check's two connections run together, so
/// it is also the longest a whole check takes.
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// Cloudflare's and Google's public resolvers: two operators, so that one of them
/// being down is not read as no internet. Both take connections on port 443 (DNS
/// over HTTPS), which networks that block other ports let through, and both are
/// numbers, so no name server is asked.
pub(crate) const INTERNET_ADDRESSES: [SocketAddr; 2] = [
    SocketAddr::new(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), 443),
    SocketAddr::new(IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)), 443),
];

/// What one check, or one of its two connections, found.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Reach {
    /// A connection was made.
    Answered,
    /// No connection, though nothing says there is no network: it timed out, was
    /// refused or failed some other way.
    Unanswered,
    /// The system has no way to send at all. For a whole check: both times.
    Unreachable,
}

impl Reach {
    /// Two connections together: one that answered is enough, and only both
    /// being unreachable says there is no network.
    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Answered, _) | (_, Self::Answered) => Self::Answered,
            (Self::Unreachable, Self::Unreachable) => Self::Unreachable,
            (Self::Unanswered, Self::Unanswered | Self::Unreachable)
            | (Self::Unreachable, Self::Unanswered) => Self::Unanswered,
        }
    }
}

/// One check of two addresses. It sends no byte.
#[derive(Clone, Copy, Debug)]
pub(crate) struct InternetCheck {
    addresses: [SocketAddr; 2],
}

impl InternetCheck {
    pub(crate) fn new(addresses: [SocketAddr; 2]) -> Self {
        Self { addresses }
    }

    /// Connects to both at once and returns as soon as one answers, within
    /// [`CONNECT_TIMEOUT`]. Each connection is closed as soon as it is made.
    /// Dropping the future abandons both.
    pub(crate) async fn check(&self) -> Reach {
        let [first, second] = self
            .addresses
            .map(|address| attempt(TcpStream::connect(address)));
        either(first, second).await
    }
}

/// One connection, given up after [`CONNECT_TIMEOUT`]. What `connect` made is
/// dropped here, which closes it.
async fn attempt<T>(connect: impl Future<Output = io::Result<T>>) -> Reach {
    match tokio::time::timeout(CONNECT_TIMEOUT, connect).await {
        Ok(Ok(_)) => Reach::Answered,
        Ok(Err(error)) => reach_of(&error),
        Err(_) => Reach::Unanswered,
    }
}

/// Only an error that says there is no route counts as no network. An
/// unreachable *host* does not: a working router reports that too.
fn reach_of(error: &io::Error) -> Reach {
    match error.kind() {
        io::ErrorKind::NetworkUnreachable | io::ErrorKind::NetworkDown => Reach::Unreachable,
        _ => Reach::Unanswered,
    }
}

/// Two attempts run together: the first that answers ends both.
async fn either(first: impl Future<Output = Reach>, second: impl Future<Output = Reach>) -> Reach {
    match select(pin!(first), pin!(second)).await {
        Either::Left((Reach::Answered, _)) | Either::Right((Reach::Answered, _)) => Reach::Answered,
        Either::Left((reached, rest)) => reached.or(rest.await),
        Either::Right((reached, rest)) => reached.or(rest.await),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/clients/internet_tests.rs"]
mod tests;
