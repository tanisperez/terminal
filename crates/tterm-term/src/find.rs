//! Find in the scrollback (#93): libghostty-vt's search over one terminal, driven in short steps,
//! and its matches on the visible rows as plain data. The matching is libghostty-vt's: ASCII
//! letters in any case, every other character exact, no patterns.

use std::time::{Duration, Instant};

use ghostty_vt::Terminal;
use ghostty_vt::search::{Search, Status};
use ghostty_vt::selection::Selection;
use ghostty_vt::terminal::PointSpace;

use crate::frame::{Match, ScrollState};

/// How far a search is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FindState {
    /// The matches found so far.
    pub total: usize,
    /// The current match, 0 being the newest one, at the bottom.
    pub current: Option<usize>,
}

/// A search over one terminal.
#[derive(Debug)]
pub(crate) struct Finder(Search);

impl Finder {
    /// A search for `text`, which has seen nothing of the terminal yet.
    pub(crate) fn new(terminal: &Terminal, text: &str) -> Result<Self, ghostty_vt::Error> {
        let mut search = Search::new(terminal)?;
        search.set_needle(terminal, Some(text))?;
        Ok(Self(search))
    }

    /// Changes the text, which starts the search again unless it is the same.
    pub(crate) fn set_text(
        &mut self,
        terminal: &Terminal,
        text: &str,
    ) -> Result<(), ghostty_vt::Error> {
        self.0.set_needle(terminal, Some(text))
    }

    /// Searches for about `budget`. Returns whether there is more to do.
    pub(crate) fn step(
        &mut self,
        terminal: &Terminal,
        budget: Duration,
    ) -> Result<bool, ghostty_vt::Error> {
        let start = Instant::now();
        loop {
            match self.0.status()? {
                Status::Complete => return Ok(false),
                Status::FeedRequired => self.0.feed(terminal)?,
                Status::Running => {
                    self.0.tick()?;
                }
            }
            if start.elapsed() >= budget {
                return Ok(self.0.status()? != Status::Complete);
            }
        }
    }

    /// Goes to the next match, older or newer, wrapping around, and scrolls to it when it is not
    /// visible. Returns whether there is one.
    pub(crate) fn select(
        &mut self,
        terminal: &Terminal,
        older: bool,
    ) -> Result<bool, ghostty_vt::Error> {
        if older {
            self.0.select_next(terminal)
        } else {
            self.0.select_prev(terminal)
        }
    }

    pub(crate) fn state(&self) -> Result<FindState, ghostty_vt::Error> {
        Ok(FindState {
            total: self.0.total_matches()?,
            current: self.0.selected_index()?,
        })
    }

    /// The matches on the visible rows, the current one last. Reads the terminal first: matches
    /// point into it and do not outlive a change.
    pub(crate) fn visible(
        &mut self,
        terminal: &Terminal,
        scroll: ScrollState,
        cols: u16,
    ) -> Result<Vec<Match>, ghostty_vt::Error> {
        self.0.feed(terminal)?;
        let mut matches = Vec::new();
        for found in self.0.viewport_matches(terminal)? {
            push_rows(&mut matches, terminal, &found, scroll, cols, false)?;
        }
        if let Some(found) = self.0.selected_match(terminal)? {
            let mut current = Vec::new();
            push_rows(&mut current, terminal, &found, scroll, cols, true)?;
            matches.retain(|other| {
                !current
                    .iter()
                    .any(|at| (at.row, at.start, at.end) == (other.row, other.start, other.end))
            });
            matches.append(&mut current);
        }
        Ok(matches)
    }
}

/// Adds the visible rows of `found`: one entry, or several for a match that wraps.
fn push_rows(
    matches: &mut Vec<Match>,
    terminal: &Terminal,
    found: &Selection<'_>,
    scroll: ScrollState,
    cols: u16,
    current: bool,
) -> Result<(), ghostty_vt::Error> {
    let (Some(start), Some(end)) = (
        terminal.point_from_grid_ref(&found.start(), PointSpace::Screen)?,
        terminal.point_from_grid_ref(&found.end(), PointSpace::Screen)?,
    ) else {
        return Ok(());
    };
    let first = u64::from(start.y).max(scroll.offset);
    let last = u64::from(end.y).min((scroll.offset + scroll.len).saturating_sub(1));
    for y in first..=last {
        matches.push(Match {
            row: (y - scroll.offset) as u16,
            start: if y == u64::from(start.y) { start.x } else { 0 },
            end: if y == u64::from(end.y) {
                end.x
            } else {
                cols.saturating_sub(1)
            },
            current,
        });
    }
    Ok(())
}
