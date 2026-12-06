//! Minecraft LAN discovery, the local fake-lobby broadcast used by guests,
//! and a small TCP forwarder.
//!
//! Portions are based on PCL-CE (Apache-2.0); see THIRD_PARTY_NOTICES.md.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};

const LAN_MULTICAST: Ipv4Addr = Ipv4Addr::new(224, 0, 2, 60);
const LAN_PORT: u16 = 4445;
const LOBBY_MARKERS: [&str; 3] = ["陶瓦联机大厅", "Terracotta LAN", "Qelvo LAN"];

/// Listens for Minecraft's multicast LAN announcements.
pub fn scan_lan_port(stop: &AtomicBool) -> Option<u16> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).ok()?;
    socket.set_reuse_address(true).ok()?;
    #[cfg(unix)]
    {
        let _ = socket.set_reuse_port(true);
    }
    socket
        .bind(&SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, LAN_PORT)).into())
        .ok()?;
    let _ = socket.join_multicast_v4(&LAN_MULTICAST, &Ipv4Addr::UNSPECIFIED);
    let _ = socket.set_multicast_loop_v4(true);
    let udp: UdpSocket = socket.into();
    udp.set_read_timeout(Some(Duration::from_millis(400)))
        .ok()?;

    let mut buffer = [0u8; 2048];
    while !stop.load(Ordering::Acquire) {
        match udp.recv_from(&mut buffer) {
            Ok((len, _)) => {
                let Ok(text) = std::str::from_utf8(&buffer[..len]) else {
                    continue;
                };
                if LOBBY_MARKERS.iter().any(|marker| text.contains(marker)) {
                    continue;
                }
                if let Some(port) = parse_port(text) {
                    return Some(port);
                }
            }
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.kind() == io::ErrorKind::TimedOut => {}
            Err(_) => thread::sleep(Duration::from_millis(300)),
        }
    }
    None
}

/// Sends the fake LAN entry that makes the guest's Minecraft client show the
/// room in its multiplayer list.
pub fn broadcast_lobby(description: String, port: u16, stop: Arc<AtomicBool>) {
    thread::spawn(move || {
        let Ok(socket) = UdpSocket::bind(("0.0.0.0", 0)) else {
            return;
        };
        let payload = format!("[MOTD]{description}[/MOTD][AD]{port}[/AD]");
        let target = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, LAN_PORT));
        while !stop.load(Ordering::Acquire) {
            let _ = socket.send_to(payload.as_bytes(), target);
            thread::sleep(Duration::from_millis(1500));
        }
    });
}

/// Binds a local TCP port and forwards it to `target_port` on loopback.
/// Returns the advertised port.
pub fn spawn_forward(target_port: u16, stop: Arc<AtomicBool>) -> io::Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    thread::spawn(move || {
        while !stop.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((client, _)) => {
                    let stop = Arc::clone(&stop);
                    thread::spawn(move || {
                        let _ = pump(client, target_port, stop);
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(150));
                }
                Err(_) => thread::sleep(Duration::from_millis(250)),
            }
        }
    });
    Ok(port)
}

fn pump(client: TcpStream, target_port: u16, stop: Arc<AtomicBool>) -> io::Result<()> {
    let target = TcpStream::connect(("127.0.0.1", target_port))?;
    let _ = client.set_nodelay(true);
    let _ = target.set_nodelay(true);
    let mut client_reader = client.try_clone()?;
    let mut target_writer = target.try_clone()?;
    let upstream = thread::spawn(move || {
        let _ = copy(&mut client_reader, &mut target_writer);
        let _ = target_writer.shutdown(std::net::Shutdown::Write);
    });
    let mut target_reader = target.try_clone()?;
    let mut client_writer = client.try_clone()?;
    let downstream = thread::spawn(move || {
        let _ = copy(&mut target_reader, &mut client_writer);
        let _ = client_writer.shutdown(std::net::Shutdown::Write);
    });
    while !stop.load(Ordering::Acquire) {
        if upstream.is_finished() || downstream.is_finished() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn copy(reader: &mut TcpStream, writer: &mut TcpStream) -> io::Result<()> {
    let mut buffer = [0u8; 16 * 1024];
    loop {
        let len = reader.read(&mut buffer)?;
        if len == 0 {
            return Ok(());
        }
        writer.write_all(&buffer[..len])?;
        writer.flush()?;
    }
}

pub fn check_mc_tcp(port: u16) -> bool {
    TcpStream::connect_timeout(
        &SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)),
        Duration::from_secs(2),
    )
    .is_ok()
}

fn parse_port(text: &str) -> Option<u16> {
    let start = text.find("[AD]")? + 4;
    let end = start + text[start..].find("[/AD]")?;
    text[start..end]
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|p| *p > 0)
}

#[cfg(test)]
mod tests {
    use super::parse_port;

    #[test]
    fn parses_advertisement() {
        assert_eq!(parse_port("[MOTD]World[/MOTD][AD]25565[/AD]"), Some(25565));
        assert_eq!(parse_port("no advertisement"), None);
    }
}
