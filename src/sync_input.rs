//! Window-local membership. Forward only user input after local UI dispatch.
//! Terminal replies, mouse reports and focus notifications bypass this path.
use super::*;
use std::collections::BTreeSet;

#[derive(Default, PartialEq, Eq)]
pub enum SyncInput {
    #[default]
    Off,
    All,
    Selected(BTreeSet<u64>),
}

impl SyncInput {
    pub fn member(&self, tab: &Tab) -> bool {
        match self {
            Self::Off => false,
            Self::All => tab.io.is_some(),
            Self::Selected(ids) => tab.io.is_some() && ids.contains(&tab.id),
        }
    }

    pub fn forget(&mut self, id: u64) {
        if let Self::Selected(ids) = self {
            ids.remove(&id);
            if ids.is_empty() {
                *self = Self::Off;
            }
        }
    }
}

impl App {
    pub fn set_sync(&mut self, mode: SyncInput) {
        // A pending read or repeat belongs to the old group.
        self.read = None;
        self.held.clear();
        #[cfg(any(windows, test))]
        self.release_keys();
        self.sync_input = mode;
        self.dirty = true;
    }

    pub fn sync_count(&self) -> usize {
        match &self.sync_input {
            SyncInput::Off => 0,
            SyncInput::All => self.tabs.iter().filter(|t| t.io.is_some()).count(),
            SyncInput::Selected(ids) => ids.len(),
        }
    }

    pub fn sync_status(&self) -> String {
        let label = if self.sync_input.member(self.active()) {
            self.lang.tr("Synced tabs", "同步分頁")
        } else {
            self.lang.tr("Sync paused", "同步暫停")
        };
        format!("{label} · {}", self.sync_count())
    }

    // Always enqueue to the source first. Never wait for a different PTY to
    // drain or retry an event that other recipients have already accepted.
    pub fn deliver_input(&mut self, mut push: impl FnMut(&mut Self, usize) -> bool) -> bool {
        let source = self.index;
        let accepted = push(self, source);
        if self.sync_input.member(self.active()) {
            let mut skipped = Vec::new();
            for i in 0..self.tabs.len() {
                if i != source
                    && self.sync_input.member(&self.tabs[i])
                    && (self.tabs[i].paste.is_some() || !push(self, i))
                {
                    skipped.push((i + 1).to_string());
                }
            }
            if !accepted {
                skipped.push((source + 1).to_string());
            }
            if !skipped.is_empty() {
                let msg = self.lang.tr("Input missed by tabs", "未收到輸入的分頁");
                self.toast_as(&format!("{msg} · {}", skipped.join(", ")), Tone::Error);
                return accepted;
            }
        }
        if !accepted {
            self.notice = self.lang.tr("Input queue full", "輸入佇列已滿").into();
            self.tone = Tone::Error;
            self.dirty = true;
        }
        accepted
    }
}
