//! Phone transfer (port of `LibraryTransfer.kt` + `SyncCrypto.kt`, PC side, same wire format as the
//! Android app): shows a QR code for five minutes and takes in the phone's likes and playlists over
//! the local network. Only a device that scanned the code can send anything readable (AES-GCM with a
//! one-time key), exactly one library is accepted, and it only ever adds.

use crate::library::LibraryStore;
use crate::{log, util};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MAGIC: u32 = 0x4B34_5431; // "K4T1"
const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_UNPACKED: u64 = 128 * 1024 * 1024;
const WINDOW: Duration = Duration::from_secs(5 * 60);
const READ_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SongMeta {
    pub title: String,
    #[serde(default)]
    pub artists: Option<String>,
    #[serde(default)]
    pub duration: Option<String>,
    #[serde(default)]
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TransferPlaylist {
    pub name: String,
    pub songs: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TransferDoc {
    pub likes: BTreeMap<String, i64>,
    pub playlists: Vec<TransferPlaylist>,
    pub songs: BTreeMap<String, SongMeta>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum TransferState {
    #[default]
    Idle,
    NoNetwork,
    #[serde(rename_all = "camelCase")]
    Waiting { invite: String, qr: Vec<String>, until_ms: i64 },
    Done { likes: usize, playlists: usize, songs: usize },
    Expired,
}

pub struct Transfer {
    library: Arc<LibraryStore>,
    state: Mutex<TransferState>,
    job: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

impl Transfer {
    pub fn new(library: Arc<LibraryStore>) -> Arc<Transfer> {
        Arc::new(Transfer { library, state: Mutex::default(), job: Mutex::default() })
    }

    pub fn state(&self) -> TransferState {
        util::lock(&self.state).clone()
    }

    /// Nothing listens before the user asks, after one library arrived, or after five minutes.
    pub async fn start(self: &Arc<Self>) -> TransferState {
        self.stop();
        let next = self.listen().await.unwrap_or(TransferState::NoNetwork);
        *util::lock(&self.state) = next.clone();
        next
    }

    pub fn stop(&self) {
        if let Some(job) = util::lock(&self.job).take() {
            job.abort();
        }
        *util::lock(&self.state) = TransferState::Idle;
    }

    async fn listen(self: &Arc<Self>) -> Option<TransferState> {
        let host = lan_address()?;
        let listener = TcpListener::bind((host, 0)).await.map_err(|e| log::warn("Transfer", &format!("Could not listen: {e}"))).ok()?;
        let port = listener.local_addr().ok()?.port();
        let secret = new_secret();
        let invite = format!("k4a1;{host};{port};{}", base32(&secret));
        let qr = qr_rows(&invite)?;
        let owner = self.clone();
        *util::lock(&self.job) = Some(tauri::async_runtime::spawn(async move {
            let done = tokio::time::timeout(WINDOW, owner.receive(listener, secret)).await;
            *util::lock(&owner.state) = done.unwrap_or(TransferState::Expired);
        }));
        Some(TransferState::Waiting { invite, qr, until_ms: util::now_ms() + WINDOW.as_millis() as i64 })
    }

    async fn receive(self: &Arc<Self>, listener: TcpListener, secret: [u8; 16]) -> TransferState {
        // One connection at a time would let a silent one hold up the phone, so each gets a task.
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let slots = Arc::new(tokio::sync::Semaphore::new(8));
        // Stops the readers when this function ends (one library arrived, or Cancel).
        let mut readers = tokio::task::JoinSet::new();
        loop {
            tokio::select! {
                accepted = listener.accept() => {
                    let Ok((socket, _)) = accepted else {
                        // Persistent accept errors must not busy-spin until the window ends.
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                        continue;
                    };
                    let Ok(slot) = slots.clone().try_acquire_owned() else { continue };
                    let tx = tx.clone();
                    readers.spawn(async move {
                        let _slot = slot;
                        let mut socket = socket;
                        match tokio::time::timeout(READ_TIMEOUT, read_doc(&mut socket, &secret)).await.ok().flatten() {
                            Some(doc) => { let _ = tx.send((socket, doc)).await; }
                            None => reply(&mut socket, "ERR This code is not valid any more. Show a new one on the PC.").await,
                        }
                    });
                    while readers.try_join_next().is_some() {}
                }
                Some((mut socket, doc)) = rx.recv() => {
                    let (likes, playlists, songs) = self.library.merge_transfer(&doc);
                    log::info("Transfer", &format!("Received {likes} likes, {playlists} playlists, {songs} songs"));
                    reply(&mut socket, &format!("OK {likes} {playlists} {songs}")).await;
                    return TransferState::Done { likes, playlists, songs };
                }
            }
        }
    }
}

/// Java's `DataOutputStream.writeUTF`: big-endian length, then the bytes (ASCII replies only).
async fn reply(socket: &mut TcpStream, text: &str) {
    let mut out = (text.len() as u16).to_be_bytes().to_vec();
    out.extend(text.as_bytes());
    let _ = tokio::time::timeout(Duration::from_secs(5), async {
        let _ = socket.write_all(&out).await;
        let _ = socket.shutdown().await;
    }).await;
}

async fn read_doc(socket: &mut TcpStream, secret: &[u8; 16]) -> Option<TransferDoc> {
    if socket.read_u32().await.ok()? != MAGIC {
        return None;
    }
    let size = socket.read_u32().await.ok()? as usize;
    if size == 0 || size > MAX_BYTES {
        return None;
    }
    // Grows with what really arrives: a claimed size alone must not reserve memory.
    let mut bytes = Vec::new();
    socket.take(size as u64).read_to_end(&mut bytes).await.ok()?;
    if bytes.len() != size {
        return None;
    }
    unpack(&bytes, secret)
}

fn cipher(secret: &[u8; 16]) -> Option<(Aes256Gcm, String)> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret).ok()?;
    mac.update(b"k4:enc");
    let key = mac.finalize().into_bytes();
    let room = Sha256::new().chain_update(b"k4:room:").chain_update(secret).finalize();
    Some((Aes256Gcm::new_from_slice(&key).ok()?, room.iter().map(|b| format!("{b:02x}")).collect()))
}

fn unpack(bytes: &[u8], secret: &[u8; 16]) -> Option<TransferDoc> {
    let raw = base64::engine::general_purpose::STANDARD.decode(bytes).ok().filter(|r| r.len() > 12 + 16)?;
    let (aes, room) = cipher(secret)?;
    let zipped = aes.decrypt(Nonce::from_slice(&raw[..12]), Payload { msg: &raw[12..], aad: room.as_bytes() }).ok()?;
    let mut json = Vec::new();
    flate2::read::GzDecoder::new(&zipped[..]).take(MAX_UNPACKED).read_to_end(&mut json).ok()?;
    serde_json::from_slice(&json).ok()
}

/// 128 random bits from the operating system (a QR key must not be guessable).
fn new_secret() -> [u8; 16] {
    use aes_gcm::aead::{rand_core::RngCore, OsRng};
    let mut s = [0; 16];
    OsRng.fill_bytes(&mut s);
    s
}

fn base32(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    let (mut buffer, mut bits) = (0u32, 0);
    for b in bytes {
        buffer = (buffer << 8 | u32::from(*b)) & 0xffff;
        bits += 8;
        while bits >= 5 {
            out.push(ALPHABET[(buffer >> (bits - 5) & 31) as usize] as char);
            bits -= 5;
        }
    }
    if bits > 0 {
        out.push(ALPHABET[(buffer << (5 - bits) & 31) as usize] as char);
    }
    out
}

/// This PC's address on the home network. A UDP "connect" sends nothing: it only asks Windows
/// which address it would use. Public addresses are refused.
fn lan_address() -> Option<Ipv4Addr> {
    let probe = UdpSocket::bind("0.0.0.0:0").ok()?;
    probe.connect("192.0.2.1:9").ok()?;
    match probe.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if ip.is_private() => Some(ip),
        _ => None,
    }
}

/// The QR code as rows of '1' (dark) and '0'.
fn qr_rows(text: &str) -> Option<Vec<String>> {
    let qr = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).ok()?;
    Some((0..qr.size()).map(|y| (0..qr.size()).map(|x| if qr.get_module(x, y) { '1' } else { '0' }).collect()).collect())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Write;

    /// What the phone sends (Kotlin `LibraryTransfer.pack`).
    pub fn pack(doc: &TransferDoc, secret: &[u8; 16]) -> Vec<u8> {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&serde_json::to_vec(doc).unwrap()).unwrap();
        let (aes, room) = cipher(secret).unwrap();
        let iv = [7u8; 12];
        let body = aes.encrypt(Nonce::from_slice(&iv), Payload { msg: &gz.finish().unwrap(), aad: room.as_bytes() }).unwrap();
        base64::engine::general_purpose::STANDARD.encode([&iv[..], &body[..]].concat()).into_bytes()
    }

    #[test]
    fn only_the_scanned_key_opens_a_library() {
        let mut doc = TransferDoc::default();
        doc.likes.insert("aaaaaaaaaaa".into(), 5);
        let secret = new_secret();
        let mut sealed = pack(&doc, &secret);
        assert_eq!(unpack(&sealed, &secret).unwrap().likes["aaaaaaaaaaa"], 5);
        assert!(unpack(&sealed, &new_secret()).is_none());
        let last = sealed.len() - 6;
        sealed[last] = if sealed[last] == b'A' { b'B' } else { b'A' };
        assert!(unpack(&sealed, &secret).is_none(), "tampered data is refused");
    }

    #[test]
    fn base32_matches_the_phone() {
        assert_eq!(base32(b"foobar"), "MZXW6YTBOI");
        assert_eq!(base32(&[0xff; 16]).len(), 26);
        let rows = qr_rows("k4a1;192.168.1.5;50000;MZXW6YTBOIMZXW6YTBOIMZXW6Y").unwrap();
        assert_eq!(rows.len(), rows[0].len());
    }
}
