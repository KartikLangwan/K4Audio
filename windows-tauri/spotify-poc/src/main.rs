//! Interactive demo for the librespot POC. Runtime is NOT VERIFIED until a
//! human completes the browser OAuth step with their own Premium account
//! (see RUN.md). Decoded PCM is counted and discarded - nothing is saved.

use std::{
    env,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

use k4_spotify_poc::{PcmChunk, PocConfig, PocEvent, login_oauth};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    sync::broadcast::error::RecvError,
};

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let initial_track = args.first().cloned();

    // PCM counting thread: drains the sink channel, discards audio.
    // Bounded: if this thread ever lags, the sink drops chunks (try_send)
    // instead of the machine accumulating unbounded decoded audio.
    let (pcm_tx, pcm_rx) = mpsc::sync_channel::<PcmChunk>(64);
    let chunk_count = Arc::new(AtomicU64::new(0));
    let sample_count = Arc::new(AtomicU64::new(0));
    {
        let chunks = Arc::clone(&chunk_count);
        let samples = Arc::clone(&sample_count);
        std::thread::spawn(move || {
            for chunk in pcm_rx {
                chunks.fetch_add(1, Ordering::Relaxed);
                samples.fetch_add(chunk.samples.len() as u64, Ordering::Relaxed);
            }
        });
    }

    let mut config = PocConfig {
        pcm_sender: Some(pcm_tx),
        ..PocConfig::default()
    };
    if let Ok(port) = env::var("K4_SPOTIFY_OAUTH_PORT") {
        if let Ok(port) = port.parse() {
            config.oauth_port = port;
        }
    }
    if let Ok(client_id) = env::var("K4_SPOTIFY_CLIENT_ID") {
        if !client_id.is_empty() {
            config.oauth_client_id = Some(client_id);
        }
    }

    eprintln!("spotify-poc: logging in (browser OAuth on first run)...");
    let client = match login_oauth(config).await {
        Ok(client) => client,
        Err(e) => {
            eprintln!("login failed: {e}");
            std::process::exit(1);
        }
    };
    eprintln!("spotify-poc: logged in. Commands: play <id|uri|url>, pause, resume, seek <secs>, stop, pos, search <query>, meta <id>, quit");

    let mut events = client.subscribe_events();
    if let Some(track) = &initial_track {
        match client.play_track(track) {
            Ok(uri) => eprintln!("playing {uri}"),
            Err(e) => {
                eprintln!("play failed: {e}");
                std::process::exit(1);
            }
        }
    }

    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdin_open = true;
    loop {
        tokio::select! {
            event = events.recv() => {
                match event {
                    Ok(event) => {
                        eprintln!("event: {event:?}");
                        eprintln!(
                            "pcm so far: {} chunks, {} samples",
                            chunk_count.load(Ordering::Relaxed),
                            sample_count.load(Ordering::Relaxed),
                        );
                        // In one-shot (track argument) mode, stop after the
                        // track ends or is unavailable (e.g. audio-key refusal).
                        if initial_track.is_some()
                            && matches!(event, PocEvent::Ended { .. } | PocEvent::Unavailable { .. })
                        {
                            break;
                        }
                    }
                    Err(RecvError::Lagged(n)) => eprintln!("event stream lagged, missed {n} events"),
                    Err(RecvError::Closed) => break,
                }
            }
            line = lines.next_line(), if stdin_open => {
                match line {
                    Ok(Some(line)) => {
                        if !handle_command(&client, &line).await {
                            break;
                        }
                    }
                    Ok(None) => {
                        stdin_open = false;
                        if initial_track.is_none() {
                            break;
                        }
                        // One-shot mode: keep waiting for the end event.
                    }
                    Err(e) => {
                        eprintln!("stdin error: {e}");
                        break;
                    }
                }
            }
        }
    }

    client.stop();
    eprintln!(
        "done. pcm chunks: {}, samples: {} (not saved)",
        chunk_count.load(Ordering::Relaxed),
        sample_count.load(Ordering::Relaxed),
    );
}

/// Returns false when the demo should exit (`quit`/`exit`).
async fn handle_command(client: &k4_spotify_poc::SpotifyClient, line: &str) -> bool {
    let mut parts = line.trim().splitn(2, char::is_whitespace);
    let command = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim();
    match command {
        "" => true,
        "quit" | "exit" => false,
        "help" => {
            eprintln!("commands: play <id|uri|url> | pause | resume | seek <secs> | stop | pos | search <query> | meta <id> | quit");
            true
        }
        "play" => {
            match client.play_track(rest) {
                Ok(uri) => eprintln!("playing {uri}"),
                Err(e) => eprintln!("play failed: {e}"),
            }
            true
        }
        "pause" => {
            client.pause();
            true
        }
        "resume" => {
            client.resume();
            true
        }
        "seek" => {
            match rest.parse::<u64>() {
                Ok(secs) => client.seek(Duration::from_secs(secs)),
                Err(_) => eprintln!("usage: seek <secs>"),
            }
            true
        }
        "stop" => {
            client.stop();
            true
        }
        "pos" => {
            eprintln!(
                "position: {:?} track: {:?}",
                client.position(),
                client.current_track()
            );
            true
        }
        "search" => {
            match client.search(rest, 5).await {
                Ok(hits) => {
                    for hit in hits {
                        eprintln!("{} - {} ({})", hit.artists, hit.name, hit.uri);
                    }
                }
                Err(e) => eprintln!("search failed: {e}"),
            }
            true
        }
        "meta" => {
            match client.resolve_metadata(rest).await {
                Ok(meta) => eprintln!("meta: {meta:?}"),
                Err(e) => eprintln!("meta failed: {e}"),
            }
            true
        }
        other => {
            eprintln!("unknown command `{other}` (try `help`)");
            true
        }
    }
}
