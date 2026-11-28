//! Conversions to and from `iced_core` types, behind the `iced` feature. Key enums convert in
//! `input::keys`, beside their tables.

use iced_core::keyboard::Modifiers;

use crate::geometry::{Point, Rect, Size, Vector};
use crate::input::{Modifier, ModifierSet};

impl<T> From<iced_core::Point<T>> for Point<T> {
    fn from(p: iced_core::Point<T>) -> Self {
        Point::new(p.x, p.y)
    }
}

impl<T> From<Point<T>> for iced_core::Point<T> {
    fn from(p: Point<T>) -> Self {
        iced_core::Point { x: p.x, y: p.y }
    }
}

impl<T> From<iced_core::Vector<T>> for Vector<T> {
    fn from(v: iced_core::Vector<T>) -> Self {
        Vector::new(v.x, v.y)
    }
}

impl<T> From<Vector<T>> for iced_core::Vector<T> {
    fn from(v: Vector<T>) -> Self {
        iced_core::Vector { x: v.x, y: v.y }
    }
}

impl<T> From<iced_core::Size<T>> for Size<T> {
    fn from(s: iced_core::Size<T>) -> Self {
        Size::new(s.width, s.height)
    }
}

impl<T> From<Size<T>> for iced_core::Size<T> {
    fn from(s: Size<T>) -> Self {
        iced_core::Size {
            width: s.width,
            height: s.height,
        }
    }
}

impl<T> From<iced_core::Rectangle<T>> for Rect<T> {
    fn from(r: iced_core::Rectangle<T>) -> Self {
        Rect {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }
}

impl<T> From<Rect<T>> for iced_core::Rectangle<T> {
    fn from(r: Rect<T>) -> Self {
        iced_core::Rectangle {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }
}

/// `ControlOrMeta` becomes `Modifiers::COMMAND`: Logo on macOS and Control elsewhere.
impl From<ModifierSet> for Modifiers {
    fn from(set: ModifierSet) -> Self {
        set.iter().fold(Modifiers::empty(), |held, modifier| {
            held | match modifier {
                Modifier::ControlOrMeta => Modifiers::COMMAND,
                Modifier::Control => Modifiers::CTRL,
                Modifier::Alt => Modifiers::ALT,
                Modifier::Shift => Modifiers::SHIFT,
                Modifier::Meta => Modifiers::LOGO,
            }
        })
    }
}

/// iced has no symbolic `ControlOrMeta`, so the result never holds it.
impl From<Modifiers> for ModifierSet {
    fn from(held: Modifiers) -> Self {
        [
            (Modifiers::CTRL, Modifier::Control),
            (Modifiers::ALT, Modifier::Alt),
            (Modifiers::SHIFT, Modifier::Shift),
            (Modifiers::LOGO, Modifier::Meta),
        ]
        .into_iter()
        .filter(|(flag, _)| held.contains(*flag))
        .map(|(_, modifier)| modifier)
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{KeyCode, NamedKey};
    use iced_core::keyboard::key;

    #[test]
    fn geometry_round_trips() {
        let p = Point::new(1.0, 2.0);
        assert_eq!(Point::from(iced_core::Point::from(p)), p);
        let v = Vector::new(3.0, -4.0);
        assert_eq!(Vector::from(iced_core::Vector::from(v)), v);
        let s = Size::new(5_u32, 6);
        assert_eq!(Size::from(iced_core::Size::from(s)), s);
        let r = Rect::new(Point::new(1.0, 2.0), Size::new(3.0, 4.0));
        let iced_rect = iced_core::Rectangle::from(r);
        assert_eq!(
            iced_rect,
            iced_core::Rectangle::new(
                iced_core::Point::new(1.0, 2.0),
                iced_core::Size::new(3.0, 4.0)
            )
        );
        assert_eq!(Rect::from(iced_rect), r);
    }

    #[test]
    fn modifiers_convert() {
        let set = ModifierSet::CONTROL | ModifierSet::SHIFT;
        assert_eq!(Modifiers::from(set), Modifiers::CTRL | Modifiers::SHIFT);
        assert_eq!(ModifierSet::from(Modifiers::CTRL | Modifiers::SHIFT), set);
        assert_eq!(
            Modifiers::from(ModifierSet::CONTROL_OR_META),
            Modifiers::COMMAND
        );
        assert_eq!(
            Modifiers::from(ModifierSet::ALT | ModifierSet::META),
            Modifiers::ALT | Modifiers::LOGO
        );
        assert_eq!(ModifierSet::from(Modifiers::empty()), ModifierSet::NONE);
    }

    #[test]
    fn every_named_key_and_code_round_trips_through_iced() {
        for named in NamedKey::ALL {
            let iced_named = key::Named::from(*named);
            assert_eq!(format!("{iced_named:?}"), named.name());
            assert_eq!(NamedKey::from(iced_named), *named);
        }
        for code in KeyCode::ALL {
            let iced_code = key::Code::from(*code);
            assert_eq!(format!("{iced_code:?}"), code.name());
            assert_eq!(KeyCode::try_from(iced_code), Ok(*code));
        }
    }
}
