//! Autosave as an explicit state machine: typing marks the note dirty and asks for a wake
//! [`DELAY`] later; each further keystroke pushes the deadline back. When the clock passes the
//! deadline the caller writes the note and reports how that went.

#[cfg(test)]
#[path = "save_tests.rs"]
mod tests;

/// Quiet time after the last keystroke before the note is written.
pub const DELAY: f64 = 0.4;

#[derive(Clone, Debug, PartialEq)]
pub enum Save {
    /// What's on screen is what's on disk.
    Clean,
    /// Edited; write once the clock reaches `due`.
    Pending { due: f64 },
    /// The last write failed. Still dirty: the next edit or ⌘S tries again.
    Failed { error: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The text changed at `now`.
    Edited { now: f64 },
    /// The clock moved to `now` (a wake or a frame).
    Tick { now: f64 },
    /// Write now if anything is unsaved (switching notes, ⌘S, closing, quitting).
    Flush,
    /// The write finished.
    Written(Result<(), String>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Ask for a wake at this clock time.
    WakeAt(f64),
    /// Write the note to disk now, then send [`Event::Written`].
    Write,
}

impl Save {
    pub fn is_dirty(&self) -> bool {
        !matches!(self, Save::Clean)
    }

    /// Advance the machine. Returns what the caller must do.
    pub fn step(&mut self, event: Event) -> Option<Effect> {
        match (&*self, event) {
            (_, Event::Edited { now }) => {
                let due = now + DELAY;
                *self = Save::Pending { due };
                Some(Effect::WakeAt(due))
            }
            (Save::Pending { due }, Event::Tick { now }) if now >= *due => Some(Effect::Write),
            (Save::Pending { .. } | Save::Failed { .. }, Event::Flush) => Some(Effect::Write),
            (_, Event::Written(Ok(()))) => {
                *self = Save::Clean;
                None
            }
            (_, Event::Written(Err(error))) => {
                *self = Save::Failed { error };
                None
            }
            _ => None,
        }
    }
}
