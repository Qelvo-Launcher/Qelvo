//! Scaffolding protocol client and server.
//!
//! Derived from the Apache-2.0 PCL-CE implementation and the public
//! Scaffolding-MC protocol description.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub const TXT_PING: &str = "c:ping";
pub const TXT_PROTOCOLS: &str = "c:protocols";
pub const TXT_SERVER_PORT: &str = "c:server_port";
pub const TXT_PLAYER_PING: &str = "c:player_ping";
pub const TXT_PLAYER_PROFILES: &str = "c:player_profiles_list";

const MAX_TYPE_LEN: usize = 128;
const MAX_BODY_LEN: usize = 65536;
const PLAYER_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub machine_id: String,
    pub vendor: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
}

#[derive(Clone, Debug)]
struct Tracked {
    profile: Profile,
    last_seen: Instant,
}

pub struct HostContext {
    pub mc_port: u16,
    pub host: Profile,
    members: Mutex<HashMap<String, Tracked>>,
}

impl HostContext {
    pub fn new(host: Profile, mc_port: u16) -> Arc<Self> {
        let mut members = HashMap::new();
        members.insert(
            host.machine_id.clone(),
            Tracked {
                profile: host.clone(),
                last_seen: Instant::now(),
            },
        );
        Arc::new(Self {
            mc_port,
            host,
            members: Mutex::new(members),
        })
    }

    fn touch(&self, mut profile: Profile) -> Result<(), ()> {
        if profile.machine_id.is_empty() {
            return Err(());
        }
        if profile.kind == "HOST" || profile.machine_id == self.host.machine_id {
            return Ok(());
        }
        profile.kind = "GUEST".to_owned();
        let mut members = self.members.lock().unwrap();
        members.insert(
            profile.machine_id.clone(),
            Tracked {
                profile,
                last_seen: Instant::now(),
            },
        );
        Ok(())
    }

    /// Drops guests that have not sent a heartbeat recently.
    pub fn prune(&self) -> bool {
        let mut members = self.members.lock().unwrap();
        let before = members.len();
        members.retain(|machine_id, tracked| {
            *machine_id == self.host.machine_id || tracked.last_seen.elapsed() < PLAYER_TIMEOUT
        });
        members.len() != before
    }

    pub fn profiles(&self) -> Vec<Profile> {
        let members = self.members.lock().unwrap();
        let mut result = Vec::with_capacity(members.len());
        if let Some(host) = members.get(&self.host.machine_id) {
            result.push(host.profile.clone());
        } else {
            result.push(self.host.clone());
        }
        for (machine_id, tracked) in members.iter() {
            if *machine_id != self.host.machine_id {
                result.push(tracked.profile.clone());
            }
        }
        result.sort_by_key(|profile| profile.kind != "HOST");
        result
    }
}

/// Accepts Scaffolding connections until `stop` is set.
pub fn serve(listener: TcpListener, context: Arc<HostContext>, stop: Arc<AtomicBool>) {
    let _ = listener.set_nonblocking(true);
    while !stop.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => {
                let context = Arc::clone(&context);
                let stop = Arc::clone(&stop);
                thread::spawn(move || handle_connection(stream, context, stop));
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(150));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(250));
            }
        }
    }
}

fn handle_connection(mut stream: TcpStream, context: Arc<HostContext>, stop: Arc<AtomicBool>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    while !stop.load(Ordering::Acquire) {
        let frame = match read_frame(&mut stream) {
            Ok(Some(frame)) => frame,
            Ok(None) => break,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => continue,
            Err(error) if error.kind() == io::ErrorKind::TimedOut => continue,
            Err(_) => break,
        };
        let (status, body) = handle_request(&frame.0, &frame.1, &context);
        if write_response(&mut stream, status, &body).is_err() {
            break;
        }
    }
}

fn handle_request(kind: &str, body: &[u8], context: &HostContext) -> (u8, Vec<u8>) {
    match kind {
        TXT_PING => (0, body.to_vec()),
        TXT_PROTOCOLS => (
            0,
            [
                TXT_PING,
                TXT_PROTOCOLS,
                TXT_SERVER_PORT,
                TXT_PLAYER_PING,
                TXT_PLAYER_PROFILES,
            ]
            .join("\0")
            .into_bytes(),
        ),
        TXT_SERVER_PORT => {
            if context.mc_port == 0 {
                (32, Vec::new())
            } else {
                (0, context.mc_port.to_be_bytes().to_vec())
            }
        }
        TXT_PLAYER_PING => match serde_json::from_slice::<Profile>(body) {
            Ok(profile) => match context.touch(profile) {
                Ok(()) => (0, Vec::new()),
                Err(()) => (32, Vec::new()),
            },
            Err(_) => (32, Vec::new()),
        },
        TXT_PLAYER_PROFILES => match serde_json::to_vec(&context.profiles()) {
            Ok(body) => (0, body),
            Err(_) => (255, b"serialization failed".to_vec()),
        },
        _ => (32, Vec::new()),
    }
}

fn read_frame(stream: &mut TcpStream) -> io::Result<Option<(String, Vec<u8>)>> {
    let mut type_len = [0u8; 1];
    match stream.read_exact(&mut type_len) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    let type_len = type_len[0] as usize;
    if type_len == 0 || type_len > MAX_TYPE_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid request type length",
        ));
    }
    let mut type_bytes = vec![0u8; type_len];
    stream.read_exact(&mut type_bytes)?;
    let kind = String::from_utf8(type_bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid request type"))?;
    let mut length = [0u8; 4];
    stream.read_exact(&mut length)?;
    let length = u32::from_be_bytes(length) as usize;
    if length > MAX_BODY_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "request body too large",
        ));
    }
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body)?;
    Ok(Some((kind, body)))
}

fn write_response(stream: &mut TcpStream, status: u8, body: &[u8]) -> io::Result<()> {
    let mut header = [0u8; 5];
    header[0] = status;
    header[1..].copy_from_slice(&(body.len() as u32).to_be_bytes());
    stream.write_all(&header)?;
    if !body.is_empty() {
        stream.write_all(body)?;
    }
    stream.flush()
}

pub struct Client {
    stream: TcpStream,
}

impl Client {
    pub fn connect(port: u16) -> io::Result<Self> {
        let stream = TcpStream::connect(("127.0.0.1", port))?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        stream.set_write_timeout(Some(Duration::from_secs(10)))?;
        let _ = stream.set_nodelay(true);
        Ok(Self { stream })
    }

    pub fn request(&mut self, kind: &str, body: &[u8]) -> io::Result<(u8, Vec<u8>)> {
        if kind.len() > MAX_TYPE_LEN || body.len() > MAX_BODY_LEN {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "request is too large",
            ));
        }
        let mut header = Vec::with_capacity(1 + kind.len() + 4);
        header.push(kind.len() as u8);
        header.extend_from_slice(kind.as_bytes());
        header.extend_from_slice(&(body.len() as u32).to_be_bytes());
        self.stream.write_all(&header)?;
        if !body.is_empty() {
            self.stream.write_all(body)?;
        }
        self.stream.flush()?;

        let mut status = [0u8; 1];
        self.stream.read_exact(&mut status)?;
        let mut length = [0u8; 4];
        self.stream.read_exact(&mut length)?;
        let length = u32::from_be_bytes(length) as usize;
        if length > MAX_BODY_LEN {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "response body too large",
            ));
        }
        let mut body = vec![0u8; length];
        self.stream.read_exact(&mut body)?;
        Ok((status[0], body))
    }

    pub fn ping(&mut self, profile: &Profile) -> io::Result<()> {
        let body = serde_json::to_vec(profile)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let (status, _) = self.request(TXT_PLAYER_PING, &body)?;
        if status != 0 {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("player_ping failed with status {status}"),
            ));
        }
        Ok(())
    }

    pub fn profiles(&mut self) -> io::Result<Vec<Profile>> {
        let (status, body) = self.request(TXT_PLAYER_PROFILES, &[])?;
        if status != 0 {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("player_profiles_list failed with status {status}"),
            ));
        }
        serde_json::from_slice(&body)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    pub fn server_port(&mut self) -> io::Result<Option<u16>> {
        let (status, body) = self.request(TXT_SERVER_PORT, &[])?;
        if status == 32 {
            return Ok(None);
        }
        if status != 0 {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("server_port failed with status {status}"),
            ));
        }
        if body.len() != 2 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid server_port response",
            ));
        }
        Ok(Some(u16::from_be_bytes([body[0], body[1]])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn client_and_server_exchange_profiles() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let host = Profile {
            name: "Host".to_owned(),
            machine_id: "host-machine".to_owned(),
            vendor: "test".to_owned(),
            kind: "HOST".to_owned(),
        };
        let context = HostContext::new(host, 25565);
        let stop = Arc::new(AtomicBool::new(false));
        let server_stop = Arc::clone(&stop);
        let server_context = Arc::clone(&context);
        let handle = thread::spawn(move || serve(listener, server_context, server_stop));

        let mut client = Client::connect(port).unwrap();
        client
            .ping(&Profile {
                name: "Guest".to_owned(),
                machine_id: "guest-machine".to_owned(),
                vendor: "test".to_owned(),
                kind: String::new(),
            })
            .unwrap();
        assert_eq!(client.server_port().unwrap(), Some(25565));
        let profiles = client.profiles().unwrap();
        assert_eq!(profiles[0].kind, "HOST");
        assert!(profiles.iter().any(|profile| profile.name == "Guest"));

        stop.store(true, Ordering::Release);
        let _ = handle.join();
    }
}
