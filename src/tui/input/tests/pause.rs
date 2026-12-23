use rsmagnet::worker::ipc::Response;
use rsmagnet::worker::queue::PauseReason;

use super::*;

/// The queue with one job in this state, and its job view.
fn screens(state: JobState, paused: Option<PauseReason>) -> [App; 2] {
    let listed = || {
        let mut status = job("1", "Show", state, Vec::new());
        status.job.paused = paused;
        listing(vec![status])
    };
    let mut opened = listed();
    opened.open_job();
    [listed(), opened]
}

fn pause() -> Request {
    Request::Pause { id: "1".to_owned() }
}

fn resume() -> Request {
    Request::Resume { id: "1".to_owned() }
}

#[test]
fn p_pauses_a_job_and_resumes_a_paused_one() {
    let cases = [
        (JobState::Downloading, None, pause()),
        (JobState::Fetching, None, pause()),
        (JobState::Queued, None, pause()),
        (JobState::Queued, Some(PauseReason::User), resume()),
        (JobState::Queued, Some(PauseReason::DiskFull), resume()),
    ];
    for (state, paused, request) in cases {
        for mut app in screens(state, paused) {
            assert_eq!(press(&mut app, KeyCode::Char('p')), Some(request.clone()));
            assert!(!app.asking());
        }
    }
}

#[test]
fn p_does_nothing_for_a_checking_or_ended_job() {
    for state in [
        JobState::Checking,
        JobState::Done,
        JobState::Held,
        JobState::Rejected,
        JobState::Failed,
        JobState::Cancelled,
    ] {
        for mut app in screens(state, None) {
            assert_eq!(press(&mut app, KeyCode::Char('p')), None, "{state}");
        }
    }
    assert_eq!(press(&mut App::default(), KeyCode::Char('p')), None);
}

#[test]
fn a_held_p_acts_once() {
    let held =
        KeyEvent::new_with_kind(KeyCode::Char('p'), KeyModifiers::NONE, KeyEventKind::Repeat);
    for mut app in screens(JobState::Downloading, None) {
        assert_eq!(send(&mut app, held), None);
    }
}

#[test]
fn the_pause_and_resume_buttons_can_be_clicked() {
    for mut app in screens(JobState::Downloading, None) {
        assert_eq!(click(&mut app, "Pause p"), Some(pause()));
    }
    for mut app in screens(JobState::Queued, Some(PauseReason::User)) {
        assert_eq!(click(&mut app, "Resume p"), Some(resume()));
    }
}

#[test]
fn the_answer_to_pause_and_resume_is_told() {
    let mut app = App::default();
    app.receive(&pause(), Ok(Response::Paused));
    assert_eq!(app.notice.as_deref(), Some("paused job 1"));
    app.receive(&resume(), Ok(Response::Resumed));
    assert_eq!(app.notice.as_deref(), Some("resumed job 1"));
}
