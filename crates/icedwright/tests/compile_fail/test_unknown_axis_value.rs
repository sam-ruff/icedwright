// Matrix values are resolved while the macro expands: an unknown theme, a value of one axis
// in another, an unknown axis, an out-of-range scale and a malformed locale each fail at the
// offending token, before any path is resolved.

#[icedwright::test(matrix(themes(Theme::Light, Theme::Dim)))]
fn unknown_theme() {}

#[icedwright::test(matrix(themes(Size::Phone)))]
fn misplaced() {}

#[icedwright::test(matrix(colours(Theme::Dark)))]
fn unknown_axis() {}

#[icedwright::test(matrix(scales(ScaleFactor::new(0.2))))]
fn scale_out_of_range() {}

#[icedwright::test(matrix(locales(Locale::EN_GB, "en_GB")))]
fn malformed_locale() {}

#[icedwright::test(matrix(sizes(Size::Custom(0, 780))))]
fn zero_width() {}

#[icedwright::test(matrix(locales("en-gb", Locale::EN_GB)))]
fn duplicate_name() {}

fn main() {}
