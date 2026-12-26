//! Pages must not freeze the interface while the server answers.
//!
//! The fake server here sleeps before every response, so a synchronous fetch
//! would show up as a stalled call. Each test asserts two things: the action
//! returns immediately, and the page is there once the background answer has
//! been spliced in by `pump`.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use undertone::app::{App, View};
use undertone::art::ArtService;
use undertone::config::{Palette, Settings};
use undertone::player::NullPlayer;
use undertone::render::{ArtProtocol, CellSize};
use undertone::subsonic::{Album, SubsonicClient, SubsonicConfig};

/// How long the server takes to answer anything.
const DELAY: Duration = Duration::from_millis(500);

/// A server slow enough that a blocking call is unmistakable.
struct SlowServer {
    base: String,
}

impl SlowServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");

        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                std::thread::spawn(move || {
                    let mut buf = [0u8; 8192];
                    let read = stream.read(&mut buf).unwrap_or(0);
                    let request = String::from_utf8_lossy(&buf[..read]).to_string();
                    let path = request
                        .lines()
                        .next()
                        .and_then(|line| line.split_whitespace().nth(1))
                        .unwrap_or("/")
                        .to_string();
                    let (route, query) = path.split_once('?').unwrap_or((&path, ""));
                    let param = |name: &str| -> usize {
                        query
                            .split('&')
                            .filter_map(|pair| pair.split_once('='))
                            .find(|(key, _)| *key == name)
                            .and_then(|(_, value)| value.parse().ok())
                            .unwrap_or(0)
                    };

                    std::thread::sleep(DELAY);

                    let endpoint = route.rsplit('/').next().unwrap_or("");
                    let endpoint = endpoint.strip_suffix(".view").unwrap_or(endpoint);
                    let payload = match endpoint {
                        "getAlbumList2" => album_page(param("offset")),
                        "getAlbum" => r#""album":{"id":"al-1","name":"Album One","song":[{"id":"s-1","title":"Song One","duration":100}]}"#.to_string(),
                        "getArtist" => r#""artist":{"id":"ar-1","name":"Artist One","album":[{"id":"al-1","name":"Album One"}]}"#.to_string(),
                        "getArtistInfo2" => r#""artistInfo2":{}"#.to_string(),
                        "getTopSongs" => r#""topSongs":{"song":[]}"#.to_string(),
                        "getPlaylist" => r#""playlist":{"id":"pl-1","name":"Fixture List","entry":[{"id":"s-1","title":"Song One","duration":100}]}"#.to_string(),
                        _ => r#""error":{"code":0,"message":"unexpected endpoint"}"#.to_string(),
                    };
                    let body = format!(
                        r#"{{"subsonic-response":{{"status":"ok","version":"1.16.1",{payload}}}}}"#
                    );
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(response.as_bytes());
                });
            }
        });

        Self {
            base: format!("http://{addr}"),
        }
    }
}

/// 100 albums on the first page, 20 on the second, then nothing.
fn album_page(offset: usize) -> String {
    let (start, count) = if offset == 0 { (0, 100) } else { (offset, 20) };
    let albums: Vec<String> = (start..start + count)
        .map(|i| format!(r#"{{"id":"al-{i}","name":"Album {i}"}}"#))
        .collect();
    format!(r#""albumList2":{{"album":[{}]}}"#, albums.join(","))
}

fn app_on(server: &SlowServer) -> App {
    let client = SubsonicClient::new(SubsonicConfig {
        server: server.base.clone(),
        username: "demo".into(),
        password: "demo".into(),
    });
    let dir = std::env::temp_dir().join(format!(
        "undertone-async-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let settings = Settings {
        server: server.base.clone(),
        username: "demo".into(),
        password: "demo".into(),
        scrobble: false,
        auto_dj: false,
        palette: Palette::Partial,
        backdrop: [0, 0, 0],
        cache_dir: dir.clone(),
        cache_bytes: 1 << 20,
        mpv_binary: std::path::PathBuf::from("mpv"),
    };
    let art = ArtService::from_settings(ArtProtocol::Symbols, &dir, 1 << 20, None).expect("art");
    App::new(
        client,
        settings,
        Box::new(NullPlayer::new()),
        art,
        ArtProtocol::Symbols,
        CellSize::FALLBACK,
        80,
        undertone::listen_later::ListenLater::load(dir.join("listen-later.json")),
    )
}

/// A call that blocks would take at least `DELAY`; this is the ceiling for one
/// that only starts a thread.
const PROMPT: Duration = Duration::from_millis(250);

#[test]
fn opening_an_artist_returns_at_once_and_lands_when_it_is_ready() {
    let server = SlowServer::start();
    let mut app = app_on(&server);

    let started = Instant::now();
    app.open_artist("ar-1", "Artist One");
    let elapsed = started.elapsed();

    assert!(
        elapsed < PROMPT,
        "opening an artist blocked for {elapsed:?}"
    );
    assert_ne!(app.view, View::ArtistDetail, "the page is not there yet");
    assert!(
        app.busy
            .as_deref()
            .unwrap_or_default()
            .contains("Artist One"),
        "the bar should say what is loading: {:?}",
        app.busy
    );

    assert!(app.wait_for_loads(), "the artist page never landed");
    assert_eq!(app.view, View::ArtistDetail);
    assert_eq!(
        app.artist_detail
            .as_ref()
            .map(|artist| artist.name.as_str()),
        Some("Artist One")
    );
    assert_eq!(app.busy, None, "the loading message goes with the answer");
}

#[test]
fn opening_an_album_returns_at_once_and_lands_when_it_is_ready() {
    let server = SlowServer::start();
    let mut app = app_on(&server);
    app.albums = vec![Album {
        id: "al-1".into(),
        name: "Album One".into(),
        ..Default::default()
    }];

    let started = Instant::now();
    app.open_selected_album();
    let elapsed = started.elapsed();

    assert!(elapsed < PROMPT, "opening an album blocked for {elapsed:?}");
    assert_ne!(app.view, View::AlbumDetail);

    assert!(app.wait_for_loads(), "the album never landed");
    assert_eq!(app.view, View::AlbumDetail);
    assert_eq!(
        app.detail
            .as_ref()
            .map(|album| album.song.first().map(|song| song.title.as_str())),
        Some(Some("Song One"))
    );
}

#[test]
fn the_album_wall_keeps_scrolling_while_the_next_page_is_in_flight() {
    let server = SlowServer::start();
    let mut app = app_on(&server);

    let started = Instant::now();
    app.load_albums();
    let elapsed = started.elapsed();
    assert!(
        elapsed < PROMPT,
        "loading the first page blocked for {elapsed:?}"
    );
    assert!(app.albums.is_empty(), "nothing has arrived yet");

    assert!(app.wait_for_loads(), "the first page never landed");
    assert_eq!(app.albums.len(), App::ALBUM_PAGE);

    // Reaching the end asks for the next page; the cursor keeps moving.
    app.selected = app.albums.len() - 1;
    let started = Instant::now();
    app.maybe_load_more();
    let elapsed = started.elapsed();
    assert!(
        elapsed < PROMPT,
        "fetching the next page blocked for {elapsed:?}"
    );
    assert_eq!(app.albums.len(), App::ALBUM_PAGE, "still the old page");

    assert!(app.wait_for_loads(), "the second page never landed");
    assert_eq!(app.albums.len(), App::ALBUM_PAGE + 20);
    assert!(app.albums_exhausted, "a short page ends the list");
}

#[test]
fn shuffle_playing_a_playlist_returns_at_once_and_lands_when_it_is_ready() {
    use undertone::subsonic::Playlist;

    let server = SlowServer::start();
    let mut app = app_on(&server);
    app.playlists = vec![Playlist {
        id: "pl-1".into(),
        name: "Fixture List".into(),
        song_count: Some(1),
        ..Default::default()
    }];
    app.view = View::Playlists;

    let started = Instant::now();
    app.play_playlist_shuffled();
    let elapsed = started.elapsed();

    assert!(
        elapsed < PROMPT,
        "shuffle-playing a playlist blocked for {elapsed:?}"
    );
    assert!(app.queue.is_empty(), "nothing has arrived yet");

    assert!(app.wait_for_loads(), "the playlist never landed");
    assert!(app.queue.is_shuffled());
    assert_eq!(app.queue.len(), 1);
    assert_eq!(app.view, View::Playlists, "playing does not open the page");
}

#[test]
fn an_artist_answer_after_leaving_the_page_opens_nothing() {
    let server = SlowServer::start();
    let mut app = app_on(&server);

    app.open_artist("ar-1", "Artist One");
    // Walk away before the answer lands: the rail is navigation too.
    app.jump_to_view(View::Albums);
    assert_eq!(app.busy, None, "leaving clears the loading message");

    assert!(app.wait_for_loads(), "the artist answer never landed");
    assert_eq!(app.view, View::Albums, "the stale answer did not navigate");
    assert!(app.artist_detail.is_none());
}
