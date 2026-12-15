<p align="center">
  <img src="assets/ferrite/logo-256.png" alt="Ferrite logo" width="112" height="112">
</p>

<h1 align="center">Ferrite</h1>

<p align="center"><strong>A Spotify client you can tune, practise with and sing along to.</strong><br>Native Rust, no browser engine, about 135 MB of memory.</p>

<p align="center">
  <a href="https://github.com/BoingooTV/ferrite/releases/latest"><strong>Download for Windows</strong></a> ·
  <a href="SPOTIFY-RUST.md">Every feature</a> ·
  <a href="#build-it-yourself">Build it</a>
</p>

<p align="center">
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Built_with-Rust-c4622d" alt="Built with Rust"></a>
  <a href="https://github.com/BoingooTV/ferrite/releases/latest"><img src="https://img.shields.io/github/v/release/BoingooTV/ferrite?color=c4622d" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-24292f" alt="MIT license"></a>
</p>

![Ferrite showing a playlist with the queue open, the Wave progress bar and stepped volume](docs/ferrite/home.png)

Ferrite plays your Spotify library through [librespot](https://github.com/librespot-org/librespot), drawn with [egui](https://www.egui.rs). On top of a fast, native player it adds tools no other client has: a progress bar that shows where the song gets loud, lyrics you can loop and drill line by line, practice speed and key, and a player that knows a song's tempo and key.

**Playback needs Spotify Premium.** Free accounts can browse and search.

## Lyrics that do more

![Full screen lyrics with a tick on the progress bar for each line](docs/ferrite/lyrics.png)

- **Verse:** full screen lyrics in very large type, sung word by word, in five styles
- **Jump to the chorus** or loop it, drill a random line, or step back one line with Alt+Left
- **Memory mode:** repeated lines stay blank until they are sung, to learn the words
- **Lyrics progress bar:** a tick at every line, taller where a line comes back; hover to read it
- **Lyric cards:** Ctrl+Shift+L saves the current line as a picture
- Instrumental breaks count down with three dots

## A player bar you can choose

![The home page with the lyrics panel, the Groove progress bar and the volume ramp](docs/ferrite/groove.png)

| | Styles |
|---|---|
| Progress | Line, Wave (the song's loudness, the drop in the accent), Groove (a rolling record), Pulse (beats with the music), Lyrics |
| Volume | Line, Steps, Ramp |
| Cover | Disc, Square, Pulse, Vinyl |
| Theme | Ferrite, Ferrite Light, Patina, Cobalt, Ember Night, Brass, or a live scheme from the album art |

Change them in Settings > Appearance, or type "Progress bar", "Volume", "Cover" or "Theme" in the command palette (Ctrl+K).

## Practice and listening tools

- **Practice:** slow a song down, shift its key, cut the vocals, loop A to B. **Speed ramp** plays each pass 5% faster
- **Per-song memory:** speed, key and loop come back with the song
- **Tempo and key** of every song, worked out as it plays. **Harmonic next** picks a song in a matching key; **tempo lock** keeps to one tempo; **tap tempo** with Alt+T
- **Skip to the drop**, **preview mode** (15 seconds of each song), **end trim** (skips silent or long fade-out endings), **intro skip**
- **Ear guard:** after a long pause the music comes back quietly
- **Stop after** 1, 3 or 5 songs, and **when does the queue end?**
- **Back to a skipped song** where you left it

## Around the room

![TV mode: the cover, song and Wave progress bar large enough to read across a room](docs/ferrite/tv.png)

- **TV mode** for a second screen or across the room
- **Edge light:** a glow around your screen in the cover's colours, swelling with the bass
- **Dynamic Lighting** for supported keyboards and mice, and a **sunrise alarm**
- **Stats:** a listening calendar, a year in colour, your longest session, the day's first song, a daily hearing dose
- A desktop widget, tray cover, Discord status and Last.fm scrobbling

Most of it lives in the command palette: press Ctrl+K and type. The full list is in [SPOTIFY-RUST.md](SPOTIFY-RUST.md).

## Install

Download the zip from the [latest release](https://github.com/BoingooTV/ferrite/releases/latest), unpack it and run `ferrite.exe`, or run the setup program for a Start menu entry. Ferrite updates itself: each release is signed, and an installed copy checks the signature before it installs anything.

## Build it yourself

```powershell
cargo build --release --no-default-features --features soloist-native-audio
```

The binary is `target\release\ferrite.exe`. `packaging\windows\install-shortcuts.ps1` adds Start menu and desktop shortcuts.

## Credits

Ferrite is made by Julian Ronchetti. It is built on [Spotifast](https://github.com/crmne/spotifast) by Carmine Paolino, which supplies the player, Spotify sign-in and much of the interface. Ferrite is an independent project, not affiliated with or endorsed by Spotify AB. Spotify is a trademark of Spotify AB.

Released under the [MIT License](LICENSE).
