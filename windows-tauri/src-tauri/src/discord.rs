//! "Playing K4 Audio" on the user's Discord profile (port of `DiscordPresence.kt`): talks to the
//! Discord desktop app over its local pipe, only while the setting is on. No account, no token.
//! Survives Discord starting after K4 Audio or restarting during playback.

use crate::models::Track;
use crate::player::Player;
use crate::settings::SettingsStore;
use crate::{log, util};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};

const APP_ID: &str = "1559966291790667868";
const LOGO: &str = "https://k4audio.vercel.app/icon-192.png";
const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const IO_TIMEOUT: Duration = Duration::from_millis(2500);

pub async fn run(player: Arc<Player>, settings: Arc<SettingsStore>) {
    let mut pipe: Option<NamedPipeClient> = None;
    let mut sent = String::new();
    loop {
        let wanted = settings.discord_presence();
        if !wanted {
            pipe = None;
            sent.clear();
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        }
        let state = player.status();
        if pipe.is_none() && state.current.is_some() {
            pipe = connect().await;
            sent.clear();
        }
        if let Some(p) = pipe.as_mut() {
            // The start time moves with seeks; rounding keeps normal playback from counting as a change.
            let start = util::now_ms() - (state.position_seconds * 1000.0) as i64;
            let key = match &state.current {
                None => "idle".to_string(),
                Some(t) if state.playing => format!("play|{}|{}|{}", t.id, (start + 2_000) / 4_000, state.duration_seconds as i64),
                Some(t) => format!("pause|{}", t.id),
            };
            if key != sent {
                let nonce = util::now_ms().to_string();
                let frame = json!({
                    "cmd": "SET_ACTIVITY", "nonce": nonce,
                    "args": { "pid": std::process::id(), "activity": activity(state.current.as_ref(), state.playing, start, state.duration_seconds) }
                });
                match exchange(p, OP_FRAME, &frame).await {
                    Some((OP_FRAME, reply)) => {
                        if activity_accepted(&reply, &nonce) {
                            sent = key;
                        } else {
                            log::warn("Discord", "Activity update was not acknowledged; will retry");
                        }
                    }
                    _ => pipe = None,
                }
            }
        }
        // Poll less often while the player is idle or paused.
        let pause = if state.playing { 4 } else { 8 };
        tokio::time::sleep(Duration::from_secs(pause)).await;
    }
}

fn activity_accepted(reply: &str, nonce: &str) -> bool {
    serde_json::from_str::<Value>(reply).is_ok_and(|value| {
        value["cmd"] == "SET_ACTIVITY" && value["nonce"] == nonce && value["evt"].is_null()
    })
}

async fn connect() -> Option<NamedPipeClient> {
    for i in 0..10 {
        let Ok(mut p) = ClientOptions::new().open(format!(r"\\.\pipe\discord-ipc-{i}")) else { continue };
        if let Some((OP_FRAME, _)) = exchange(&mut p, OP_HANDSHAKE, &json!({ "v": 1, "client_id": APP_ID })).await {
            log::info("Discord", "Connected to Discord");
            return Some(p);
        }
    }
    None
}

/// Sends one frame and reads Discord's answer; None when the pipe is dead or silent.
async fn exchange(p: &mut NamedPipeClient, op: u32, body: &Value) -> Option<(u32, String)> {
    let work = async {
        let body = body.to_string().into_bytes();
        let mut frame = Vec::with_capacity(8 + body.len());
        frame.extend(op.to_le_bytes());
        frame.extend((body.len() as u32).to_le_bytes());
        frame.extend(body);
        p.write_all(&frame).await.ok()?;
        let op = p.read_u32_le().await.ok()?;
        let len = p.read_u32_le().await.ok().filter(|l| *l <= 1_000_000)?;
        let mut reply = vec![0; len as usize];
        p.read_exact(&mut reply).await.ok()?;
        Some((op, String::from_utf8_lossy(&reply).into_owned()))
    };
    tokio::time::timeout(IO_TIMEOUT, work).await.ok().flatten()
}

/// Discord wants 2..=128 characters.
fn fit(text: &str) -> String {
    let mut t: String = text.trim().chars().take(128).collect();
    while t.chars().count() < 2 {
        t.push(' ');
    }
    t
}

fn activity(track: Option<&Track>, playing: bool, start_ms: i64, duration_seconds: f64) -> Value {
    let buttons = json!([
        { "label": "Get K4 Audio", "url": "https://k4audio.vercel.app" },
        { "label": "Meet the Developer", "url": "https://kartiklangwan.runs-on.dev" }
    ]);
    let Some(t) = track else {
        return json!({ "type": 0, "details": "Browsing music", "state": "Your music. Every screen.",
            "assets": { "large_image": LOGO, "large_text": "K4 Audio" }, "buttons": buttons });
    };
    let artists = t.artists.as_deref().filter(|a| !a.trim().is_empty()).unwrap_or("K4 Audio");
    let state = if playing { fit(artists) } else { fit(&format!("Paused · {artists}")) };
    let cover = t.thumbnail_url.as_deref().filter(|u| u.starts_with("https://") && u.len() <= 256);
    let mut assets = json!({ "large_image": cover.unwrap_or(LOGO), "large_text": fit(t.album.as_deref().unwrap_or(&t.title)) });
    if cover.is_some() {
        assets["small_image"] = json!(LOGO);
        assets["small_text"] = json!(if playing { "K4 Audio" } else { "Paused" });
    }
    let mut a = json!({ "type": 0, "details": fit(&t.title), "state": state, "assets": assets, "buttons": buttons });
    if playing && duration_seconds > 0.0 {
        a["timestamps"] = json!({ "start": start_ms, "end": start_ms + (duration_seconds * 1000.0) as i64 });
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_requires_an_acknowledgement_for_the_current_request() {
        assert!(activity_accepted(r#"{"cmd":"SET_ACTIVITY","evt":null,"nonce":"1"}"#, "1"));
        assert!(!activity_accepted(r#"{"cmd":"SET_ACTIVITY","evt": "ERROR","nonce":"1"}"#, "1"));
        assert!(!activity_accepted(r#"{"cmd":"DISPATCH","evt":"READY"}"#, "1"));
        assert!(!activity_accepted(r#"{"cmd":"SET_ACTIVITY","nonce":"0"}"#, "1"));
    }

    #[test]
    fn activity_fits_discords_limits_and_never_sends_local_covers() {
        let mut t = Track::new("local:C:\\x.mp3", "A");
        t.thumbnail_url = Some("C:\\covers\\x.jpg".into());
        let a = activity(Some(&t), true, 1000, 10.0);
        assert_eq!(a["details"], "A ");
        assert_eq!(a["assets"]["large_image"], LOGO);
        assert_eq!(a["timestamps"]["end"], 11_000);
        assert!(!a.to_string().contains("covers"));
        assert!(activity(Some(&t), false, 0, 10.0).get("timestamps").is_none());
        assert_eq!(fit(&"é".repeat(300)).chars().count(), 128);
    }
}
