//! `fluxtuber health`: asks a running server whether it is alive.
//!
//! Container images have no curl, so the program checks itself. It speaks plain HTTP/1.1 over a
//! TCP socket and ignores proxy settings on purpose: the server is always on this machine.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::Duration;

/// How long to wait for the server before calling it dead.
pub const TIMEOUT: Duration = Duration::from_secs(5);

/// Most of the answer we read; the health reply is far smaller.
const MAX_REPLY_BYTES: u64 = 16 * 1024;

/// Where to knock: `0.0.0.0` and `::` mean "every address", so ask the loopback one instead.
pub fn target(listen: SocketAddr) -> SocketAddr {
    let ip = match listen.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    SocketAddr::new(ip, listen.port())
}

/// Asks `GET /api/health`. `Ok` carries the reply body.
pub fn check(listen: SocketAddr) -> Result<String, String> {
    let addr = target(listen);
    let mut stream =
        TcpStream::connect_timeout(&addr, TIMEOUT).map_err(|e| format!("{addr}: {e}"))?;
    let io = |e: std::io::Error| format!("{addr}: {e}");
    stream.set_read_timeout(Some(TIMEOUT)).map_err(io)?;
    stream.set_write_timeout(Some(TIMEOUT)).map_err(io)?;
    write!(
        stream,
        "GET /api/health HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )
    .map_err(io)?;
    let mut reply = String::new();
    stream
        .take(MAX_REPLY_BYTES)
        .read_to_string(&mut reply)
        .map_err(io)?;
    let status = reply.lines().next().unwrap_or_default();
    if status.split_whitespace().nth(1) != Some("200") {
        return Err(format!("{addr} answered {status:?}"));
    }
    Ok(reply
        .split_once("\r\n\r\n")
        .map_or("", |(_, body)| body)
        .to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unspecified_addresses_become_loopback() {
        let any4: SocketAddr = "0.0.0.0:7878".parse().expect("addr");
        let any6: SocketAddr = "[::]:9000".parse().expect("addr");
        let lan: SocketAddr = "192.168.1.10:7878".parse().expect("addr");
        assert_eq!(target(any4).to_string(), "127.0.0.1:7878");
        assert_eq!(target(any6).to_string(), "[::1]:9000");
        assert_eq!(target(lan), lan);
    }

    #[test]
    fn nobody_listening_is_an_error() {
        let free = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = free.local_addr().expect("addr");
        drop(free);
        assert!(check(addr).is_err());
    }
}
