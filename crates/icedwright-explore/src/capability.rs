//! The roles behind each capability, and the typed handles actions go through.
//!
//! Each list is written once and expands to the run-time role list candidates are drawn
//! from and a dispatcher that narrows an untyped handle to the role type with `into_role`.
//! A role in a list whose type lacks the capability does not compile, and a unit test checks
//! each list against the capability table in `icedwright-types`.

use icedwright::{Done, Harness, Locator, Role, Scope, TestProgram, role};
use icedwright::{Handle, Result};
use icedwright_types::role::{Checkable, Editable, Expandable, RangeValue, Selectable};

macro_rules! capability {
    (
        $(#[doc = $doc:literal])+
        $list:ident, $visitor:ident, $dispatch:ident, $capability:ident,
        [$($role:ident),+ $(,)?]
    ) => {
        $(#[doc = $doc])+
        pub(crate) const $list: &[Role] = &[$(Role::$role),+];

        /// An action that needs the capability, run on a handle of the node's role type.
        pub(crate) trait $visitor<P: TestProgram> {
            fn visit<R: $capability>(self, handle: Handle<'_, P, R>) -> Result<Done>;
        }

        /// Runs `visitor` on the node `locator` finds, narrowed to `node_role`, or `None`
        /// when the role lacks the capability.
        pub(crate) fn $dispatch<P: TestProgram>(
            harness: &mut Harness<P>,
            locator: Locator,
            node_role: Role,
            visitor: impl $visitor<P>,
        ) -> Option<Result<Done>> {
            match node_role {
                $(Role::$role => Some(visitor.visit(harness.locate(locator).into_role::<role::$role>())),)+
                _ => None,
            }
        }
    };
}

capability! {
    /// Roles that implement `Checkable`.
    CHECKABLE, CheckableAction, with_checkable, Checkable,
    [CheckBox, RadioButton, Switch, TreeItem, MenuItemCheckBox, MenuItemRadio]
}

capability! {
    /// Roles that implement `Editable`.
    EDITABLE, EditableAction, with_editable, Editable,
    [TextBox, SearchBox, PasswordInput, ComboBox, SpinButton]
}

capability! {
    /// Roles that implement `Selectable`.
    SELECTABLE, SelectableAction, with_selectable, Selectable,
    [RadioGroup, ComboBox, ListBox, TabList]
}

capability! {
    /// Roles that implement `Expandable`.
    EXPANDABLE, ExpandableAction, with_expandable, Expandable,
    [Button, ComboBox, TreeItem, Row, MenuItem]
}

capability! {
    /// Roles that implement `RangeValue`.
    RANGED, RangedAction, with_ranged, RangeValue,
    [Slider, SpinButton, Splitter]
}

/// Roles that are one of a group, so checking one unchecks another and unchecking does
/// nothing.
pub(crate) const ONE_OF_GROUP: &[Role] = &[Role::RadioButton, Role::MenuItemRadio];

#[cfg(test)]
mod tests {
    use icedwright_types::role::Capabilities;

    use super::*;

    fn with(capability: Capabilities) -> Vec<Role> {
        Role::ALL
            .iter()
            .copied()
            .filter(|role| role.capabilities().contains(capability))
            .collect()
    }

    #[test]
    fn every_list_matches_the_capability_table() {
        assert_eq!(CHECKABLE, with(Capabilities::CHECKABLE));
        assert_eq!(EDITABLE, with(Capabilities::EDITABLE));
        assert_eq!(SELECTABLE, with(Capabilities::SELECTABLE));
        assert_eq!(EXPANDABLE, with(Capabilities::EXPANDABLE));
        assert_eq!(RANGED, with(Capabilities::RANGE_VALUE));
        assert!(ONE_OF_GROUP.iter().all(|role| CHECKABLE.contains(role)));
    }
}
