# Track Favourites Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let `*` star a track, show the ★ on the track's row, and give starred tracks a third pane on the Starred page.

**Architecture:** `FavoritePane` gains a `Tracks` variant with its own cursor and scroll, `StarTarget` gains a `Song` variant, and `track_line` learns to draw a star before the title. `*` stars the row under the cursor; `Z` stars the album or artist the page is about. The server side already exists: `getStarred2` returns `Starred.song`, which `open_favorites` currently discards.

**Tech Stack:** Rust, ratatui, serde, Subsonic API. Tests are `cargo test`; UI is asserted against a rendered buffer, never a terminal.

**Spec:** `docs/superpowers/specs/2026-11-26-track-favourites-design.md`

## Global Constraints

- No new endpoint, request type or fixture. `client.star(id)` / `client.unstar(id)` already take any id.
- `client.starred()` already returns `Starred { album, artist, song }`. Stop discarding `song`.
- A successful star prints no status line. The row changing is the feedback; a message repeating it is noise on the bar. Only failures call `self.error(...)`.
- Mark order everywhere: star first, then the listen-later clock. `STAR_MARK` is `"★ "` (src/ui.rs:95).
- A page built around one reason does not repeat that reason on every row. The albums and artists panes on the Starred page draw no star; so must the tracks pane.
- Track rows are one line, and the number column is the reader's ruler: the star goes between the number and the title, never before the number.
- Any field added to `QueueItem` (src/queue.rs:39) is persisted in the session file and must carry `#[serde(default)]`. `session::VERSION` stays 1.
- `FavoritePane` is matched exhaustively in ~a dozen places across `src/app.rs` and `src/ui.rs`. Adding a variant will not compile until every arm is answered; that compiler output is the checklist.
- Two star keys, one rule each: `*` is the row under the cursor, `Z` is the album or artist the page is about. Each falls back to the other, so neither is ever dead where the other is live.
- The help sheet is 16 rows and 16 is all that fits the body at 80×24. A 17th row is silently clipped, and a `HELP_DESC_W` (18) description runs into the popup's right border.

## Review Focus

- Starring a track on the album page, opening it from the Starred page, and unstarring there: the album page must not still show ★ when you walk back to it.
- Unstarring the last row of the tracks pane: the cursor must clamp to the new last row, not point past the end.
- A track in `favorite_tracks` and the same track in `detail.song` are separate copies. Starring one must reach the other by id, or the two disagree.
- A session file written before this change: queue items have no `starred` key at all and must still load.
- A starred track on a narrow terminal (under 20 columns): the ★ prefix eats into the title budget, which must not underflow or panic.
- `Z` on a page with no subject of its own — the albums list, say. It must do what `*` does rather than answer "nothing here to star", or the key is dead exactly where the other is live.

---

### Task 1: The Starred page's third pane

**Files:**
- Modify: `src/app.rs` — `FavoritePane` (189-222), `App` fields (520-533), `App::new` (657-664), `open_favorites` (1421-1437), `album_under_cursor` (1440-1456), `layout_of` (2325-2336), `set_layout` (2338-2362), `toggle_current_layout` (2364-2382), key handling (2493-2500), `cursor_len` (2564-2584), `cursor` (2586-2620), `shift_selection` (2636-2673), `jump_cursor` (2683-2712), `activate` (2740-2800), `ensure_favorite_artist_visible` (2864-2880), `song_items_under_cursor` (977-1011)
- Modify: `src/ui.rs` — `collect_placements` (458-510), `draw_view_header` (795-812, 842-858), `draw_favorites` (1573-1616), `empty_favorites` (1617-1623), `track_line` (1981-2004) and its three callers (`draw_album_detail` ~1790, `draw_playlist_detail` ~1970, `draw_artist_songs` ~1320)
- Test: `src/app.rs` (`mod tests`), `src/ui.rs` (`mod tests`)

**Interfaces:**
- Consumes: `Song.starred: Option<String>` (already parsed), `Starred` from `client.starred()`, `scroll_into_view`, `list_rows`.
- Produces:
  - `FavoritePane::Tracks`, with `next()`/`prev()` walking Albums → Artists → Tracks → Albums and `label()` returning `"tracks"`.
  - `App.favorite_tracks: Vec<Song>`, `App.favorite_track_selected: usize`, `App.favorite_track_scroll: usize`.
  - `App::play_favorite_track(&mut self, index: usize)`.
  - `App::ensure_favorite_track_visible(&mut self, height: u16)`.
  - `ui::track_line(number: usize, song: &Song, artist: &str, selected: bool, width: u16, starred: bool) -> Line<'a>` — the new last parameter replaces the old 5-argument signature at all three existing call sites.

- [ ] **Step 1: Write the failing test for Tab walking three panes**

In `src/app.rs`, in `mod tests`, near `tab_swaps_the_starred_pages_lists`:

```rust
#[test]
fn tab_walks_all_three_starred_lists() {
    let mut app = app();
    app.view = View::Favorites;
    app.favorite_tracks = vec![song("t-1"), song("t-2")];

    assert_eq!(app.favorites_pane, FavoritePane::Albums);
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(app.favorites_pane, FavoritePane::Artists);
    assert_eq!(app.cursor_len(), 0, "no starred artists in this test");
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(app.favorites_pane, FavoritePane::Tracks);
    assert_eq!(app.cursor_len(), 2, "the tracks list has its own length");
    assert_eq!(
        app.status.as_ref().map(|status| status.text.as_str()),
        Some("starred: tracks")
    );
    assert_eq!(
        FavoritePane::Tracks.next(),
        FavoritePane::Albums,
        "and round again"
    );
    assert_eq!(FavoritePane::Albums.prev(), FavoritePane::Tracks);
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test --lib app::tests::tab_walks_all_three_starred_lists`
Expected: FAIL — `no variant or associated item named 'Tracks' found for enum 'FavoritePane'`.

- [ ] **Step 3: Add the variant and answer every arm the compiler names**

Add `Tracks` to `FavoritePane`; `next` and `prev` become Albums → Artists → Tracks → Albums (and the reverse); `label` returns `"tracks"`.

Add the three `App` fields (`favorite_tracks`, `favorite_track_selected`, `favorite_track_scroll`) and initialise them empty, beside the existing starred fields (657-664). In `open_favorites` (1421), assign `self.favorite_tracks = starred.song;` after the artist line and clamp `favorite_track_selected` the way the other two are clamped:

```rust
self.favorite_track_selected = self
    .favorite_track_selected
    .min(self.favorite_tracks.len().saturating_sub(1));
```

The empty-page message at 1434 becomes: `"nothing starred yet - press * on an album, artist or track"`.

Then answer each arm the compiler reports. The decision for each, all in `src/app.rs` unless noted:

| Site | `FavoritePane::Tracks` |
|---|---|
| `album_under_cursor` | `None` — a track is not an album |
| `star_target`'s Favorites arm | leave to the `_` fallthrough for now (`None`), taking a `Song` target is Task 2 |
| `cursor_len` | `self.favorite_tracks.len()` |
| `cursor` | `self.favorite_track_selected` |
| `shift_selection` | `self.favorite_track_selected = next` |
| `jump_cursor` | `self.favorite_track_selected = next` |
| `activate` | `{}` for now — Enter arrives in Step 11 |
| `layout_of` | `None` — a track list has no wall |
| `set_layout` | `{}` |
| `song_items_under_cursor` | `self.favorite_tracks.get(self.favorite_track_selected).map(queue_item)` |
| ui: `collect_placements` | `{}` — no covers to place |
| ui: `draw_view_header` counter | `app.favorite_tracks.len()` |
| ui: `draw_view_header` pane labels (846) | add `Tracks` to the `[Albums, Artists]` array, so the header reads `Starred · albums · artists · tracks` and bolds the one on screen |
| ui: `draw_favorites` | `draw_favorite_tracks(frame, app, area)` |
| ui: `empty_favorites` | `"No starred tracks. Press * on a track to keep it here."` |

In `collect_placements`, the Favorites arm currently destructures the pane into two whole blocks; the Tracks arm needs no art, so it is an empty block rather than a placement call.

- [ ] **Step 4: Run the test to verify it passes**

Run: `cargo test --lib app::tests::tab_walks_all_three_starred_lists`
Expected: PASS. Then `cargo build` — every arm is answered.

- [ ] **Step 5: Write the failing test for `w` in the tracks pane**

```rust
#[test]
fn the_starred_tracks_pane_has_no_wall() {
    let mut app = app();
    app.view = View::Favorites;
    app.favorites_pane = FavoritePane::Tracks;

    app.handle_key(key(KeyCode::Char('w')));

    assert_eq!(app.favorites_layout, AlbumLayout::Grid, "the albums pane");
    assert_eq!(app.favorite_artists_layout, AlbumLayout::Grid, "the artists pane");
    assert_eq!(
        app.status.as_ref().map(|status| status.text.as_str()),
        Some("starred tracks: no wall")
    );
}
```

- [ ] **Step 6: Run it to verify it fails**

Run: `cargo test --lib app::tests::the_starred_tracks_pane_has_no_wall`
Expected: FAIL — status is `"this view has no wall"`.

- [ ] **Step 7: Special-case the message**

In `toggle_current_layout` (2364), before the generic early return, answer the tracks pane:

```rust
if self.view == View::Favorites && self.favorites_pane == FavoritePane::Tracks {
    self.status("starred tracks: no wall");
    return;
}
```

- [ ] **Step 8: Run it to verify it passes**

Run: `cargo test --lib app::tests::the_starred_tracks_pane_has_no_wall`
Expected: PASS.

- [ ] **Step 9: Write the failing test for Enter on a starred track**

Model the queue assertions on `a_song_result_plays_and_leaves_the_album_list_alone` (3969).

```rust
#[test]
fn enter_on_a_starred_track_queues_the_list_from_the_cursor() {
    let mut app = app();
    app.settings.auto_dj = false;
    let ids = |app: &App| -> Vec<String> {
        app.queue.items().iter().map(|item| item.id.clone()).collect()
    };
    app.favorite_tracks = vec![song("s-0"), song("s-1"), song("s-2")];
    app.favorites_pane = FavoritePane::Tracks;
    app.favorite_track_selected = 1;
    app.view = View::Favorites;

    app.handle_key(key(KeyCode::Enter));

    assert_eq!(ids(&app), vec!["s-0", "s-1", "s-2"], "the whole list is queued");
    assert_eq!(app.queue.position(), Some(1), "starting where the cursor was");
}
```

- [ ] **Step 10: Run it to verify it fails**

Run: `cargo test --lib app::tests::enter_on_a_starred_track_queues_the_list_from_the_cursor`
Expected: FAIL — the queue stays empty.

- [ ] **Step 11: Implement `play_favorite_track`**

Beside `play_artist_song` (1393), in the same shape as `play_playlist_track` (1302):

```rust
/// Enter on the starred tracks: the list is queued from the cursor, the way an
/// album page or a playlist queues its own rows.
pub fn play_favorite_track(&mut self, index: usize) {
    if self.favorite_tracks.is_empty() {
        self.status("no starred tracks");
        return;
    }
    let index = index.min(self.favorite_tracks.len() - 1);
    let items = Self::to_queue_items(&self.favorite_tracks);
    self.queue.replace(items);
    self.queue.jump_to(index);
    self.play_current();
}
```

and fill in the `activate` arm left empty in Step 3, so the key reaches it:

```rust
FavoritePane::Tracks => self.play_favorite_track(self.favorite_track_selected),
```

- [ ] **Step 12: Run it to verify it passes**

Run: `cargo test --lib app::tests::enter_on_a_starred_track_queues_the_list_from_the_cursor`
Expected: PASS.

- [ ] **Step 13: Write the failing UI test for the pane**

In `src/ui.rs`, `mod tests`, near `a_starred_album_is_marked_in_every_list` (3444):

```rust
#[test]
fn the_starred_tracks_pane_lists_tracks_and_repeats_no_star() {
    let mut app = test_app(ArtProtocol::Symbols);
    let mut first = undertone_song("s-1", "Rubik", "Distrion");
    first.starred = Some("now".into());
    app.favorite_tracks = vec![first];
    app.view = View::Favorites;
    app.favorites_pane = FavoritePane::Tracks;

    let text = rendered_text(&app, 96, 24);

    assert!(text.contains("Rubik"), "{text}");
    assert!(text.contains("albums · artists · tracks"), "the header names all three: {text}");
    let row = text
        .lines()
        .find(|line| line.contains("Rubik"))
        .expect("the track's row");
    assert!(
        !row.contains('★'),
        "every row here is starred; the mark would say nothing: {row}"
    );
}
```

`src/ui.rs` has no song helper yet. Add one beside `undertone_artist` (4058):

```rust
fn undertone_song(id: &str, title: &str, artist: &str) -> crate::subsonic::Song {
    crate::subsonic::Song {
        id: id.to_string(),
        title: title.to_string(),
        artist: Some(artist.to_string()),
        duration: Some(180),
        ..Default::default()
    }
}
```

Also add the narrow-row test, before implementing:

```rust
#[test]
fn a_starred_track_fits_a_narrow_row() {
    // The star eats into the title's budget. On a narrow terminal that budget
    // is small; it must shrink or truncate, never underflow.
    let mut app = test_app(ArtProtocol::Symbols);
    let mut detail = album_with_cover("al-1");
    detail.song = vec![undertone_song("s-1", "A rather long track title", "A")];
    detail.song[0].starred = Some("now".into());
    app.detail = Some(detail);
    app.view = View::AlbumDetail;

    let text = rendered_text(&app, 20, 24);

    let row = text.lines().find(|line| line.contains('★')).expect("a star");
    assert!(
        row.chars().count() <= 20,
        "the row stays inside the terminal: {row}"
    );
}
```

And the mark itself, which the server already reports:

```rust
#[test]
fn a_track_the_server_stars_is_marked_on_the_album_page() {
    let mut app = test_app(ArtProtocol::Symbols);
    let mut detail = album_with_cover("al-1");
    detail.song = vec![undertone_song("s-1", "Plain", "A"), undertone_song("s-2", "Kept", "A")];
    detail.song[1].starred = Some("now".into());
    app.detail = Some(detail);
    app.view = View::AlbumDetail;

    let text = rendered_text(&app, 96, 24);

    let kept = text.lines().find(|line| line.contains("Kept")).expect("row");
    let plain = text.lines().find(|line| line.contains("Plain")).expect("row");
    assert!(kept.contains('★'), "{kept}");
    assert!(!plain.contains('★'), "{plain}");
    // Between the number and the title, so the numbers stay a straight column.
    assert!(kept.contains("2. ★"), "{kept}");
}
```

- [ ] **Step 14: Run it to verify it fails**

Run: `cargo test --lib ui::tests::the_starred_tracks_pane_lists_tracks_and_repeats_no_star`
Expected: FAIL — `FavoritePane` has no `Tracks` (or, once added, nothing is drawn).

- [ ] **Step 15: Draw the pane, and teach `track_line` about the star**

`track_line` (1981) gains a last parameter `starred: bool`, draws the star between the number and the title, and bolds a starred title so it matches a starred album row:

```rust
let weight = if selected {
    cursor_title(selected)
} else if starred {
    title_style()
} else {
    Style::default()
};
let mut spans = vec![Span::styled(format!("{number:>3}. "), cursor_quiet(selected))];
if starred {
    spans.push(Span::styled(STAR_MARK, cursor_quiet(selected)));
}
spans.push(Span::styled(truncate_chars(&song.title, title_width), weight));
spans.push(Span::styled(format!("  {tail}"), cursor_quiet(selected)));
```

`title_width` keeps its current formula: the star is drawn inside the width the title already had, so the row never overflows.

Existing callers pass the song's own mark: `song.starred.is_some()` in `draw_album_detail`, `draw_playlist_detail` and `draw_artist_songs`. The new pane passes `false`.

```rust
fn draw_favorite_tracks(frame: &mut Frame, app: &App, area: Rect) {
    if app.favorite_tracks.is_empty() {
        frame.render_widget(
            Paragraph::new(empty_favorites(app.favorites_pane)),
            area,
        );
        return;
    }
    let rows = usize::from(area.height);
    let offset = app
        .favorite_track_scroll
        .min(app.favorite_tracks.len().saturating_sub(rows.max(1)));
    for slot in 0..rows {
        let index = offset + slot;
        let Some(song) = app.favorite_tracks.get(index) else {
            break;
        };
        let selected = index == app.favorite_track_selected;
        let artist = song.artist.clone().unwrap_or_default();
        let row = Rect {
            x: area.x,
            y: area.y + slot as u16,
            width: area.width,
            height: 1,
        };
        if selected {
            paint_bar(frame, row);
        }
        frame.render_widget(
            // No star: this page collects stars, so every row would wear one.
            Paragraph::new(track_line(index + 1, song, &artist, selected, area.width, false)),
            row,
        );
    }
}
```

- [ ] **Step 16: Keep the pane's cursor visible while drawing**

In `collect_placements`'s Favorites arm, scroll the cursor into view before the layout branch, the way the other two panes call `ensure_*_visible` first:

```rust
FavoritePane::Tracks => app.ensure_favorite_track_visible(main.height),
```

with, in `src/app.rs`:

```rust
pub fn ensure_favorite_track_visible(&mut self, height: u16) {
    scroll_into_view(
        &mut self.favorite_track_selected,
        &mut self.favorite_track_scroll,
        usize::from(height).max(1),
    );
}
```

- [ ] **Step 17: Run the UI test and the whole suite**

Run: `cargo test --lib ui::tests::the_starred_tracks_pane_lists_tracks_and_repeats_no_star`
Expected: PASS.
Run: `cargo test`
Expected: PASS — including `tab_swaps_the_starred_pages_lists`, which is unaffected: BackTab from Artists still lands on Albums. If it does fail, the cycle is wrong, not the test.

- [ ] **Step 18: Commit**

```bash
cargo fmt && cargo clippy --all-targets -- -D warnings
git add src/app.rs src/ui.rs
git commit -m "feat(starred): a third pane for starred tracks"
```

---

### Task 2: The two star keys

**Files:**
- Modify: `src/app.rs` — `StarTarget` (533-537), `toggle_star` (1461-1495), `star_target` (1497-1523), the star appliers (1530-1595), key map (`KeyCode::Char('*')`, 2506), test helper `star_points_at_the_row_the_cursor_is_on` (5114)
- Modify: `src/ui.rs` — `draw_search` song rows (1827-1840), the help sheet (`HelpRow` rows 2130-2160), `key_hints` (2490-2502), the help test at 3381-3389, `the_star_key_is_advertised_wherever_it_can_act` (3322-3338)
- Modify: `README.md` — the `*` line under Keyboard Shortcuts
- Test: `src/app.rs`, `src/ui.rs`

**Interfaces:**
- Consumes: `FavoritePane::Tracks`, `App.favorite_tracks`, `track_line(..., starred)` from Task 1.
- Produces:
  - `StarTarget::Song { id: String, starred: bool }`.
  - `App::star_target(&self, page_subject: bool) -> Option<StarTarget>` — the old zero-argument form becomes one call away; every test that calls it passes `false`.
  - `App::row_star_target(&self) -> Option<StarTarget>`, `App::page_star_target(&self) -> Option<StarTarget>`.
  - `App::toggle_star(&mut self)` (the `*` key) and `App::toggle_page_star(&mut self)` (the `Z` key).
  - `App::apply_song_star(&mut self, song_id: &str, starred: bool)`.

- [ ] **Step 1: Write the failing test for the two keys**

In `src/app.rs`, `mod tests`. Extend the existing `star_points_at_the_row_the_cursor_is_on` (5114) by changing its `app.star_target()` calls to `app.star_target(false)` — they assert the row rule and stay valid — and add:

```rust
#[test]
fn star_takes_the_row_and_capital_z_takes_the_page() {
    let mut app = app();

    // The album page: the row is a track, the page is the album.
    app.detail = Some(album("al-1", 2));
    app.detail_selected = 1;
    app.view = View::AlbumDetail;
    assert!(matches!(
        app.star_target(false),
        Some(StarTarget::Song { ref id, starred: false }) if id == "al-1-1"
    ));
    assert!(matches!(
        app.star_target(true),
        Some(StarTarget::Album { ref id, .. }) if id == "al-1"
    ));

    // The artist page's top songs: the row is a track, the page is the artist.
    app.artist_pane = ArtistPane::Albums;
    app.artist_left = ArtistLeft::Songs;
    app.artist_songs = vec![song("top-1")];
    app.artist_detail = Some(crate::subsonic::ArtistDetail {
        id: "ar-1".into(),
        name: "Aphex Twin".into(),
        ..Default::default()
    });
    app.view = View::ArtistDetail;
    assert!(matches!(
        app.star_target(false),
        Some(StarTarget::Song { ref id, .. }) if id == "top-1"
    ));
    assert!(matches!(
        app.star_target(true),
        Some(StarTarget::Artist { ref id, .. }) if id == "ar-1"
    ));

    // The biography pane has no row, so `*` falls back to the page's artist.
    app.artist_pane = ArtistPane::Biography;
    assert!(matches!(
        app.star_target(false),
        Some(StarTarget::Artist { ref id, .. }) if id == "ar-1"
    ));

    // A page with no subject of its own answers `Z` with the row, so the key
    // is never dead where `*` works.
    app.artists = vec![an_artist("ar-2", "Autechre")];
    app.view = View::Artists;
    assert!(matches!(
        app.star_target(true),
        Some(StarTarget::Artist { ref id, .. }) if id == "ar-2"
    ));
}
```

Add the remaining rows to the same test, or a second one alongside it:

```rust
#[test]
fn star_takes_the_row_on_the_track_lists() {
    let mut app = app();

    app.playlist_detail = Some(crate::subsonic::Playlist {
        entry: vec![song("pl-1")],
        ..Default::default()
    });
    app.view = View::PlaylistDetail;
    assert!(matches!(
        app.star_target(false),
        Some(StarTarget::Song { ref id, .. }) if id == "pl-1"
    ));

    app.search.hits = vec![
        crate::app::SearchHit::Song(song("se-1")),
        crate::app::SearchHit::Album(album("se-al", 1)),
    ];
    app.view = View::Search;
    assert!(matches!(
        app.star_target(false),
        Some(StarTarget::Song { ref id, .. }) if id == "se-1"
    ));
    app.search.selected = 1;
    assert!(
        matches!(
            app.star_target(false),
            Some(StarTarget::Album { ref id, .. }) if id == "se-al"
        ),
        "an album row stars the album"
    );

    app.favorite_tracks = vec![song("fa-1")];
    app.favorites_pane = FavoritePane::Tracks;
    app.view = View::Favorites;
    assert!(matches!(
        app.star_target(false),
        Some(StarTarget::Song { ref id, .. }) if id == "fa-1"
    ));
}
```

- [ ] **Step 2: Run them to verify they fail**

Run: `cargo test --lib app::tests::star_takes`
Expected: FAIL — `this function takes 0 arguments but 1 argument was supplied`, and `no variant named 'Song' found for enum 'StarTarget'`.

- [ ] **Step 3: Add the target and split the resolution**

Add `Song { id: String, starred: bool }` to `StarTarget` (533), with a line on why it is not the same shape as the album arm: a song lives in five lists that each hold their own copy.

Rename the current `star_target` body to `row_star_target` and answer the row cases. The album and artist arms it already has stay; replace the `View::ArtistDetail` arm, which ignores the pane today, with one that reads the pane, and add the rest:

```rust
fn row_star_target(&self) -> Option<StarTarget> {
    match self.view {
        View::Artists => self.artist_row_target(),
        View::ArtistDetail => match self.artist_pane {
            ArtistPane::Albums => match self.artist_left {
                ArtistLeft::Songs => self.song_star_target(),
                ArtistLeft::Albums => self.album_star_target(),
            },
            ArtistPane::Similar => self.artist_row_target(),
            // No row to speak of, so the page has the last word.
            ArtistPane::Biography => None,
        },
        View::Favorites => match self.favorites_pane {
            FavoritePane::Albums => self.album_star_target(),
            FavoritePane::Artists => self.artist_row_target(),
            FavoritePane::Tracks => self.song_star_target(),
        },
        View::PlaylistDetail => self.song_star_target(),
        View::Queue => self.queued_song_star_target(),
        View::AlbumDetail => self.song_star_target(),
        View::Search => match self.search.hits.get(self.search.selected) {
            Some(crate::app::SearchHit::Song(song)) => song_target(song),
            Some(crate::app::SearchHit::Album(_)) => self.album_star_target(),
            Some(crate::app::SearchHit::Artist(_)) => self.artist_row_target(),
            None => None,
        },
        // Every other view is a list of albums.
        _ => self.album_star_target(),
    }
}
```

Order matters in that match: `View::AlbumDetail` must be named, or it falls into the `_` arm and `*` stars the album again — the exact bug this task exists to fix.

The three helpers it names are small and each is reused by two arms:

```rust
fn album_star_target(&self) -> Option<StarTarget> {
    self.album_under_cursor()
        .map(|(album, starred)| StarTarget::Album { id: album.id, starred })
}

fn artist_row_target(&self) -> Option<StarTarget> {
    let artist = match self.view {
        View::Artists => self.artists.get(self.artist_selected)?,
        View::Favorites => self.favorite_artists.get(self.favorite_artist_selected)?,
        View::ArtistDetail => self
            .artist_info
            .as_ref()?
            .similar_artist
            .get(self.artist_similar_selected)?,
        View::Search => match self.search.hits.get(self.search.selected)? {
            crate::app::SearchHit::Artist(artist) => artist,
            _ => return None,
        },
        _ => return None,
    };
    Some(StarTarget::Artist {
        id: artist.id.clone(),
        starred: artist.starred.is_some(),
    })
}

fn song_star_target(&self) -> Option<StarTarget> {
    song_target(&self.song_under_cursor()?)
}

fn song_under_cursor(&self) -> Option<Song> {
    match self.view {
        View::AlbumDetail => self.detail.as_ref()?.song.get(self.detail_selected).cloned(),
        View::ArtistDetail => self.artist_songs.get(self.artist_song_selected).cloned(),
        View::PlaylistDetail => self
            .playlist_detail
            .as_ref()?
            .entry
            .get(self.playlist_selected)
            .cloned(),
        View::Favorites => self
            .favorite_tracks
            .get(self.favorite_track_selected)
            .cloned(),
        View::Search => match self.search.hits.get(self.search.selected)? {
            crate::app::SearchHit::Song(song) => Some(song.clone()),
            _ => None,
        },
        _ => None,
    }
}
```

with a free function beside `StarTarget`:

```rust
fn song_target(song: &Song) -> Option<StarTarget> {
    Some(StarTarget::Song {
        id: song.id.clone(),
        starred: song.starred.is_some(),
    })
}
```

`queued_song_star_target` reads the queue's cursor and is filled in by Task 3; for now return `None`:

```rust
fn queued_song_star_target(&self) -> Option<StarTarget> {
    None
}
```

`album_under_cursor`'s `View::Favorites` arm still returns `None` for the tracks pane from Task 1, and its `AlbumDetail` arm still returns the open album — which is exactly what `page_star_target` wants, so leave both.

Then the page side and the two entry points:

```rust
/// The album or artist the open page is about, when it has one.
fn page_star_target(&self) -> Option<StarTarget> {
    match self.view {
        View::AlbumDetail => self.album_star_target(),
        View::ArtistDetail => {
            let detail = self.artist_detail.as_ref()?;
            Some(StarTarget::Artist {
                id: detail.id.clone(),
                starred: detail.starred.is_some(),
            })
        }
        _ => None,
    }
}

/// What a star key would act on. `page_subject` asks for the album or artist
/// the page is about (`Z`) instead of the row under the cursor (`*`); each
/// falls back to the other, so neither key is dead where its twin is live.
fn star_target(&self, page_subject: bool) -> Option<StarTarget> {
    if page_subject {
        if let Some(target) = self.page_star_target() {
            return Some(target);
        }
    }
    self.row_star_target()
        .or_else(|| self.page_star_target())
}
```

In `toggle_star` (1461), `self.star_target()` becomes `self.star_target(false)`, the `(id, starred)` destructure gains `| StarTarget::Song { id, starred }`, and the dispatch gains `StarTarget::Song { .. } => self.apply_song_star(&id, !starred)`. Add the second entry point beside it:

```rust
/// `Z`: star the album or artist the page is about.
pub fn toggle_page_star(&mut self) {
    self.toggle_star_target(self.star_target(true));
}
```

To avoid duplicating the request, split `toggle_star` into a thin wrapper and a shared body:

```rust
pub fn toggle_star(&mut self) {
    self.toggle_star_target(self.star_target(false));
}

fn toggle_star_target(&mut self, target: Option<StarTarget>) { /* the old body */ }
```

and bind the key, next to `KeyCode::Char('*') => self.toggle_star()` (2506):

```rust
KeyCode::Char('Z') => self.toggle_page_star(),
```

- [ ] **Step 4: Run them to verify they pass**

Run: `cargo test --lib app::tests::star_takes`
Expected: PASS. Run `cargo test` — the existing star tests were updated in Step 1 and pass.

- [ ] **Step 5: Write the failing test for patching every copy**

```rust
#[test]
fn starring_a_track_marks_it_everywhere_it_appears() {
    let mut app = app();
    app.detail = Some(album("al-1", 2));
    app.playlist_detail = Some(crate::subsonic::Playlist {
        entry: vec![song("al-1-0")],
        ..Default::default()
    });
    app.artist_songs = vec![song("al-1-0")];
    app.favorite_tracks = vec![song("al-1-0")];

    app.apply_song_star("al-1-0", true);

    assert!(app.detail.as_ref().unwrap().song[0].starred.is_some());
    assert!(app.playlist_detail.as_ref().unwrap().entry[0].starred.is_some());
    assert!(app.artist_songs[0].starred.is_some());
    assert!(app.favorite_tracks[0].starred.is_some());

    // The row the cursor is on leaves the list, and the cursor stays in range.
    app.favorite_track_selected = 0;
    app.apply_song_star("al-1-0", false);
    assert!(app.detail.as_ref().unwrap().song[0].starred.is_none());
    assert!(
        app.favorite_tracks.is_empty(),
        "an unstarred track leaves the starred list"
    );
    assert_eq!(app.favorite_track_selected, 0, "clamped, not past the end");
}
```

- [ ] **Step 6: Run it to verify it fails**

Run: `cargo test --lib app::tests::starring_a_track_marks_it_everywhere_it_appears`
Expected: FAIL — `<App>::apply_song_star` not found.

- [ ] **Step 7: Implement `apply_song_star`**

Modelled on `apply_star` (1530) and `apply_artist_star` (1567), beside them:

```rust
/// The same for a track, which lives in more places than an album: the open
/// album, a playlist, an artist's top songs and the starred list itself each
/// hold their own copy.
fn apply_song_star(&mut self, song_id: &str, starred: bool) {
    let stamp = if starred { Some(String::from("now")) } else { None };
    let patch = |songs: &mut [Song]| {
        for song in songs {
            if song.id == song_id {
                song.starred = stamp.clone();
            }
        }
    };
    if let Some(album) = self.detail.as_mut() {
        patch(&mut album.song);
    }
    if let Some(playlist) = self.playlist_detail.as_mut() {
        patch(&mut playlist.entry);
    }
    patch(&mut self.artist_songs);
    if !starred {
        self.favorite_tracks.retain(|song| song.id != song_id);
        if self.favorite_track_selected >= self.favorite_tracks.len() {
            self.favorite_track_selected = self.favorite_tracks.len().saturating_sub(1);
        }
    }
}
```

- [ ] **Step 8: Run it to verify it passes**

Run: `cargo test --lib app::tests::starring_a_track_marks_it_everywhere_it_appears`
Expected: PASS.

- [ ] **Step 9: Write the failing UI tests**

The album page's mark already landed in Task 1, because the server reports it. What is new here is the search row:

```rust
#[test]
fn a_starred_track_is_marked_in_search() {
    let mut app = test_app(ArtProtocol::Symbols);
    let mut hit = undertone_song("s-1", "Kept", "A");
    hit.starred = Some("now".into());
    app.search.hits = vec![crate::app::SearchHit::Song(hit)];
    app.view = View::Search;

    let text = rendered_text(&app, 96, 24);

    let row = text.lines().find(|line| line.contains("Kept")).expect("row");
    assert!(row.contains('★'), "{row}");
}
```

- [ ] **Step 10: Run it to verify it fails**

Run: `cargo test --lib ui::tests::a_starred_track_is_marked_in_search`
Expected: FAIL — search rows draw no marks.

- [ ] **Step 11: Draw the star in the search row**

In `draw_search` (1827), the `SearchHit::Song` arm prefixes the title:

```rust
crate::app::SearchHit::Song(song) => (
    "song",
    format!("{}{}", mark_prefix(song.starred.is_some(), false), song.title),
    song.artist.clone().unwrap_or_default(),
),
```

- [ ] **Step 12: Run it to verify it passes**

Run: `cargo test --lib ui::tests::a_starred_track_is_marked_in_search`
Expected: PASS.

- [ ] **Step 13: Write the failing tests for the help panel and the hints**

The sheet is 16 rows and 16 are all that fit in the body at 80×24, so the new row has to come from somewhere: `z` and `4` are one idea and share a cell from now on.

```rust
#[test]
fn the_help_sheet_names_both_star_keys() {
    let mut app = test_app(ArtProtocol::Symbols);
    app.view = View::Help;

    let text = rendered_text(&app, 100, 30);

    assert!(text.contains("star / unstar row"), "{text}");
    assert!(text.contains("star album/artist"), "{text}");
    assert!(
        text.contains("keep / later page"),
        "z and 4 still say what they do: {text}"
    );
}

#[test]
fn the_bar_names_the_star_key_that_differs_on_this_page() {
    assert!(key_hints(View::AlbumDetail).contains("* track"));
    assert!(key_hints(View::AlbumDetail).contains("Z album"));
    assert!(key_hints(View::ArtistDetail).contains("Z artist"));
    for view in [View::Queue, View::PlaylistDetail, View::Search] {
        assert!(key_hints(view).contains("* star"), "{view:?}");
    }
}
```

- [ ] **Step 14: Run them to verify they fail**

Run: `cargo test --lib ui::tests::the_help_sheet_names_both_star_keys ui::tests::the_bar_names_the_star_key_that_differs_on_this_page`
Expected: FAIL — no `Z` row, and the album hint says `* star`.

- [ ] **Step 15: Change the sheet and the hints**

In `draw_help`'s right column (2130-2160), replace the `*` row and merge `z` with `4`:

```rust
HelpRow::Key("*", "star / unstar row"),
HelpRow::Key("Z", "star album/artist"),
```

```rust
HelpRow::Key("z / 4", "keep / later page"),
```

and delete the separate `HelpRow::Key("4", "listen later page")` row. Both strings fit `HELP_DESC_W` (18); a longer one pushes into the popup's right border.

The help test at 3381-3389 asserts the old texts — update it to `star / unstar row` and `keep / later page`, and drop the `listen later page` assertion. That is a change of wording, not a weakened test: everything the sheet used to say is still asserted.

In `key_hints` (2490):

```rust
View::AlbumDetail => "Enter play · a next · A end · i artist · * track · Z album · h back",
View::ArtistDetail => "Tab pane · t songs · a next · A end · * row · Z artist · h back",
View::Search => "/ edit · Enter open/play · * star · o/i album/artist · a/A queue",
View::PlaylistDetail => "Enter play · * star · a next · A end · h back",
View::Queue => "Enter play · * star · x delete · C clear · J/K move · o/i album/artist",
```

`View::Favorites` keeps `* unstar`, which is right for all three panes.

- [ ] **Step 16: Run them to verify they pass, and widen the existing hint test**

`the_star_key_is_advertised_wherever_it_can_act` (3322) lists the views where `*` works. Add `View::Queue`, `View::PlaylistDetail` and `View::Search` to that array — they are live from this point on, and a key that works but is never mentioned is the thing that test exists to catch.

Run: `cargo test`
Expected: PASS.

- [ ] **Step 17: Update the README**

The Keyboard Shortcuts line `*  star / unstar album` becomes two:

```
*          star / unstar the row
Z          star the album or artist the page is about
```

- [ ] **Step 18: Commit**

```bash
cargo fmt && cargo clippy --all-targets -- -D warnings
git add src/app.rs src/ui.rs README.md
git commit -m "feat(starred): star the row with *, the page's album with Z"
```

---

### Task 3: Starring in the queue

**Files:**
- Modify: `src/queue.rs` — `QueueItem` (39-56), new `set_starred`, `mod tests`
- Modify: `src/app.rs` — `queue_item` (3232-3245), `queued_song_star_target`, `apply_song_star`
- Modify: `src/ui.rs` — `draw_queue` (2006-2103)
- Test: `src/queue.rs`, `src/app.rs`, `src/ui.rs`

**Interfaces:**
- Consumes: `StarTarget::Song`, `apply_song_star`, and `queued_song_star_target` (left returning `None`) from Task 2.
- Produces: `QueueItem.starred: Option<String>`, `Queue::set_starred(&mut self, id: &str, starred: Option<String>) -> bool`.

- [ ] **Step 1: Write the failing test for the saved field**

In `src/queue.rs`, `mod tests`:

```rust
#[test]
fn a_queue_item_saved_before_the_star_field_still_loads() {
    // A session file written by the build before this one: no "starred" key.
    let json = r#"{"id":"a","title":"track a","artist":null,"album":null,
                   "coverArt":null,"duration":null,"suffix":null,"bitRate":null}"#;
    let item: QueueItem = serde_json::from_str(json).expect("an old row loads");
    assert_eq!(item.starred, None);
}

#[test]
fn a_star_survives_a_round_trip_and_keeps_its_place() {
    let mut queue = queue_of(&["a", "b", "c"]);
    assert!(queue.set_starred("b", Some("now".into())));
    assert!(!queue.set_starred("nope", Some("now".into())), "not queued");

    let json = serde_json::to_string(&queue.items()[1]).expect("serialises");
    let back: QueueItem = serde_json::from_str(&json).expect("parses");
    assert_eq!(back.starred.as_deref(), Some("now"));
    assert_eq!(queue.items()[1].id, "b", "the star does not reorder");
}
```

- [ ] **Step 2: Run them to verify they fail**

Run: `cargo test --lib queue::tests::a_queue_item_saved_before_the_star_field_still_loads`
Expected: FAIL — `no field 'starred' on type 'QueueItem'`.

- [ ] **Step 3: Add the field and the setter**

In `QueueItem` (39), beside the album and artist ids and for the same reason:

```rust
/// The star, as the server reported it, so a queue row can wear the mark.
/// Optional and defaulted because a session saved before this field loads
/// without it.
#[serde(default)]
pub starred: Option<String>,
```

In `impl Queue`, beside `items`:

```rust
/// Mark a queued track starred or not, keeping its place in the queue.
/// Returns whether the track was found.
pub fn set_starred(&mut self, id: &str, starred: Option<String>) -> bool {
    let mut found = false;
    for item in &mut self.items {
        if item.id == id {
            item.starred = starred.clone();
            found = true;
        }
    }
    found
}
```

`Queue`'s item list is the private field `items`; `set_starred` lives in `impl Queue` beside `items()`, so it can reach it.

- [ ] **Step 4: Run them to verify they pass**

Run: `cargo test --lib queue::tests`
Expected: PASS.

- [ ] **Step 5: Write the failing test for the queue as a star target**

In `src/app.rs`, `mod tests`:

```rust
#[test]
fn star_points_at_the_queued_track_under_the_cursor() {
    let mut app = app();
    let mut starred = track("a");
    starred.starred = Some("now".into());
    app.queue.replace(vec![starred, track("b")]);
    app.view = View::Queue;
    app.queue_pin = Some(1);

    assert!(matches!(
        app.star_target(false),
        Some(StarTarget::Song { ref id, starred: false }) if id == "b"
    ));
}
```

- [ ] **Step 6: Run it to verify it fails**

Run: `cargo test --lib app::tests::star_points_at_the_queued_track_under_the_cursor`
Expected: FAIL — today `*` in the queue says `nothing here to star`; `queued_song_star_target` returns `None`.

- [ ] **Step 7: Route the queue row, and patch it back**

`queued_song_star_target` (left returning `None` by Task 2) becomes:

```rust
fn queued_song_star_target(&self) -> Option<StarTarget> {
    let item = self.queue.playback_items().get(self.queue_cursor())?;
    Some(StarTarget::Song {
        id: item.id.clone(),
        starred: item.starred.is_some(),
    })
}
```

`queue_item` (3232) copies `starred: song.starred.clone()`.

`apply_song_star` (Task 2) gains, next to the other patches:

```rust
self.queue.set_starred(song_id, stamp.clone());
```

beside the other patches, before the `if !starred` block.

- [ ] **Step 8: Run it to verify it passes**

Run: `cargo test --lib app::tests::star_points_at_the_queued_track_under_the_cursor`
Expected: PASS.

- [ ] **Step 9: Write the failing UI test for the mark in the queue**

```rust
#[test]
fn a_starred_track_is_marked_in_the_queue() {
    let mut app = test_app(ArtProtocol::Symbols);
    let mut kept = track_item("s-1", "Kept");
    kept.starred = Some("now".into());
    app.queue.replace(vec![kept, track_item("s-2", "Plain")]);
    app.view = View::Queue;

    let text = rendered_text(&app, 96, 24);

    let kept_row = text.lines().find(|line| line.contains("Kept")).expect("row");
    let plain_row = text.lines().find(|line| line.contains("Plain")).expect("row");
    assert!(kept_row.contains('★'), "{kept_row}");
    assert!(!plain_row.contains('★'), "{plain_row}");
}
```

Add the helper beside `album_with_cover`:

```rust
fn track_item(id: &str, title: &str) -> QueueItem {
    QueueItem {
        id: id.to_string(),
        title: title.to_string(),
        ..Default::default()
    }
}
```

with `use crate::queue::QueueItem;` in the test module if it is not already imported.

- [ ] **Step 10: Run it to verify it fails**

Run: `cargo test --lib ui::tests::a_starred_track_is_marked_in_the_queue`
Expected: FAIL — queue rows draw only the marker, title and artist.

- [ ] **Step 11: Draw the mark in the queue**

In `draw_queue` (2006), push the star before the title span:

```rust
let mut spans = vec![Span::styled(marker, marker_style)];
if item.starred.is_some() {
    spans.push(Span::styled(STAR_MARK, cursor_quiet(is_selected)));
}
spans.push(Span::styled(item.title.clone(), title));
```

- [ ] **Step 12: Run it to verify it passes**

Run: `cargo test --lib ui::tests::a_starred_track_is_marked_in_the_queue`
Expected: PASS.

- [ ] **Step 13: Run the whole suite and commit**

```bash
cargo test
cargo fmt && cargo clippy --all-targets -- -D warnings
git add src/queue.rs src/app.rs src/ui.rs
git commit -m "feat(starred): star the track that is queued"
```

---

## Not in this plan

`docs/SCREENS.md` gains no Starred frame. It has none today, and the fixture server (`scripts/fixture_server.py:176`) serves `"starred2": {"album": [], "song": []}`, so a frame would show an empty page. Adding starred data to the fixture is a change to the screenshot fixture, not to this feature.
