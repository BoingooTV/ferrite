//! Ferrite: telling others what is playing. Discord's "Listening to"
//! status over its local IPC pipe, and Last.fm scrobbles over its web API.
//! Both run on threads of their own, so the UI never waits on them.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use md5::{Digest, Md5};

/// What Discord is told: the song, or nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: Option<String>,
    /// Unix milliseconds the song started and ends.
    pub start_ms: i64,
    pub end_ms: i64,
}

/// A thread that keeps Discord's status in line with `Some(activity)`.
pub struct Discord {
    updates: Sender<Option<Activity>>,
}

impl Discord {
    pub fn start(client_id: String) -> Self {
        let (updates, receiver) = channel();
        std::thread::Builder::new()
            .name("discord-presence".into())
            .spawn(move || discord_thread(&client_id, &receiver))
            .ok();
        Self { updates }
    }

    pub fn set(&self, activity: Option<Activity>) {
        let _ = self.updates.send(activity);
    }
}

fn discord_thread(client_id: &str, updates: &Receiver<Option<Activity>>) {
    let mut wanted: Option<Activity> = None;
    loop {
        // Waits for the next change, or retries a lost pipe every 15 seconds.
        match updates.recv_timeout(Duration::from_secs(15)) {
            Ok(activity) => wanted = activity,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
        }
        while let Ok(activity) = updates.try_recv() {
            wanted = activity;
        }
        let Some(mut pipe) = connect(client_id) else {
            continue;
        };
        if send_activity(&mut pipe, wanted.as_ref()).is_err() {
            continue;
        }
        // Holds the pipe while it works; any error drops back to connecting.
        loop {
            match updates.recv() {
                Ok(activity) => {
                    wanted = activity;
                    while let Ok(activity) = updates.try_recv() {
                        wanted = activity;
                    }
                    if send_activity(&mut pipe, wanted.as_ref()).is_err() {
                        break;
                    }
                }
                Err(_) => return,
            }
        }
    }
}

fn connect(client_id: &str) -> Option<std::fs::File> {
    (0..10).find_map(|index| {
        let mut pipe = std::fs::OpenOptions::new().read(true).write(true).open(pipe_path(index)).ok()?;
        let hello = serde_json::json!({ "v": 1, "client_id": client_id });
        write_frame(&mut pipe, 0, &hello).ok()?;
        read_frame(&mut pipe).ok()?;
        Some(pipe)
    })
}

#[cfg(windows)]
fn pipe_path(index: usize) -> String {
    format!(r"\\.\pipe\discord-ipc-{index}")
}

#[cfg(not(windows))]
fn pipe_path(index: usize) -> String {
    let base = std::env::var("XDG_RUNTIME_DIR")
        .or_else(|_| std::env::var("TMPDIR"))
        .unwrap_or_else(|_| "/tmp".into());
    format!("{base}/discord-ipc-{index}")
}

fn send_activity(pipe: &mut std::fs::File, activity: Option<&Activity>) -> std::io::Result<()> {
    let activity = activity.map(|song| {
        let mut assets = serde_json::json!({ "large_text": song.album });
        if let Some(url) = &song.art_url {
            assets["large_image"] = url.clone().into();
        }
        serde_json::json!({
            // 2 is "Listening to".
            "type": 2,
            "details": song.title,
            "state": format!("by {}", song.artist),
            "timestamps": { "start": song.start_ms, "end": song.end_ms },
            "assets": assets,
        })
    });
    let message = serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": std::process::id(), "activity": activity },
        "nonce": jiff::Timestamp::now().as_millisecond().to_string(),
    });
    write_frame(pipe, 1, &message)?;
    read_frame(pipe).map(drop)
}

fn write_frame(pipe: &mut std::fs::File, op: u32, body: &serde_json::Value) -> std::io::Result<()> {
    use std::io::Write;
    let body = body.to_string();
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend_from_slice(&op.to_le_bytes());
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(body.as_bytes());
    pipe.write_all(&frame)
}

fn read_frame(pipe: &mut std::fs::File) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut header = [0u8; 8];
    pipe.read_exact(&mut header)?;
    let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if length > 64 * 1024 {
        return Err(std::io::Error::other("Discord sent an oversized frame"));
    }
    let mut body = vec![0; length];
    pipe.read_exact(&mut body)?;
    Ok(body)
}

// ---------------------------------------------------------------- Last.fm

const LASTFM: &str = "https://ws.audioscrobbler.com/2.0/";

/// The API key and secret from the user's own Last.fm API account.
#[derive(Clone, Debug)]
pub struct LastFmKeys {
    pub api_key: String,
    pub secret: String,
}

/// A finished Last.fm call the UI wants to hear about.
#[derive(Debug)]
pub enum LastFmReply {
    /// A token to approve at this address.
    Approve { token: String, url: String },
    /// The approved session's key, to keep.
    Session(String),
    Failed(String),
}

pub type Replies = Arc<Mutex<Vec<LastFmReply>>>;

/// Last.fm's signature: the parameters sorted by name, joined as name and
/// value, then the secret, hashed with MD5. `format` is left out.
pub fn sign(params: &[(&str, &str)], secret: &str) -> String {
    let mut sorted: Vec<_> = params.iter().filter(|(name, _)| *name != "format").collect();
    sorted.sort_by_key(|(name, _)| *name);
    let mut text = String::new();
    for (name, value) in sorted {
        text.push_str(name);
        text.push_str(value);
    }
    text.push_str(secret);
    hex(&Md5::digest(text.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn call(keys: &LastFmKeys, params: &[(&str, &str)], post: bool) -> Result<serde_json::Value, String> {
    let mut all: Vec<(&str, &str)> = params.to_vec();
    all.push(("api_key", &keys.api_key));
    let signature = sign(&all, &keys.secret);
    all.push(("api_sig", &signature));
    all.push(("format", "json"));
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|error| error.to_string())?;
    let request = if post { client.post(LASTFM).form(&all) } else { client.get(LASTFM).query(&all) };
    let json: serde_json::Value = request
        .send()
        .and_then(reqwest::blocking::Response::json)
        .map_err(|error| error.to_string())?;
    match json.get("message").and_then(serde_json::Value::as_str) {
        Some(message) if json.get("error").is_some() => Err(message.to_string()),
        _ => Ok(json),
    }
}

/// Starts the sign-in: asks for a token for the user to approve in a browser.
pub fn lastfm_begin(keys: LastFmKeys, replies: Replies) {
    std::thread::spawn(move || {
        let reply = match call(&keys, &[("method", "auth.getToken")], false) {
            Ok(json) => match json.get("token").and_then(serde_json::Value::as_str) {
                Some(token) => LastFmReply::Approve {
                    url: format!("https://www.last.fm/api/auth/?api_key={}&token={token}", keys.api_key),
                    token: token.to_string(),
                },
                None => LastFmReply::Failed("Last.fm sent no token".into()),
            },
            Err(error) => LastFmReply::Failed(error),
        };
        push(&replies, reply);
    });
}

/// Finishes the sign-in once the token has been approved.
pub fn lastfm_finish(keys: LastFmKeys, token: String, replies: Replies) {
    std::thread::spawn(move || {
        let reply = match call(&keys, &[("method", "auth.getSession"), ("token", &token)], false) {
            Ok(json) => match json.pointer("/session/key").and_then(serde_json::Value::as_str) {
                Some(key) => LastFmReply::Session(key.to_string()),
                None => LastFmReply::Failed("Last.fm sent no session".into()),
            },
            Err(error) => LastFmReply::Failed(error),
        };
        push(&replies, reply);
    });
}

/// A song for Last.fm.
#[derive(Clone, Debug)]
pub struct Track {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration_s: u32,
}

/// Tells Last.fm what is playing now. Failures only go to the log.
pub fn lastfm_now_playing(keys: LastFmKeys, session: String, track: Track) {
    std::thread::spawn(move || {
        let duration = track.duration_s.to_string();
        let params = [
            ("method", "track.updateNowPlaying"),
            ("artist", track.artist.as_str()),
            ("track", track.title.as_str()),
            ("album", track.album.as_str()),
            ("duration", duration.as_str()),
            ("sk", session.as_str()),
        ];
        if let Err(error) = call(&keys, &params, true) {
            log::debug!("Last.fm now playing failed: {error}");
        }
    });
}

/// Scrobbles a play that started at `started` (Unix seconds).
pub fn lastfm_scrobble(keys: LastFmKeys, session: String, track: Track, started: i64) {
    std::thread::spawn(move || {
        let timestamp = started.to_string();
        let params = [
            ("method", "track.scrobble"),
            ("artist", track.artist.as_str()),
            ("track", track.title.as_str()),
            ("album", track.album.as_str()),
            ("timestamp", timestamp.as_str()),
            ("sk", session.as_str()),
        ];
        if let Err(error) = call(&keys, &params, true) {
            log::debug!("Last.fm scrobble failed: {error}");
        }
    });
}

fn push(replies: &Replies, reply: LastFmReply) {
    if let Ok(mut list) = replies.lock() {
        list.push(reply);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signature_sorts_names_and_leaves_out_the_format() {
        let expected = hex(&Md5::digest(b"api_keyKmethodauth.getTokenS"));
        assert_eq!(sign(&[("method", "auth.getToken"), ("format", "json"), ("api_key", "K")], "S"), expected);
    }
}
