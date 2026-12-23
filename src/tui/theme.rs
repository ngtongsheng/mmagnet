//! The colours, and how each state of a job or file looks. A state is always a word too, so colour
//! never carries meaning alone.

use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use rsmagnet::gate::HeldReason;
use rsmagnet::worker::queue::{FileState, Job, JobState, PauseReason};

pub const BACKGROUND: Color = Color::from_u32(0x000e_1718);
pub const TEXT: Color = Color::from_u32(0x00db_e7e5);
pub const DIM: Color = Color::from_u32(0x007f_9694);
pub const LINE: Color = Color::from_u32(0x0035_504f);
pub const ACCENT: Color = Color::from_u32(0x005f_d3c4);
pub const GOOD: Color = Color::from_u32(0x008f_d694);
pub const HELD: Color = Color::from_u32(0x00e8_b45a);
pub const BAD: Color = Color::from_u32(0x00f0_787a);
pub const SELECTED: Color = Color::from_u32(0x0017_302f);
pub const BUTTON: Color = Color::from_u32(0x0021_403f);
pub const HOVERED: Color = Color::from_u32(0x002f_5957);
/// The inside of a modal.
pub const MODAL: Color = Color::from_u32(0x0014_2223);
/// Text on a focused button.
pub const ON_FOCUS: Color = Color::from_u32(0x000b_1516);
/// What is behind an open modal.
pub const BEHIND: Color = Color::from_u32(0x003b_5150);
pub const BEHIND_FILLED: Color = Color::from_u32(0x0010_1c1d);

pub struct Look {
    pub word: &'static str,
    pub symbol: &'static str,
    pub color: Color,
}

impl Look {
    const fn new(symbol: &'static str, word: &'static str, color: Color) -> Self {
        Self {
            word,
            symbol,
            color,
        }
    }

    pub fn line(&self) -> Line<'static> {
        let style = Style::new().fg(self.color);
        Line::from_iter([
            Span::styled(self.symbol, style),
            Span::raw(" "),
            Span::styled(self.word, style),
        ])
    }
}

pub fn job_look(job: &Job) -> Look {
    match job.state {
        // A paused job has no state of its own: it is a queued one that is not started.
        JobState::Queued if job.paused == Some(PauseReason::DiskFull) => {
            Look::new("‖", "paused", HELD)
        }
        JobState::Queued if job.paused.is_some() => Look::new("‖", "paused", DIM),
        JobState::Queued => Look::new("○", "queued", DIM),
        JobState::Fetching => Look::new("●", "fetching", ACCENT),
        JobState::Downloading => Look::new("●", "downloading", ACCENT),
        JobState::Checking => Look::new("●", "checking", ACCENT),
        JobState::Done => Look::new("✓", "done", GOOD),
        JobState::Held => Look::new("▲", "held", HELD),
        JobState::Rejected => Look::new("×", "rejected", BAD),
        JobState::Failed => Look::new("×", "failed", BAD),
        JobState::Cancelled => Look::new("×", "cancelled", DIM),
    }
}

pub fn file_look(state: &FileState) -> Look {
    match state {
        FileState::Pending => Look::new("○", "waiting", DIM),
        FileState::Clean { .. } => Look::new("✓", "in Downloads", GOOD),
        FileState::Released { .. } => Look::new("✓", "released", GOOD),
        FileState::Held { reason, .. } => match reason {
            HeldReason::NotAllowlisted => Look::new("▲", "not on the allowlist", HELD),
            HeldReason::TypeMismatch => Look::new("▲", "type mismatch", HELD),
            HeldReason::Unscanned => Look::new("▲", "not scanned", HELD),
            HeldReason::NotMoved => Look::new("▲", "could not be moved", HELD),
            HeldReason::Threat => Look::new("×", "threat", BAD),
            HeldReason::Missing => Look::new("×", "missing", BAD),
        },
    }
}
