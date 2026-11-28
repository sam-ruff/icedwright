//! What a step leaves for its trace beyond messages, trees and frames: the point an action
//! used, its call log, the attempts of an `expect`, and the task changes seen while it ran.
//! Everything here is a plain value built from what the harness already knows, so recording
//! it never changes what the app does.

use std::collections::BTreeMap;

use icedwright_check::report::ActionReport;
use icedwright_trace::{Attempt, LogLine, StepKind, TraceTaskChange};
use icedwright_types::{Point, VirtualDuration};

use crate::effects::{TaskInfo, TaskState, UntypedTaskId};

/// One task change, as a step keeps it until its trace record is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskNote {
    pub(crate) task: UntypedTaskId,
    pub(crate) name: Option<&'static str>,
    pub(crate) at: VirtualDuration,
    pub(crate) change: TraceTaskChange,
}

/// What the current outermost step has noted so far.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct StepNotes {
    pub(crate) point: Option<Point>,
    pub(crate) log: Vec<LogLine>,
    pub(crate) attempts: Vec<Attempt>,
    pub(crate) tasks: Vec<TaskNote>,
}

impl StepNotes {
    /// The step's kind with the point an action used filled in.
    pub(crate) fn complete(&self, kind: StepKind) -> StepKind {
        match kind {
            StepKind::Action {
                action,
                locator,
                resolved,
                point: None,
                input,
            } => StepKind::Action {
                action,
                locator,
                resolved,
                point: self.point,
                input,
            },
            other => other,
        }
    }
}

/// The call log lines for an action that finished, in the order they happened.
pub(crate) fn action_log(action: &str, report: &ActionReport, at: VirtualDuration) -> Vec<LogLine> {
    let line = |text: String| LogLine { at, text };
    let mut lines = Vec::new();
    if report.frames_waited > 0 {
        let plural = if report.frames_waited == 1 { "" } else { "s" };
        lines.push(line(format!(
            "waited {} frame{plural} for the node to become actionable",
            report.frames_waited
        )));
    }
    if !report.scrolls.is_empty() {
        let plural = if report.scrolls.len() == 1 { "" } else { "s" };
        lines.push(line(format!(
            "scrolled {} scrollable{plural} to bring the node into view",
            report.scrolls.len()
        )));
    }
    if let Some(from) = report.nudged_from {
        lines.push(line(format!(
            "moved the press from {}, {} to keep it apart from the last click",
            coordinate(from.0.x),
            coordinate(from.0.y)
        )));
    }
    match report.point {
        Some(point) => lines.push(line(format!(
            "{action} at {}, {}",
            coordinate(point.0.x),
            coordinate(point.0.y)
        ))),
        None => lines.push(line(format!("{action} done"))),
    }
    let captured = report
        .statuses
        .iter()
        .filter(|status| matches!(status, iced_core::event::Status::Captured))
        .count();
    if !report.statuses.is_empty() {
        lines.push(line(format!(
            "{} input event{} delivered, {captured} captured by a widget",
            report.statuses.len(),
            if report.statuses.len() == 1 { "" } else { "s" },
        )));
    }
    if report.cursor_left {
        lines.push(line(
            "moved the pointer away afterwards so no tooltip stays open".to_owned(),
        ));
    }
    lines.extend(report.warnings.iter().map(|warning| line(warning.clone())));
    lines
}

/// A logical coordinate to a tenth of a pixel, without a trailing `.0`.
pub(crate) fn coordinate(value: f32) -> String {
    let tenths = (value * 10.0).round() / 10.0;
    if tenths.fract() == 0.0 {
        format!("{tenths:.0}")
    } else {
        format!("{tenths:.1}")
    }
}

/// The trace's name for a task moving `from` one state `to` another.
pub(crate) fn task_change(from: Option<TaskState>, to: TaskState) -> TraceTaskChange {
    match (from, to) {
        (None, TaskState::Pending | TaskState::Held) => {
            TraceTaskChange::Spawned { by_message: None }
        }
        (_, TaskState::Held) => TraceTaskChange::Held,
        (_, TaskState::Pending) => TraceTaskChange::Released,
        (_, TaskState::Resolved) => TraceTaskChange::Resolved,
        (_, TaskState::Finished) => TraceTaskChange::Finished,
        (_, TaskState::Failed) => TraceTaskChange::Failed {
            error: "the task failed".to_owned(),
        },
        (_, TaskState::Aborted) => TraceTaskChange::Aborted,
    }
}

/// Every task whose state differs from `known`, as notes at `at`; `known` is updated. A task
/// first seen already held or ended is noted as spawned and then as that state.
pub(crate) fn task_notes(
    known: &mut BTreeMap<UntypedTaskId, TaskState>,
    infos: &[TaskInfo],
    at: VirtualDuration,
) -> Vec<TaskNote> {
    let mut notes = Vec::new();
    for info in infos {
        let to = info.state();
        let from = known.insert(info.id(), to);
        if from == Some(to) {
            continue;
        }
        let note = |change| TaskNote {
            task: info.id(),
            name: info.name(),
            at,
            change,
        };
        if from.is_some() {
            notes.push(note(task_change(from, to)));
            continue;
        }
        notes.push(note(TraceTaskChange::Spawned { by_message: None }));
        if to != TaskState::Pending {
            notes.push(note(task_change(Some(TaskState::Pending), to)));
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    use icedwright_types::units::Logical;

    use super::*;

    fn at(ms: u64) -> VirtualDuration {
        VirtualDuration::from_millis(ms)
    }

    #[test]
    fn a_click_logs_its_wait_scroll_and_point() {
        let report = ActionReport {
            point: Some(Logical(Point::new(40.0, 12.5))),
            frames_waited: 2,
            statuses: vec![
                iced_core::event::Status::Ignored,
                iced_core::event::Status::Captured,
            ],
            warnings: vec!["nothing captured the release".to_owned()],
            ..ActionReport::default()
        };
        let texts: Vec<String> = action_log("click", &report, at(5))
            .into_iter()
            .map(|line| line.text)
            .collect();
        assert_eq!(
            texts,
            [
                "waited 2 frames for the node to become actionable",
                "click at 40, 12.5",
                "2 input events delivered, 1 captured by a widget",
                "nothing captured the release",
            ]
        );
    }

    #[test]
    fn coordinates_read_to_a_tenth_of_a_pixel() {
        assert_eq!(coordinate(598.6836), "598.7");
        assert_eq!(coordinate(40.0), "40");
        assert_eq!(coordinate(12.04), "12");
    }

    #[test]
    fn an_action_without_a_point_still_says_it_ran() {
        let lines = action_log("press", &ActionReport::default(), at(0));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "press done");
    }

    #[test]
    fn notes_fill_in_the_point_an_action_used() {
        let notes = StepNotes {
            point: Some(Point::new(3.0, 4.0)),
            ..StepNotes::default()
        };
        let kind = StepKind::Action {
            action: "click".to_owned(),
            locator: None,
            resolved: None,
            point: None,
            input: None,
        };
        let StepKind::Action { point, .. } = notes.complete(kind) else {
            panic!("an action stays an action");
        };
        assert_eq!(point, Some(Point::new(3.0, 4.0)));
        let advance = StepKind::Advance { by: at(5) };
        assert_eq!(notes.complete(advance.clone()), advance);
    }

    fn info(id: u64, state: TaskState) -> TaskInfo {
        let mut record = crate::runtime::TaskRecord::new(
            crate::effects::Spawn::Boot,
            icedwright_types::VirtualInstant::__from_offset(VirtualDuration::ZERO),
        );
        record.state = state;
        TaskInfo::from_record(UntypedTaskId::new(id), &record)
    }

    #[test]
    fn a_task_first_seen_held_or_done_is_spawned_then_that_once() {
        let mut known = BTreeMap::new();
        let infos = [
            info(1, TaskState::Pending),
            info(2, TaskState::Held),
            info(3, TaskState::Finished),
        ];
        let changes: Vec<(u64, TraceTaskChange)> = task_notes(&mut known, &infos, at(1))
            .into_iter()
            .map(|note| (note.task.get(), note.change))
            .collect();
        let spawned = TraceTaskChange::Spawned { by_message: None };
        assert_eq!(
            changes,
            [
                (1, spawned.clone()),
                (2, spawned.clone()),
                (2, TraceTaskChange::Held),
                (3, spawned),
                (3, TraceTaskChange::Finished),
            ]
        );
        assert!(
            task_notes(&mut known, &infos, at(2)).is_empty(),
            "nothing changed"
        );
        let released = task_notes(&mut known, &[info(2, TaskState::Pending)], at(3));
        assert_eq!(released.len(), 1);
        assert_eq!(released[0].change, TraceTaskChange::Released);
    }

    #[test]
    fn task_states_read_as_trace_changes() {
        use TaskState::{Aborted, Finished, Held, Pending, Resolved};
        assert_eq!(
            task_change(None, Pending),
            TraceTaskChange::Spawned { by_message: None }
        );
        assert_eq!(task_change(Some(Pending), Held), TraceTaskChange::Held);
        assert_eq!(task_change(Some(Held), Pending), TraceTaskChange::Released);
        assert_eq!(task_change(Some(Held), Resolved), TraceTaskChange::Resolved);
        assert_eq!(
            task_change(Some(Pending), Finished),
            TraceTaskChange::Finished
        );
        assert_eq!(
            task_change(Some(Pending), Aborted),
            TraceTaskChange::Aborted
        );
    }
}
