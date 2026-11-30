//! What most tests need: `use icedwright::prelude::*;`.

pub use crate::actions::{Click, ClickCount, Drag, Hover, MouseClick, OptionMatch, Type};
pub use crate::assert_semantic_snapshot;
pub use crate::config::{HangAfter, HangWindow, HarnessConfig};
pub use crate::effects::{ExternalSource, TaskId, TaskState, UntypedTaskId};
pub use crate::error::{Error, Result};
pub use crate::expect::expect;
pub use crate::fakes::FakeClipboard;
pub use crate::harness::{Handle, Harness, TestProgram};
pub use crate::messages::{MessageOrigin, MessageRecord};
pub use crate::snapshot::{Caret, Screenshot, SemanticOptions, Variant};
pub use crate::testing::{Environment, Fixture, FixtureError, Mount, Seed, TempDir, TestOutcome};
pub use crate::time::{VirtualDuration, VirtualInstant};
pub use crate::units::{Logical, ScaleFactor};
pub use crate::{chord, keystroke, message, sel};
pub use icedwright_check::assertion::{NodeMatcher, NodeView, Outcome};
pub use icedwright_locator::has_text;
pub use icedwright_locator::{AnyRole, Locator, Scope, TextMatch, role};
pub use icedwright_locator::{
    get_by_label, get_by_placeholder, get_by_role, get_by_test_id, get_by_text, get_by_tooltip,
    get_by_widget_id, page,
};
pub use icedwright_probe::{Fallible, NamedTask, TaskName, task_name};
pub use icedwright_types::input::{Chord, ModifierSet};
pub use icedwright_types::{Checked, Role};
pub use std::ops::Not as _;
