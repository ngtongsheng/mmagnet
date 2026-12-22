//! What the modals ask before something is moved or deleted.

use ratatui::crossterm::event::KeyCode;
use ratatui::style::Style;
use rsmagnet::gate::HeldReason;
use rsmagnet::worker::ipc::JobStatus;
use rsmagnet::worker::queue::{FileState, JobFile, JobState};

use super::super::input::Action;
use super::super::modal::{Button, Modal, Passage};
use super::super::theme;
use super::job_name;

pub fn release(file: &JobFile) -> Modal {
    let why = match &file.state {
        FileState::Held { detail, .. } => detail.as_str(),
        _ => "",
    };
    // The reason comes first, so no name can push it off the screen.
    let passages = vec![
        Passage {
            text: format!("Held: {}", theme::file_look(&file.state).word),
            style: Style::new().fg(theme::HELD).bold(),
            rows: 1,
        },
        Passage {
            text: format!("File: {}", file.path.join("/")),
            style: Style::new(),
            rows: 4,
        },
        Passage {
            text: format!("Why: {why}"),
            style: Style::new(),
            rows: 3,
        },
        Passage {
            text: "Moves it out of quarantine into your output folder.".to_owned(),
            style: Style::new().fg(theme::DIM),
            rows: 1,
        },
    ];
    let release = Button {
        label: "Release",
        key: KeyCode::Char('y'),
        danger: false,
        action: Action::Confirm,
    };
    Modal::new(
        "Release this file?",
        passages,
        None,
        "Keep held",
        vec![release],
    )
}

pub fn delete(status: &JobStatus) -> Modal {
    let job = &status.job;
    let count = |counted: fn(&FileState) -> bool| {
        let files = job.files.iter();
        files.filter(|file| counted(&file.state)).count()
    };
    let held = count(
        |state| matches!(state, FileState::Held { reason, .. } if *reason != HeldReason::Missing),
    );
    let delivered =
        count(|state| matches!(state, FileState::Clean { .. } | FileState::Released { .. }));

    let mut lost = Vec::new();
    if matches!(
        job.state,
        JobState::Queued | JobState::Fetching | JobState::Downloading
    ) {
        lost.push("The download stops and its quarantined data is deleted.".to_owned());
    }
    match held {
        0 => {}
        1 => lost.push("1 held file is deleted for good.".to_owned()),
        held => lost.push(format!("{held} held files are deleted for good.")),
    }
    if lost.is_empty() {
        lost.push("The job leaves the list, with anything left in quarantine.".to_owned());
    }
    let name = Passage {
        text: job_name(status),
        style: Style::new().bold(),
        rows: 3,
    };
    let lost = lost.into_iter().map(|text| Passage {
        text,
        style: Style::new().fg(theme::DIM),
        rows: 2,
    });
    let passages = std::iter::once(name).chain(lost).collect();
    let tick_box = (delivered > 0).then(|| {
        let noun = if delivered == 1 { "file" } else { "files" };
        format!("Also move {delivered} {noun} from Downloads to the Recycle Bin")
    });
    let delete = Button {
        label: "Delete",
        key: KeyCode::Char('y'),
        danger: true,
        action: Action::Confirm,
    };
    Modal::new("Delete this job?", passages, tick_box, "Keep", vec![delete])
}
