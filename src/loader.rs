//! Background page fetches.
//!
//! Every request that opens a page used to run on the UI thread, with a
//! thirty-second transport timeout: a slow server did not make the screen
//! sluggish, it stopped taking keys altogether. The same was true of the
//! album list's next page and of auto DJ.
//!
//! A `Loader` owns the reply channel and the count of outstanding jobs. The UI
//! thread starts a job, never waits, and splices the answer in from `pump` -
//! the same shape auto DJ already uses. Results carry the identity of the
//! request that produced them so an answer the user has walked away from is
//! dropped instead of opening a page they no longer asked for.

use std::sync::mpsc::{self, Receiver, Sender};

use crate::app::Location;
use crate::subsonic::{
    Album, ArtistDetail, ArtistInfo, ArtistsIndex, Playlist, SearchResult, Song, Starred,
};

/// A whole artist page, fetched in one job.
///
/// The albums come from `getArtist` and are required; the biography and similar
/// artists come from `getArtistInfo2` and the top songs from `getTopSongs`.
/// Both are optional, and a failure of either must not sink the page.
pub struct ArtistLoaded {
    pub detail: ArtistDetail,
    pub info: Option<ArtistInfo>,
    pub songs: Vec<Song>,
}

/// A finished background fetch.
///
/// `generation` identifies a list that was replaced wholesale (a new album
/// sort, a new artist ranking); `seq`/`epoch` identify a navigation the user
/// may have walked away from.
pub enum Loaded {
    AlbumPage {
        generation: u64,
        offset: usize,
        result: Result<Vec<Album>, String>,
    },
    Album {
        seq: u64,
        epoch: u64,
        name: String,
        result: Result<Album, String>,
    },
    Artist {
        seq: u64,
        epoch: u64,
        name: String,
        here: Location,
        result: Result<Box<ArtistLoaded>, String>,
    },
    Artists {
        seq: u64,
        epoch: u64,
        result: Result<ArtistsIndex, String>,
    },
    Favorites {
        seq: u64,
        epoch: u64,
        result: Result<Starred, String>,
    },
    Playlists {
        seq: u64,
        epoch: u64,
        result: Result<Vec<Playlist>, String>,
    },
    Playlist {
        seq: u64,
        epoch: u64,
        result: Result<Playlist, String>,
    },
    Search {
        seq: u64,
        epoch: u64,
        query: String,
        result: Result<SearchResult, String>,
    },
    /// The frequent-album list the most-played artist sort is ranked from.
    PlayRank {
        generation: u64,
        result: Result<Vec<Album>, String>,
    },
    /// The tracks of an album being queued with `a`/`A`.
    QueueAlbum {
        at_end: bool,
        name: String,
        result: Result<Album, String>,
    },
    /// A playlist fetched to start shuffle-play from the list.
    ShufflePlaylist { result: Result<Playlist, String> },
}

/// Threads fetching pages, and the channel their answers arrive on.
pub struct Loader {
    tx: Sender<Loaded>,
    rx: Receiver<Loaded>,
    in_flight: usize,
}

impl Default for Loader {
    fn default() -> Self {
        Self::new()
    }
}

impl Loader {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            in_flight: 0,
        }
    }

    /// Run `job` on its own thread and send its answer back.
    pub fn spawn<F>(&mut self, job: F)
    where
        F: FnOnce() -> Loaded + Send + 'static,
    {
        let tx = self.tx.clone();
        self.in_flight += 1;
        std::thread::spawn(move || {
            let _ = tx.send(job());
        });
    }

    /// Every answer that has arrived since the last call. Never blocks.
    pub fn drain(&mut self) -> Vec<Loaded> {
        let answers: Vec<Loaded> = self.rx.try_iter().collect();
        self.in_flight = self.in_flight.saturating_sub(answers.len());
        answers
    }

    /// Jobs started and not yet drained.
    pub fn pending(&self) -> usize {
        self.in_flight
    }
}
