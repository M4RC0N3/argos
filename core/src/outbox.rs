//! The events of the background process the window's page has not taken yet. The page takes them
//! as the answer of a command, which WebKit gets as data: a Tauri channel handed each one to the
//! page as JavaScript to run (`evaluateJavaScript`), and WebKit kept every script's source, 0.7 to
//! 1.2 GB an hour (18/11; measured in a bare WKWebView: 320,000 messages took the content process
//! from 11 to 487 MB by eval, and to 25 MB taken as data, one at a time).

use std::collections::VecDeque;

/// How many events wait at most: past it the page counts as gone, as a channel that failed.
pub const OUTBOX_MAX: usize = 20_000;

/// The events that wait for the page that subscribed last.
#[derive(Debug)]
pub struct Outbox<T> {
    page: u64,
    open: bool,
    events: VecDeque<T>,
    max: usize,
}

impl<T> Default for Outbox<T> {
    fn default() -> Self {
        Outbox::with_max(OUTBOX_MAX)
    }
}

impl<T> Outbox<T> {
    fn with_max(max: usize) -> Self {
        Outbox {
            page: 0,
            open: false,
            events: VecDeque::new(),
            max,
        }
    }

    /// A page subscribes: its number, and what an earlier page left goes.
    pub fn open(&mut self) -> u64 {
        self.page += 1;
        self.open = true;
        self.events.clear();
        self.page
    }

    /// An event for `page`: false, and not kept, when that page is no longer the one that takes,
    /// or when it stopped taking (`OUTBOX_MAX` waiting).
    pub fn put(&mut self, page: u64, event: T) -> bool {
        if !self.takes(page) {
            return false;
        }
        if self.events.len() >= self.max {
            self.open = false;
            self.events.clear();
            return false;
        }
        self.events.push_back(event);
        true
    }

    /// What `page` takes: every event that waits, oldest first (none, when none waits); `None`
    /// when another page subscribed since, or this one stopped taking.
    pub fn take(&mut self, page: u64) -> Option<Vec<T>> {
        self.takes(page).then(|| self.events.drain(..).collect())
    }

    fn takes(&self, page: u64) -> bool {
        self.open && page == self.page
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_takes_what_waits_in_order_and_then_nothing() {
        let mut o = Outbox::default();
        let page = o.open();
        assert!(o.put(page, 1));
        assert!(o.put(page, 2));
        assert_eq!(o.take(page), Some(vec![1, 2]));
        assert_eq!(o.take(page), Some(vec![]));
        assert!(o.put(page, 3));
        assert_eq!(o.take(page), Some(vec![3]));
    }

    #[test]
    fn a_new_page_drops_what_the_old_one_left_and_the_old_one_takes_nothing() {
        let mut o = Outbox::default();
        let old = o.open();
        assert!(o.put(old, 1));
        let new = o.open();
        assert_ne!(old, new);
        assert_eq!(o.take(old), None);
        assert!(!o.put(old, 2), "the old page's sink is told it is gone");
        assert!(o.put(new, 3));
        assert_eq!(o.take(new), Some(vec![3]));
    }

    #[test]
    fn past_the_cap_the_page_counts_as_gone_until_it_subscribes_again() {
        let mut o = Outbox::with_max(2);
        let page = o.open();
        assert!(o.put(page, 1));
        assert!(o.put(page, 2));
        assert!(!o.put(page, 3));
        assert_eq!(o.take(page), None);
        assert!(!o.put(page, 4));
        let again = o.open();
        assert!(o.put(again, 5));
        assert_eq!(o.take(again), Some(vec![5]));
    }

    #[test]
    fn nothing_is_kept_before_a_page_subscribes() {
        let mut o: Outbox<u32> = Outbox::default();
        assert!(!o.put(0, 1));
        assert_eq!(o.take(0), None);
    }
}
