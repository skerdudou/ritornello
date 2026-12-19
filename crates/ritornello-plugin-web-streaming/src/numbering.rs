//! The numbers the core sees, derived from the rows.
//!
//! A row's `preset` is only its rank. A video takes one number; a playlist
//! takes one per playable video as last read (`count`), and a playlist never
//! read yet, or read empty, still takes one so the row stays reachable. The
//! numbers run 1..=255 in rank order. A playlist that would overrun the
//! ceiling is cut short so that every later row keeps a number of its own:
//! the earlier rows win, the cut is on the playlist, never on a later row.
//!
//! The web page applies the same rule (`numberRanges` in
//! `ui/src/data.ts`, the TypeScript twin); change both together.

use crate::entries::Entries;
use crate::ytdlp::Kind;

/// The core's ceiling: a source's numbers are a `u8`.
pub const MAX_NUMBER: u8 = 255;

/// The numbers one row takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// Index in `Entries::entry`.
    pub entry: usize,
    /// The first number of the row.
    pub first: u8,
    /// How many numbers it holds.
    pub len: u8,
    /// How many it wanted: more than `len` when the ceiling cut it short.
    pub size: usize,
}

/// Every row's numbers, in rank order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    spans: Vec<Span>,
}

pub fn layout(entries: &Entries) -> Layout {
    let mut order: Vec<usize> = (0..entries.entry.len()).collect();
    order.sort_by_key(|&i| entries.entry[i].preset);
    let rows = order.len();
    let mut used = 0usize;
    let mut spans = Vec::with_capacity(rows);
    for (rank, &i) in order.iter().enumerate() {
        let e = &entries.entry[i];
        let size = match e.kind {
            Kind::Video => 1,
            Kind::Playlist => e.count.unwrap_or(0).max(1) as usize,
        };
        let rows_after = rows - 1 - rank;
        let room = (MAX_NUMBER as usize).saturating_sub(used + rows_after);
        let len = size.min(room);
        spans.push(Span { entry: i, first: (used + 1).min(MAX_NUMBER as usize) as u8, len: len as u8, size });
        used += len;
    }
    Layout { spans }
}

impl Layout {
    /// The row and the offset inside it that number `n` stands for.
    pub fn locate(&self, n: u8) -> Option<(usize, usize)> {
        let n = n as usize;
        self.spans
            .iter()
            .find(|s| s.len > 0 && (s.first as usize..s.first as usize + s.len as usize).contains(&n))
            .map(|s| (s.entry, n - s.first as usize))
    }

    /// The number of the `offset`th video of a row, if it was numbered.
    pub fn number(&self, entry: usize, offset: usize) -> Option<u8> {
        let s = self.span(entry)?;
        (offset < s.len as usize).then(|| s.first + offset as u8)
    }

    pub fn span(&self, entry: usize) -> Option<&Span> {
        self.spans.iter().find(|s| s.entry == entry)
    }

    /// The highest number in use, 0 for no rows.
    pub fn last_number(&self) -> u8 {
        self.spans.last().map_or(0, |s| s.first + s.len.saturating_sub(1))
    }

    pub fn spans(&self) -> &[Span] {
        &self.spans
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entries::{Entry, ValidationError};

    fn row(preset: u8, kind: Kind, count: Option<u32>) -> Entry {
        Entry {
            preset,
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(),
            kind,
            title: format!("row {preset}"),
            channel: None,
            count,
            site: None,
            identity: None,
        }
    }

    fn table(rows: Vec<Entry>) -> Entries {
        Entries { entry: rows }
    }

    fn firsts_lens(l: &Layout) -> (Vec<u8>, Vec<u8>) {
        (l.spans().iter().map(|s| s.first).collect(), l.spans().iter().map(|s| s.len).collect())
    }

    #[test]
    fn a_playlist_takes_one_number_per_video() {
        let l = layout(&table(vec![
            row(1, Kind::Video, None),
            row(2, Kind::Playlist, Some(12)),
            row(3, Kind::Video, None),
        ]));
        assert_eq!(firsts_lens(&l), (vec![1, 2, 14], vec![1, 12, 1]));
        assert_eq!(l.last_number(), 14);
        assert_eq!(l.locate(5), Some((1, 3)));
        assert_eq!(l.number(1, 11), Some(13));
        assert_eq!(l.locate(15), None);
    }

    #[test]
    fn an_unread_playlist_takes_one_number() {
        for count in [None, Some(0)] {
            let l = layout(&table(vec![row(1, Kind::Playlist, count), row(2, Kind::Video, None)]));
            assert_eq!(firsts_lens(&l), (vec![1, 2], vec![1, 1]), "{count:?}");
        }
    }

    #[test]
    fn rows_order_by_their_rank_not_their_position_in_the_file() {
        let l = layout(&table(vec![row(5, Kind::Video, None), row(2, Kind::Video, None)]));
        assert_eq!(l.span(1).unwrap().first, 1, "the preset-2 row, stored second, is number 1");
        assert_eq!(l.span(0).unwrap().first, 2);
        assert_eq!(l.locate(1), Some((1, 0)));
    }

    #[test]
    fn a_playlist_is_capped_so_every_later_row_keeps_a_number() {
        let l = layout(&table(vec![
            row(1, Kind::Playlist, Some(300)),
            row(2, Kind::Video, None),
            row(3, Kind::Video, None),
        ]));
        let s = l.span(0).unwrap();
        assert_eq!((s.first, s.len, s.size), (1, 253, 300));
        assert_eq!(l.span(1).unwrap().first, 254);
        assert_eq!(l.span(2).unwrap().first, 255);
        assert_eq!(l.last_number(), 255);
        assert_eq!(l.number(0, 252), Some(253));
        assert_eq!(l.number(0, 260), None);
        assert_eq!(l.locate(255), Some((2, 0)));
    }

    #[test]
    fn two_capped_playlists_first_one_wins() {
        // 200 + 200 does not fit: the second is cut, the first untouched.
        let l = layout(&table(vec![row(1, Kind::Playlist, Some(200)), row(2, Kind::Playlist, Some(200))]));
        assert_eq!(firsts_lens(&l), (vec![1, 201], vec![200, 55]));
        // Both over the ceiling: the first takes all but one number.
        let l = layout(&table(vec![row(1, Kind::Playlist, Some(300)), row(2, Kind::Playlist, Some(300))]));
        assert_eq!(firsts_lens(&l), (vec![1, 255], vec![254, 1]));
    }

    #[test]
    fn ranks_run_from_1_to_255() {
        let rows: Vec<Entry> = (1..=255u8).map(|p| row(p, Kind::Video, None)).collect();
        let t = table(rows);
        assert_eq!(t.validate(), Ok(()));
        let l = layout(&t);
        assert_eq!(l.spans().len(), 255);
        assert!(l.spans().iter().all(|s| s.len == 1));
        assert_eq!(l.last_number(), 255);

        let t = table(vec![row(0, Kind::Video, None)]);
        assert!(matches!(t.validate(), Err(ValidationError::PresetOutOfRange { preset: 0, .. })));
    }

    #[test]
    fn no_rows_no_numbers() {
        let l = layout(&Entries::default());
        assert_eq!(l.last_number(), 0);
        assert_eq!(l.locate(1), None);
    }
}
