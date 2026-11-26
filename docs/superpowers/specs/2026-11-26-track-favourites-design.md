# Track favourites

Starring tracks, the way albums and artists can already be starred.

## Intent

A star on a track is a **mark**, not a playlist. You star a track as you hear
it, the ★ shows on the album page, and the Starred page gives the marks a home
so they can be found again. Nothing about starring a track should feel like
building a mix-tape.

## Goals

- `*` stars and unstars a track when a track row has the cursor.
- A starred track carries the ★ mark wherever its row is drawn.
- Starred tracks appear on the Starred page as a third pane, reachable with `Tab`.
- Enter on a starred track plays it without breaking the app's habit: the list
  is queued behind it, as on an album page or a playlist.

## Non-goals

- No new server endpoint, request or type. `getStarred2` already returns
  `Starred.song`, which `open_favorites` currently discards.
- No track rating, no "recently starred" sort, no smart playlist.
- No per-track listen-later. `z` stays an album action.

## Anti-goals

- A pane whose Enter plays one track and leaves the rest unqueued. That is the
  one behaviour that would make the list feel like a dead end, and it would
  differ from every other track list in the app.
- A star on every row of the Starred page, where every row is starred by
  definition. That is the noise the albums pane already avoids with `NO_STAR`.

## Constraints

- `QueueItem` is persisted in the session file. Any field added to it must be
  `#[serde(default)]` so a session written before this change still loads.
- `FavoritePane` is an exhaustive enum matched in ~a dozen places across
  `app.rs` and `ui.rs`; the compiler is the checklist.
- Track rows are one line and a fixed width. The star must not disturb the
  number column, which is the reader's ruler.

## Approaches

1. **A third pane on the Starred page.** *(chosen)* Fits the existing shape: one
   page, one pane per kind of thing you star, each keeping its own cursor and
   scroll. Tab already walks panes on the artist page.
2. **Marks only, no pane.** Cheapest, but a starred track has no home once you
   leave the album, and `3` never shows it. That defeats the purpose.
3. **A separate top-level view.** More navigation surface for something the
   Starred page exists to collect; the rail is already six pages plus search and
   help.

## Design

### State

`FavoritePane` gains `Tracks`, with Tab walking albums → artists → tracks and
BackTab reversing. `App` gains `favorite_tracks: Vec<Song>`, `favorite_track_selected`
and `favorite_track_scroll`. No layout field: a track list has no wall, so
`layout_of(Favorites)` returns `None` while the tracks pane has the keyboard.

`QueueItem` gains `starred: Option<String>`, `#[serde(default)]`. A queue row
can then carry the mark, and `*` in the queue finally has something to act on.

### Starring

`StarTarget` gains `Song { id, starred }`. `star_target` resolves a song from the
album page, the artist page's top songs, a playlist, a search song hit, the
queue, and the starred tracks pane itself.

`apply_star` splits into an album path and a song path (it is already split for
artists): the song path patches the `starred` field in each list that holds the
song, and drops the row from `favorite_tracks` on unstar, exactly as
`apply_artist_star` drops an artist.

`open_favorites` keeps `starred.song` instead of discarding it.

### Drawing

`track_line` puts the star between the number and the title, so the numbers stay
aligned:

```
   1. Track 1  Test Artist  3:20
   2. ★ Track 2  Test Artist  3:20
```

and gives a starred title the bold that a starred album row gets. The starred
tracks pane passes a `NO_STAR`-style argument so it draws the mark on none of
its rows.

The header names all three panes and bolds the one on screen. The empty pane
says: `No starred tracks. Press * on a track to keep it here.`

### Playing

`Enter` in the tracks pane queues `favorite_tracks` from the cursor and plays the
first one — the same shape as `play_playlist_track`.

## Left to the builder

- Whether the `Tab` status line keeps its `starred: <pane>` wording (it should).
- The exact text when `w` is pressed in the tracks pane. `this view has no wall`
  is now slightly wrong there, since the page does have one on another pane.
- Test names and layout. Existing app tests for pane cycling and star patching
  are the models to follow.
- Whether `docs/SCREENS.md` gains a Starred frame. It currently has none, and
  the fixture server returns no starred songs.
