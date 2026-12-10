//! Queue edits against a player that records what it was asked to do.
//!
//! A queue edit must be an edit of the player's playlist, not a rebuild of it.
//! Replacing the window to reorder two rows reopens the stream: the track is
//! audibly cut, and getting back to the right spot depends on a seek that mpv
//! may drop. These tests pin the incremental commands instead.

use std::sync::{Arc, Mutex};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use undertone::app::{App, View};
use undertone::art::ArtService;
use undertone::config::{Palette, Settings};
use undertone::player::{LoadMode, Player, PlayerError, PlayerEvent, Seek, TrackSource};
use undertone::queue::QueueItem;
use undertone::render::{ArtProtocol, CellSize};
use undertone::subsonic::{SubsonicClient, SubsonicConfig};

/// Records every command the app issues to the player.
#[derive(Default)]
struct RecordingPlayer {
    loads: Arc<Mutex<Vec<LoadMode>>>,
    seeks: Arc<Mutex<Vec<(Seek, f64)>>>,
    moves: Arc<Mutex<Vec<(usize, usize)>>>,
    removals: Arc<Mutex<Vec<usize>>>,
    inserts: Arc<Mutex<Vec<usize>>>,
    events: Vec<PlayerEvent>,
}

impl Player for RecordingPlayer {
    fn load(&mut self, _tracks: &[TrackSource], mode: LoadMode) -> Result<(), PlayerError> {
        self.loads.lock().expect("loads lock").push(mode);
        if mode == LoadMode::Replace {
            self.events.push(PlayerEvent::FileLoaded);
        }
        Ok(())
    }

    fn play(&mut self) -> Result<(), PlayerError> {
        Ok(())
    }

    fn pause(&mut self, _paused: bool) -> Result<(), PlayerError> {
        Ok(())
    }

    fn stop(&mut self) -> Result<(), PlayerError> {
        Ok(())
    }

    fn seek(&mut self, mode: Seek, seconds: f64) -> Result<(), PlayerError> {
        self.seeks.lock().expect("seeks lock").push((mode, seconds));
        Ok(())
    }

    fn set_volume(&mut self, _percent: u8) -> Result<(), PlayerError> {
        Ok(())
    }

    fn set_mute(&mut self, _muted: bool) -> Result<(), PlayerError> {
        Ok(())
    }

    fn next(&mut self) -> Result<(), PlayerError> {
        Ok(())
    }

    fn previous(&mut self) -> Result<(), PlayerError> {
        Ok(())
    }

    fn move_track(&mut self, from: usize, to: usize) -> Result<(), PlayerError> {
        self.moves.lock().expect("moves lock").push((from, to));
        Ok(())
    }

    fn remove_track(&mut self, index: usize) -> Result<(), PlayerError> {
        self.removals.lock().expect("removals lock").push(index);
        Ok(())
    }

    fn insert_next(&mut self, tracks: &[TrackSource]) -> Result<(), PlayerError> {
        self.inserts
            .lock()
            .expect("inserts lock")
            .push(tracks.len());
        Ok(())
    }

    fn drain_events(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut self.events)
    }

    fn shutdown(&mut self) {}
}

fn app_with(player: RecordingPlayer) -> App {
    let dir = std::env::temp_dir().join(format!(
        "undertone-queue-resume-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let settings = Settings {
        server: "http://127.0.0.1:1".into(),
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
    let client = SubsonicClient::new(SubsonicConfig {
        server: settings.server.clone(),
        username: settings.username.clone(),
        password: settings.password.clone(),
    });
    let art = ArtService::from_settings(ArtProtocol::Symbols, &dir, 1 << 20, None).expect("art");
    App::new(
        client,
        settings,
        Box::new(player),
        art,
        ArtProtocol::Symbols,
        CellSize::FALLBACK,
        80,
        undertone::listen_later::ListenLater::load(dir.join("listen-later.json")),
    )
}

fn item(id: &str) -> QueueItem {
    QueueItem {
        id: id.to_string(),
        title: id.to_string(),
        ..Default::default()
    }
}

#[test]
fn reordering_the_queue_moves_one_entry_and_keeps_playing() {
    let loads = Arc::new(Mutex::new(Vec::new()));
    let seeks = Arc::new(Mutex::new(Vec::new()));
    let moves = Arc::new(Mutex::new(Vec::new()));
    let mut app = app_with(RecordingPlayer {
        loads: Arc::clone(&loads),
        seeks: Arc::clone(&seeks),
        moves: Arc::clone(&moves),
        ..Default::default()
    });
    app.queue.replace(vec![item("a"), item("b"), item("c")]);
    app.play_current();
    // Consume the initial load: starting playback legitimately replaces the
    // window once.
    app.pump();
    loads.lock().unwrap().clear();
    seeks.lock().unwrap().clear();

    // Where mpv last reported playback to be.
    app.now.position = 42.0;
    app.view = View::Queue;

    app.move_queue_item(1);

    assert_eq!(
        *moves.lock().unwrap(),
        vec![(0, 1)],
        "the entry is moved in the player's own playlist"
    );
    assert!(
        loads.lock().unwrap().is_empty(),
        "reordering must not replace the window: that restarts the stream"
    );
    assert!(
        seeks.lock().unwrap().is_empty(),
        "nothing was restarted, so nothing needs seeking back"
    );
    assert_eq!(app.now.position, 42.0, "the bar must not jump to 0:00");
    assert_eq!(app.pending_seek, None);
    assert_eq!(
        app.now.track.as_ref().map(|t| t.id.as_str()),
        Some("a"),
        "reordering does not change the track"
    );
    assert_eq!(app.queue.position(), Some(1), "playback followed the row");
}

#[test]
fn removing_a_queued_row_drops_it_without_a_reload() {
    let loads = Arc::new(Mutex::new(Vec::new()));
    let seeks = Arc::new(Mutex::new(Vec::new()));
    let removals = Arc::new(Mutex::new(Vec::new()));
    let mut app = app_with(RecordingPlayer {
        loads: Arc::clone(&loads),
        seeks: Arc::clone(&seeks),
        removals: Arc::clone(&removals),
        ..Default::default()
    });
    app.queue.replace(vec![item("a"), item("b"), item("c")]);
    app.play_current();
    app.pump();
    loads.lock().unwrap().clear();

    app.now.position = 17.0;
    app.view = View::Queue;
    app.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));

    assert_eq!(
        *removals.lock().unwrap(),
        vec![2],
        "the row is dropped from the player's playlist"
    );
    assert!(
        loads.lock().unwrap().is_empty(),
        "removing a neighbour must not restart the track"
    );
    assert!(seeks.lock().unwrap().is_empty());
    assert_eq!(app.now.position, 17.0);
    assert_eq!(app.now.track.as_ref().map(|t| t.id.as_str()), Some("a"));
}
