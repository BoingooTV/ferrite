# Ferrite

A personal fork of [Spotifast](https://github.com/crmne/spotifast): a native Rust Spotify client (egui + librespot, no browser engine). It needs Spotify Premium.

On top of Spotifast, it rebuilds these Spicetify themes, extensions and snippets as native code:

| Source | Here |
|---|---|
| Lucid theme | Glass panels over the blurred album art (`theme.rs`, `ui/lyrics.rs` `app_backdrop`) |
| Rounded 'Now Playing' Bar | Floating rounded player bar (`ui/player_bar.rs`) |
| Rounded Images, Rounded Buttons | Larger corner radii (`theme::RADIUS`) |
| Rotating Cover Art | Spinning round cover while playing (`ui/widgets.rs` `spinning_cover`) |
| Nyan Cat / BMO Progressbar | Sprite on the seek bar; Settings > Appearance > Progress bar (`ui/sprite.rs`) |
| Spicy Lyrics | Accent sweeps across the sung line in full screen lyrics (`ui/lyrics.rs`) |
| Volume Percentage | Volume % beside the slider |
| Auto Skip | Settings > Appearance > Auto skip: skips titles with Remix, Live, and so on |
| Save Playlists | Right-click someone else's playlist > Save a copy |
| Play Next, Full Screen | Already in Spotifast |

The Fix… snippets patch Spotify's own web UI, so they have no counterpart here.

Spicy Lyrics times each word. The lyrics source here times each line, so the sweep spreads over the line.

## Extras

Press Ctrl+K (or Ctrl+P) for the command palette. It finds every command below, your playlists and saved albums, and reads typed commands like `sleep 20` or `alarm 7:30`.

1. Command palette, Ctrl+K
2. Sleep timer: 15 to 90 minutes or any typed length, with a 30 second fade before the pause
3. Sleep when this song ends
4. Alarm: type `alarm 7:30`; the music fades in over 30 seconds while the app is open
5. Focus timer: 25 minutes of work, then a 5 minute break that fades the music out
6. Timer chips under the title bar show what is running; a click opens the palette
7. Surprise me: shuffles a random playlist or saved album
8. Play my top tracks, from the local stats
9. Number keys 0 to 9 jump to 0 to 90 percent of the song
10. Shift+Space fades out and pauses, or plays and fades in
11. Speed dial: Ctrl+1 to Ctrl+9 play the first nine playlists
12. Listening stats kept in the settings file and never sent anywhere
13. Stats window: today, this week, all time, the last 14 days, top songs and artists, best day, this session
14. Daily listening streak, with a note on the first counted play of the day
15. Home greeting line with today's listening and the streak
16. "Up next" note above the player 10 seconds before a song ends
17. The queue panel says when the queue runs out
18. Hearts rise from the cover when you like the song
19. A hairline round the player island swells with the bass (spectrum visualizer on)
20. A new song's cover fades up from dark
21. Hover the player cover for a large preview of the art
22. Party mode: the Konami code (up up down down left right left right B A) or the palette
23. Screensaver: TV mode after 5 idle minutes while music plays; any key or mouse move returns
24. Accent lock: Rust, Ember, Moss, Tide, Plum or Rose instead of the art's colour
25. Quick-play plugins: `quickplay.json` next to `settings.json` adds your own palette entries, each a `name` with a Spotify link in `play` or a playlist `search`. "Edit quick-play plugins" in the palette creates an example file.

Also in the palette: copy the song and its link, and toggles for the screensaver.

## More extras

Most are in the palette (Ctrl+K). Typed commands: `note <text>`, `tag <word>`, `profile <name>`, `night 22`.

- A-B loop: `[` sets A, `]` sets B, `\` turns it off
- Bookmarks: save a moment in a song or episode and jump back to it
- Queue snapshots: save the queue and restore it later
- Copy link at this second: the `spotify:` link carries `#m:ss`
- Smart resume: the first play after opening paused, or after two quiet hours, fades in over 4 seconds
- Listening calendar of the last 26 weeks in the stats window
- Forgotten favourites: songs played 3+ times but not in the last month, shuffled
- On this day: what you played a year ago today
- Song stories: a note at the 10th, 25th, 50th, 100th and 250th play
- Often skipped: songs skipped more than played; a click skips them from then on (`skip_always` in settings.json)
- Song notes and tags, listed and playable from the palette, shown when the song comes on
- Profiles: `profile gym` saves volume, accent and equalizer; add a `play` link in settings.json
- Accent: follow Windows (re-read every minute)
- Night mode: after the set hour until 07:00 the window dims and a loud volume drops to `night_volume` (25%) once a night
- Each output device keeps its own volume
- Global hotkeys: Ctrl+Alt+Space play/pause, Ctrl+Alt+Right next, Ctrl+Alt+Left previous, Ctrl+Alt+L like
- The taskbar button fills as the song plays
- The tray tooltip shows the song and the time left
- Wallpaper: the cover, blurred, as the desktop wallpaper, once or following the song; "Restore my wallpaper" puts yours back
- Startup sound: a two-note sting when the app opens (palette toggle)
- Desktop widget: an always-on-top card with the cover, the song and the line being sung; click to play or pause, drag to move
- Monthly recap card, saved as a PNG in Pictures
- Sing-along: full-screen lyrics
- Vinyl mode: crackle, hiss and a soft top end on local playback
- Discord "Listening to": put your Discord application id in `discord_client_id`
- Last.fm scrobbling: put your API key and shared secret in `lastfm_api_key` and `lastfm_signing_key`, then "Connect Last.fm" in the palette

## Verse and light

From the palette (Ctrl+K):

- Verse lyrics: full-screen lyrics in very large type, word by word as they are sung. Five styles: Stack (mixed sizes), Lean (words tilt in), Ghost (fading copies), Type (letters one by one) and Rise (lines float up). Lyrics are timed per line, so each word's time is worked out from its length, with a breath after commas. With reduced motion on, the line shows plainly with the sung words lit
- The karaoke sweep in the lyrics panel now moves word by word
- Edge light: a click-through glow around one screen in the cover's colours, swelling with the bass. It fades out on pause, then stops drawing. "Edge light on screen N" moves it
- Tray cover: the cover in the tray, with a ring that lights with the bass
- On battery the light and the tray ring update less often; the edge light hides behind full-screen games, videos and presentations

The beat comes from local playback, the same sound the visualizer uses. With nothing to hear, the glow stays soft and only drifts.

## Look

- Progress bar styles: Line, Wave (the song's loudness as bars, learned as it plays, the loudest part in the accent), Groove (a rolling mini record), Pulse (thickens on the beat), Lyrics (a tick at each line, taller for lines that come back; hover shows the line)
- Volume styles: Line, Steps, Ramp
- Cover styles: Disc, Square, Pulse (swells on the beat), Vinyl (grooves and glints, the cover as the label)
- Six themes: Ferrite, Ferrite Light, Patina, Cobalt, Ember Night, Brass. They install into the themes folder once and stay yours to edit
- All in Settings > Appearance, or type "Progress bar", "Volume", "Cover" or "Theme" in the palette

## Lab

- Practice: slow a song down or shift its key, cut the vocals, loop one lyric line
- Per-song memory: speed, key and loop come back with the song
- Tempo and key of each song, worked out as it plays; harmonic next picks a song in a matching key
- Beat fade ends a song on the bar; intro skip jumps past long intros
- Lyric search, lyric cards (Ctrl+Shift+L saves the line as a picture), memory mode (repeated lines stay blank until sung)
- Full screen lyrics count down instrumental breaks with three dots
- No-vocals focus timer, sunrise alarm, Dynamic Lighting, lock pause, call duck, a daily hearing dose, a year in colour

## Third batch

- Jump to the chorus, loop the chorus, skip to the drop
- Back one lyric line (Alt+Left), drill a random line, copy the line, copy a link to this moment
- Preview mode: 15 seconds from the middle of each song in turn
- End trim: skips silence and long fade-outs at a song's end
- Ear guard: after 20 minutes paused, the music comes back quietly and rises over 6 seconds
- Speed ramp: each pass of an A-B loop plays 5% faster, up to full speed, with a pass counter
- Tap tempo (Alt+T), stop after 1, 3 or 5 songs, when the queue ends
- Back to a skipped song where you left it
- Tempo lock: skips songs far from the locked tempo
- Song stats: lines, words, energy, tempo and key
- Toasts for a third play today, your longest session, and an hourly recap; the stats window shows the longest session and the day's first song

## Updates

Ferrite updates itself from the releases of this repository, once it has its own signing key:

1. `node packaging/ferrite/new-update-key.mjs` writes the public key to `assets/update-public-key.hex` and stores the private key as the `FERRITE_UPDATE_SIGNING_KEY` repository secret
2. Commit the key, bump `version` in `Cargo.toml`, push a matching tag (`v0.18.1`)
3. `.github/workflows/ferrite-release.yml` builds, signs `checksums.txt` and publishes the release

Until step 1 the update check stays off, because no release could verify against Spotifast's key.

## Build

```powershell
cargo build --release --no-default-features --features soloist-native-audio
Copy-Item target\release\spotifast.exe "dist\Ferrite.exe"
```

`packaging\windows\install-shortcuts.ps1` then makes Start menu and desktop shortcuts with the vinyl logo.

The default `milkdrop` feature needs vcpkg and glew, so this build leaves it out.
