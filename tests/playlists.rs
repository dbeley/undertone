//! Playlist keys against a tiny local server, so no demo server is needed.

use std::io::{Read, Write};
use std::net::TcpListener;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use undertone::app::{App, View};
use undertone::art::ArtService;
use undertone::config::{Palette, Settings};
use undertone::player::NullPlayer;
use undertone::render::{ArtProtocol, CellSize};
use undertone::subsonic::{Playlist, SubsonicClient, SubsonicConfig};

const PLAYLIST_JSON: &str = include_str!("fixtures/playlist.json");

fn serve_playlist() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{PLAYLIST_JSON}",
                PLAYLIST_JSON.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    format!("http://{addr}")
}

fn app_for(server: &str) -> App {
    let dir = std::env::temp_dir().join(format!(
        "undertone-playlists-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let settings = Settings {
        server: server.to_string(),
        username: "demo".into(),
        password: "demo".into(),
        scrobble: false,
        auto_dj: false,
        palette: Palette::Partial,
        cache_dir: dir.clone(),
        cache_bytes: 1 << 20,
        mpv_binary: std::path::PathBuf::from("mpv"),
        backdrop: [0, 0, 0],
    };
    let client = SubsonicClient::new(SubsonicConfig {
        server: server.to_string(),
        username: "demo".into(),
        password: "demo".into(),
    });
    let art = ArtService::from_settings(ArtProtocol::Symbols, &dir, 1 << 20, None).expect("art");
    App::new(
        client,
        settings,
        Box::new(NullPlayer::new()),
        art,
        ArtProtocol::Symbols,
        CellSize::FALLBACK,
        70,
        undertone::listen_later::ListenLater::load(dir.join("ll.json")),
    )
}

fn key(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}

fn playlists_app() -> App {
    let mut app = app_for(&serve_playlist());
    app.playlists = vec![Playlist {
        id: "pl".into(),
        name: "morning".into(),
        song_count: Some(11),
        ..Default::default()
    }];
    app.view = View::Playlists;
    app
}

#[test]
fn l_opens_the_selected_playlist_from_the_list() {
    let mut app = playlists_app();

    app.handle_key(key('l'));

    assert!(app.wait_for_loads(), "the playlist never landed");
    assert_eq!(app.view, View::PlaylistDetail);
    let playlist = app.playlist_detail.as_ref().expect("playlist detail");
    assert_eq!(playlist.entry.len(), 11);
}

#[test]
fn big_s_plays_the_selected_playlist_shuffled_without_opening_it() {
    let mut app = playlists_app();

    app.handle_key(key('S'));

    assert!(app.wait_for_loads(), "the playlist never landed");
    assert_eq!(app.view, View::Playlists, "it stays on the list");
    assert!(app.queue.is_shuffled());
    assert_eq!(app.queue.len(), 11);
    assert_eq!(
        app.now.track.as_ref().map(|track| track.id.clone()),
        app.queue.current().map(|item| item.id.clone())
    );
}
