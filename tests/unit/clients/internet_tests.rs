use std::{future::pending, io, net::SocketAddr, time::Duration};

use tokio::{io::AsyncReadExt, net::TcpListener, time::Instant};

use super::*;

/// Nothing listens on port 1, so it refuses.
fn refusing() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], 1))
}

async fn listener() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a localhost port is free");
    let address = listener.local_addr().expect("a bound listener has one");
    (listener, address)
}

// The socket tests use real time: under paused time the clock may jump past the
// timeout while the handshake is still on its way.
#[tokio::test]
async fn one_address_that_takes_the_connection_is_enough() {
    let (_listener, listening) = listener().await;
    for addresses in [[listening, refusing()], [refusing(), listening]] {
        let reached = InternetCheck::new(addresses).check().await;
        assert_eq!(reached, Reach::Answered, "{addresses:?}");
    }
}

#[tokio::test]
async fn two_refused_connections_are_no_answer() {
    let reached = InternetCheck::new([refusing(), refusing()]).check().await;
    assert_eq!(reached, Reach::Unanswered);
}

#[tokio::test]
async fn no_byte_is_sent_and_the_connection_is_closed_at_once() {
    let (listener, listening) = listener().await;
    let check = InternetCheck::new([listening, refusing()]);
    assert_eq!(check.check().await, Reach::Answered);

    let (mut connection, _) = listener.accept().await.expect("the check connected");
    let mut received = Vec::new();
    tokio::time::timeout(
        Duration::from_secs(5),
        connection.read_to_end(&mut received),
    )
    .await
    .expect("end of stream at once")
    .expect("a clean close");
    assert_eq!(received, Vec::<u8>::new());
}

#[test]
fn only_an_error_that_says_there_is_no_way_out_is_unreachable() {
    let cases = [
        (io::ErrorKind::NetworkUnreachable, Reach::Unreachable),
        (io::ErrorKind::NetworkDown, Reach::Unreachable),
        // A working router sends this too, so there is a network.
        (io::ErrorKind::HostUnreachable, Reach::Unanswered),
        (io::ErrorKind::ConnectionRefused, Reach::Unanswered),
        (io::ErrorKind::TimedOut, Reach::Unanswered),
        (io::ErrorKind::PermissionDenied, Reach::Unanswered),
    ];
    for (kind, expected) in cases {
        assert_eq!(reach_of(&io::Error::from(kind)), expected, "{kind:?}");
    }
}

#[test]
fn two_attempts_are_answered_by_either_and_unreachable_only_by_both() {
    use Reach::{Answered, Unanswered, Unreachable};
    let cases = [
        (Answered, Answered, Answered),
        (Answered, Unanswered, Answered),
        (Answered, Unreachable, Answered),
        (Unanswered, Unanswered, Unanswered),
        (Unanswered, Unreachable, Unanswered),
        (Unreachable, Unreachable, Unreachable),
    ];
    for (first, second, expected) in cases {
        assert_eq!(first.or(second), expected, "{first:?} {second:?}");
        assert_eq!(second.or(first), expected, "{second:?} {first:?}");
    }
}

async fn connect_after(delay: Duration) -> io::Result<()> {
    tokio::time::sleep(delay).await;
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn a_connection_waits_at_most_two_seconds() {
    let cases = [
        (Duration::from_millis(1_999), Reach::Answered),
        (Duration::from_millis(2_001), Reach::Unanswered),
    ];
    for (delay, expected) in cases {
        assert_eq!(attempt(connect_after(delay)).await, expected, "{delay:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn two_silent_addresses_take_two_seconds_together() {
    let started = Instant::now();
    let reached = either(
        attempt(pending::<io::Result<()>>()),
        attempt(pending::<io::Result<()>>()),
    )
    .await;
    assert_eq!(reached, Reach::Unanswered);
    assert_eq!(started.elapsed(), Duration::from_secs(2));
}

#[tokio::test(start_paused = true)]
async fn an_answer_does_not_wait_for_the_other_attempt() {
    let started = Instant::now();
    let silent = || attempt(pending::<io::Result<()>>());
    let answered = || attempt(connect_after(Duration::ZERO));
    let first = either(answered(), silent()).await;
    let second = either(silent(), answered()).await;
    assert_eq!((first, second), (Reach::Answered, Reach::Answered));
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[tokio::test(start_paused = true)]
async fn a_failed_attempt_waits_for_the_other_one() {
    let failed = attempt(async { Err::<(), _>(io::ErrorKind::NetworkUnreachable.into()) });
    let slow = attempt(connect_after(Duration::from_secs(1)));
    assert_eq!(either(failed, slow).await, Reach::Answered);
}

#[test]
fn the_two_addresses_are_on_port_443_and_differ() {
    let [first, second] = INTERNET_ADDRESSES;
    assert_eq!((first.port(), second.port()), (443, 443));
    assert_ne!(first.ip(), second.ip());
}
