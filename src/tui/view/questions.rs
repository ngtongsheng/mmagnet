//! What the modals ask before something is moved or deleted.

use mmagnet::gate::HeldReason;
use mmagnet::worker::ipc::JobStatus;
use mmagnet::worker::queue::{FileState, JobFile, JobState};
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Style;

use super::super::input::Action;
use super::super::modal::{AlsoRemove, Button, Modal, Passage, TickBox};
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
        Vec::new(),
        "Keep held",
        vec![release],
    )
}

pub fn delete_file(file: &JobFile) -> Modal {
    let passages = vec![
        Passage {
            text: format!("File: {}", file.path.join("/")),
            style: Style::new().bold(),
            rows: 4,
        },
        Passage {
            text: "It is removed from quarantine for good.".to_owned(),
            style: Style::new().fg(theme::DIM),
            rows: 1,
        },
    ];
    let delete = Button {
        label: "Delete",
        key: KeyCode::Char('y'),
        danger: true,
        action: Action::Confirm,
    };
    Modal::new(
        "Delete this file?",
        passages,
        Vec::new(),
        "Keep held",
        vec![delete],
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
    let downloads = (delivered > 0).then(|| {
        let noun = if delivered == 1 { "file" } else { "files" };
        TickBox {
            what: AlsoRemove::Downloads,
            label: format!("Also move {delivered} {noun} from Downloads to the Recycle Bin"),
            ticked: false,
        }
    });
    // Ticked from the start: whoever deletes a job expects its .torrent file to go too.
    let on_disk = job.origin.as_ref().is_some_and(|path| path.is_file());
    let torrent = on_disk.then(|| TickBox {
        what: AlsoRemove::Torrent,
        label: "Also move the .torrent file to the Recycle Bin".to_owned(),
        ticked: true,
    });
    let tick_boxes = downloads.into_iter().chain(torrent).collect();
    let delete = Button {
        label: "Delete",
        key: KeyCode::Char('y'),
        danger: true,
        action: Action::Confirm,
    };
    Modal::new(
        "Delete this job?",
        passages,
        tick_boxes,
        "Keep",
        vec![delete],
    )
}
