//! The last bytes a session's program wrote, raw, and where its size changed among them: kept in
//! memory only (never on disk, never in a log) and gone with a restart, for `argosd raw` (defect
//! of 18/11: rows of a table were gone from the central's screen, and nothing kept what Claude
//! Code had written to tell its bytes from the screen's reading of them). Never the column
//! terminal's: only a session's.

use std::collections::VecDeque;

/// How many bytes of output a session keeps, at most.
pub const RECENT_MAX: usize = 512 * 1024;
/// The largest piece consecutive outputs merge into: the oldest goes a piece at a time.
const PIECE_MAX: usize = 16 * 1024;

/// One thing that happened to the screen, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Output(Vec<u8>),
    Resize { cols: u16, rows: u16 },
}

/// The kept stretch: the size it starts at, and what came after, in order.
#[derive(Debug)]
pub struct Recent {
    start: (u16, u16),
    pieces: VecDeque<Piece>,
    bytes: usize,
    max: usize,
}

impl Recent {
    pub fn new(cols: u16, rows: u16) -> Recent {
        Recent::with_max(cols, rows, RECENT_MAX)
    }

    fn with_max(cols: u16, rows: u16, max: usize) -> Recent {
        Recent {
            start: (cols, rows),
            pieces: VecDeque::new(),
            bytes: 0,
            max,
        }
    }

    pub fn output(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        match self.pieces.back_mut() {
            Some(Piece::Output(last)) if last.len() < PIECE_MAX => last.extend_from_slice(bytes),
            _ => self.pieces.push_back(Piece::Output(bytes.to_vec())),
        }
        self.bytes += bytes.len();
        self.trim();
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.pieces.push_back(Piece::Resize { cols, rows });
        self.trim();
    }

    /// The oldest pieces go until the outputs fit the cap; a size change that goes, or that is
    /// left first, becomes where the kept stretch starts.
    fn trim(&mut self) {
        while self.bytes > self.max {
            match self.pieces.pop_front() {
                Some(Piece::Output(b)) => self.bytes -= b.len(),
                Some(Piece::Resize { cols, rows }) => self.start = (cols, rows),
                None => break,
            }
        }
        // A size change with no output kept before it is where the kept stretch starts.
        while let Some(&Piece::Resize { cols, rows }) = self.pieces.front() {
            self.start = (cols, rows);
            self.pieces.pop_front();
        }
    }

    /// Forgets every kept piece; the stretch starts again at the last size it knew.
    pub fn clear(&mut self) {
        let mut size = self.start;
        for p in &self.pieces {
            if let Piece::Resize { cols, rows } = p {
                size = (*cols, *rows);
            }
        }
        self.start = size;
        self.pieces.clear();
        self.bytes = 0;
    }

    /// The size the kept stretch starts at: `(cols, rows)`.
    pub fn start(&self) -> (u16, u16) {
        self.start
    }

    pub fn pieces(&self) -> impl Iterator<Item = &Piece> {
        self.pieces.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(r: &Recent) -> Vec<Piece> {
        r.pieces().cloned().collect()
    }

    #[test]
    fn outputs_and_size_changes_are_kept_in_order_and_outputs_in_a_row_merge() {
        let mut r = Recent::new(100, 30);
        r.output(b"um ");
        r.output(b"dois");
        r.resize(90, 30);
        r.output(b"tres");
        assert_eq!(r.start(), (100, 30));
        assert_eq!(
            kept(&r),
            vec![
                Piece::Output(b"um dois".to_vec()),
                Piece::Resize { cols: 90, rows: 30 },
                Piece::Output(b"tres".to_vec()),
            ]
        );
    }

    #[test]
    fn past_the_cap_the_oldest_goes_and_the_start_follows_a_size_change_that_went() {
        let mut r = Recent::with_max(100, 30, 10);
        r.output(b"aaaaaaaa");
        r.resize(90, 30);
        r.output(b"bbbbbbbb");
        // 16 bytes over a cap of 10: the first output goes, and the size change before the
        // second becomes where the kept stretch starts.
        assert_eq!(r.start(), (90, 30));
        assert_eq!(kept(&r), vec![Piece::Output(b"bbbbbbbb".to_vec())]);
    }

    #[test]
    fn a_long_output_is_kept_in_pieces_so_the_oldest_goes_a_piece_at_a_time() {
        let mut r = Recent::with_max(100, 30, 3 * PIECE_MAX);
        let chunk = vec![b'x'; PIECE_MAX / 2];
        for _ in 0..8 {
            r.output(&chunk);
        }
        let total: usize = r
            .pieces()
            .map(|p| match p {
                Piece::Output(b) => b.len(),
                Piece::Resize { .. } => 0,
            })
            .sum();
        assert!(total <= 3 * PIECE_MAX && total > 2 * PIECE_MAX, "{total}");
    }
}
