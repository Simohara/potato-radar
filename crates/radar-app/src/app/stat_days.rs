//! Time range for the local statistics page. Player detail still uses the separate /recent7 endpoint.
use super::*;

impl Radar {
    pub(super) fn requested_days(&self) -> u16 {
        self.selection.get().days
    }

    pub(super) fn request_recent(&self) {
        let query = self.selection.get();
        self.fetch(move |port| Some(get_recent(port, query)));
    }

    pub(super) fn close_period(&mut self) {
        if self.view.stats.period_open {
            self.period_seq = self.period_seq.wrapping_add(1);
            self.dismiss_note_input();
            self.view.stats.period_open = false;
            self.view.stats.invalid_days = false;
            self.reset_bar_hint();
            self.bump_scene();
        }
    }

    pub(super) fn select_period(&mut self, days: u16) {
        if self.view.tab != Tab::Stats || !self.view.stats.period_open { return; }
        if !(1..=recent::MAX_DAYS).contains(&days) {
            self.view.stats.invalid_days = true;
            self.bump_scene();
            return;
        }
        self.close_period();
        self.pressed = None;
        self.hits.borrow_mut().clear();
        self.selection.choose(self.account, days);
        if self.recent.as_ref().is_some_and(|got| got.answer.window_days() == days) {
            self.view.pending_days = None;
            self.pick_day(None);
            // The previous account can still be on screen while a switch is in flight.
            self.request_recent();
            return;
        }
        // Only replace the old table when its successor arrives, never relabel stale data.
        self.view.pending_days = Some(days);
        self.request_recent();
    }

    pub(super) fn edit_period(&mut self) {
        if self.view.tab != Tab::Stats || !self.view.stats.period_open { return; }
        let Some((post, waker)) = self.post.clone() else { return };
        let Some(rect) = self.hits.borrow().iter().find(|h| h.1 == Hit::PeriodCustom).map(|h| h.0) else { return };
        if self.noting.swap(true, Ordering::AcqRel) { return; }
        input::arm_multiline(&self.note_hwnd);
        self.period_seq = self.period_seq.wrapping_add(1);
        let (owner, scale, slot) = (dialog::owner(), self.view.scale.max(0.5), self.note_hwnd.clone());
        let (seq, text, busy) = (self.period_seq, self.requested_days().to_string(), self.noting.clone());
        std::thread::spawn(move || {
            // Allow pasting more than three digits so an out-of-range value is rejected, not truncated.
            if let Some(text) = input::ask_on_enter(owner, rect, scale, &text, 32, slot) {
                let _ = post.send(News::PeriodText(seq, text));
                waker.wake();
            } else {
                busy.store(false, Ordering::Release);
            }
        });
    }

    /// While a request is pending the visible data still belongs to the previous range.
    pub(super) fn shows_daily_list(&self) -> bool {
        self.recent.as_ref().is_some_and(|g| g.answer.window_days() <= view::stats::DAILY_LIMIT)
    }

    pub(super) fn turn_day_page(&mut self, page: usize) {
        if self.view.tab != Tab::Stats
            || !self.shows_daily_list()
            || self.active_summary().is_none_or(|s| page >= s.days.len().div_ceil(view::stats::DAYS_PER_PAGE))
        {
            return;
        }
        let stats = &mut self.view.stats;
        (stats.day_page, stats.day, stats.shown, stats.pick) = (page, None, None, None);
        stats.rows = Scroll::default();
        stats.ships = Scroll::default();
        (self.marks.out, self.marks.marker) = (None, None);
        self.view.pane = Scroll::default();
        self.reset_bar_hint();
        self.bump_scene();
    }

    pub(super) fn sync_day_page(&mut self) {
        let Some(summary) = self.active_summary() else { return };
        let days = &summary.days;
        let size = view::stats::DAYS_PER_PAGE;
        let detailed = self.shows_daily_list();
        if let Some(day) = self.view.stats.day {
            let page = if detailed {
                days.keys().rev().position(|d| d == day.as_str()).map(|i| i / size)
            } else {
                days.contains_key(day.as_str()).then_some(0)
            };
            if let Some(page) = page {
                self.view.stats.day_page = page;
            } else {
                let stats = &mut self.view.stats;
                (stats.day_page, stats.day, stats.shown, stats.pick) = (0, None, None, None);
                self.marks.marker = None;
            }
        } else {
            self.view.stats.day_page = if detailed { self.view.stats.day_page.min(days.len().saturating_sub(1) / size) } else { 0 };
        }
    }
}
