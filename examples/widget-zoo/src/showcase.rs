//! The widgets page: every built-in iced 0.14 widget, unannotated.

use iced::mouse;
use iced::widget::canvas::{self, Geometry};
use iced::widget::{
    button, canvas as canvas_widget, center, checkbox, column, combo_box, container, float, grid,
    hover, image, keyed_column, markdown, mouse_area, opaque, pick_list, pin, progress_bar,
    qr_code, radio, responsive, rich_text, row, rule, scrollable, sensor, slider, space, span,
    stack, svg, table, text, text_editor, text_input, themer, toggler, tooltip, vertical_slider,
};
use iced::{Color, Element, Fill, Rectangle, Renderer, Theme};
use icedwright_probe::Messages;

use crate::Fruit;

const MARKDOWN: &str = "# Markdown\n\nA paragraph with a [link](https://example.com).\n\n- First item\n- Second item\n";

const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="#3366cc"/></svg>"##;

/// What the widgets page reacts to.
#[derive(Debug, Clone, Messages)]
pub enum ShowcaseMessage {
    /// The "Save" button was pressed.
    Save,
    /// The text input changed.
    Input(String),
    /// The editor was edited.
    Edit(iced::widget::text_editor::Action),
    /// The checkbox was toggled.
    Check(bool),
    /// The toggler was toggled.
    Toggle(bool),
    /// The radio button was chosen.
    Radio(Fruit),
    /// The slider moved.
    Slide(f32),
    /// The vertical slider moved.
    SlideVertical(f32),
    /// The pick list chose a fruit.
    Pick(Fruit),
    /// The combo box chose a fruit.
    Combo(Fruit),
    /// The mouse area was pressed.
    AreaPressed,
    /// The sensor's content was shown.
    Sensed,
    /// A Markdown link was clicked.
    Link(markdown::Uri),
}

/// The widgets page's state.
pub struct Showcase {
    saves: u32,
    input: String,
    editor: text_editor::Content,
    checked: bool,
    toggled: bool,
    radio: Option<Fruit>,
    slider: f32,
    vertical: f32,
    pick: Option<Fruit>,
    combo: combo_box::State<Fruit>,
    combo_choice: Option<Fruit>,
    area_presses: u32,
    sensed: bool,
    link: Option<markdown::Uri>,
    markdown: Vec<markdown::Item>,
    qr: Option<qr_code::Data>,
    image: image::Handle,
    svg: svg::Handle,
}

impl std::fmt::Debug for Showcase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Showcase")
            .field("saves", &self.saves)
            .field("input", &self.input)
            .field("checked", &self.checked)
            .field("toggled", &self.toggled)
            .field("radio", &self.radio)
            .field("pick", &self.pick)
            .field("combo_choice", &self.combo_choice)
            .finish_non_exhaustive()
    }
}

impl Showcase {
    pub(crate) fn new() -> Self {
        let pixels = [0x33, 0x66, 0xcc, 0xff].repeat(16 * 16);
        Self {
            saves: 0,
            input: String::new(),
            editor: text_editor::Content::with_text("A text editor"),
            checked: false,
            toggled: false,
            radio: None,
            slider: 25.0,
            vertical: 75.0,
            pick: None,
            combo: combo_box::State::new(Fruit::ALL.to_vec()),
            combo_choice: None,
            area_presses: 0,
            sensed: false,
            link: None,
            markdown: markdown::parse(MARKDOWN).collect(),
            qr: qr_code::Data::new("icedwright").ok(),
            image: image::Handle::from_rgba(16, 16, pixels),
            svg: svg::Handle::from_memory(SVG),
        }
    }

    /// How many times "Save" was pressed.
    #[must_use]
    pub fn saves(&self) -> u32 {
        self.saves
    }

    /// How many times the mouse area was pressed.
    #[must_use]
    pub fn area_presses(&self) -> u32 {
        self.area_presses
    }

    /// The last Markdown link clicked.
    #[must_use]
    pub fn link(&self) -> Option<&str> {
        self.link.as_deref()
    }

    /// Whether the sensor has seen its content.
    #[must_use]
    pub fn sensed(&self) -> bool {
        self.sensed
    }

    pub(crate) fn update(&mut self, message: ShowcaseMessage) {
        match message {
            ShowcaseMessage::Save => self.saves += 1,
            ShowcaseMessage::Input(value) => self.input = value,
            ShowcaseMessage::Edit(action) => self.editor.perform(action),
            ShowcaseMessage::Check(on) => self.checked = on,
            ShowcaseMessage::Toggle(on) => self.toggled = on,
            ShowcaseMessage::Radio(fruit) => self.radio = Some(fruit),
            ShowcaseMessage::Slide(value) => self.slider = value,
            ShowcaseMessage::SlideVertical(value) => self.vertical = value,
            ShowcaseMessage::Pick(fruit) => self.pick = Some(fruit),
            ShowcaseMessage::Combo(fruit) => self.combo_choice = Some(fruit),
            ShowcaseMessage::AreaPressed => self.area_presses += 1,
            ShowcaseMessage::Sensed => self.sensed = true,
            ShowcaseMessage::Link(uri) => self.link = Some(uri),
        }
    }

    pub(crate) fn view(&self) -> Element<'_, ShowcaseMessage> {
        let controls = column![
            text("Text"),
            rich_text::<(), _, _, _>([span("Rich "), span("text")]),
            button("Save").on_press(ShowcaseMessage::Save),
            checkbox(self.checked)
                .label("Checkbox")
                .on_toggle(ShowcaseMessage::Check),
            toggler(self.toggled)
                .label("Toggler")
                .on_toggle(ShowcaseMessage::Toggle),
            row(Fruit::ALL.map(|fruit| {
                radio(fruit.to_string(), fruit, self.radio, ShowcaseMessage::Radio).into()
            }))
            .spacing(12),
            slider(0.0..=100.0, self.slider, ShowcaseMessage::Slide),
            progress_bar(0.0..=100.0, self.slider),
            text_input("Text input", &self.input).on_input(ShowcaseMessage::Input),
            text_editor(&self.editor)
                .on_action(ShowcaseMessage::Edit)
                .height(80),
            pick_list(Fruit::ALL, self.pick, ShowcaseMessage::Pick).placeholder("Pick list"),
            combo_box(
                &self.combo,
                "Combo box",
                self.combo_choice.as_ref(),
                ShowcaseMessage::Combo
            ),
        ]
        .spacing(10);

        let layout = column![
            container(text("Container"))
                .padding(8)
                .style(container::bordered_box),
            rule::horizontal(1),
            row![text("Row"), space().width(16), text("of text")],
            grid([
                text("Grid 1").into(),
                text("Grid 2").into(),
                text("Grid 3").into()
            ])
            .columns(3),
            keyed_column([(1, text("Keyed 1").into()), (2, text("Keyed 2").into())]),
            table(
                [
                    table::column(text("Name"), |fruit: Fruit| text(fruit.to_string())),
                    table::column(text("Letter"), |fruit: Fruit| {
                        text(fruit.to_string().chars().take(1).collect::<String>())
                    }),
                ],
                Fruit::ALL,
            ),
            scrollable(column(
                (1..=8).map(|n| text(format!("Scrolled {n}")).into())
            ))
            .height(60),
            stack![
                container(space())
                    .width(120)
                    .height(40)
                    .style(container::rounded_box),
                center(text("Stack")).width(120).height(40),
            ],
            opaque(container(text("Opaque")).padding(4)),
            pin(text("Pinned")).x(8),
            float(text("Float")).scale(1.0),
            responsive(|size| text(format!("Responsive {}", size.width.round())).into()).height(24),
            themer(Some(Theme::Dark), container(text("Themer")).padding(4)),
        ]
        .spacing(10);

        let interactive = column![
            tooltip(
                button("Tooltip"),
                container(text("Zero delay"))
                    .padding(4)
                    .style(container::rounded_box),
                tooltip::Position::Bottom,
            ),
            hover(
                container(text("Hover base")).padding(8),
                container(text("Hover top")).padding(8),
            ),
            mouse_area(text("Mouse area")).on_press(ShowcaseMessage::AreaPressed),
            sensor(text("Sensor")).on_show(|_| ShowcaseMessage::Sensed),
            vertical_slider(0.0..=100.0, self.vertical, ShowcaseMessage::SlideVertical).height(80),
            markdown::view(&self.markdown, Theme::Light).map(ShowcaseMessage::Link),
            canvas_widget(Dot).width(48).height(48),
            image(self.image.clone()).width(32).height(32),
            svg(self.svg.clone()).width(32).height(32),
        ]
        .spacing(10);

        let interactive = match &self.qr {
            Some(data) => interactive.push(qr_code(data).cell_size(2)),
            None => interactive,
        };

        scrollable(row![controls, layout, interactive].spacing(24).padding(4))
            .width(Fill)
            .height(Fill)
            .into()
    }
}

#[derive(Debug, Clone, Copy)]
struct Dot;

impl canvas::Program<ShowcaseMessage> for Dot {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let radius = bounds.width.min(bounds.height) / 2.0;
        frame.fill(
            &canvas::Path::circle(frame.center(), radius),
            Color::from_rgb8(0x33, 0x66, 0xcc),
        );
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_counts_presses() {
        let mut showcase = Showcase::new();
        showcase.update(ShowcaseMessage::Save);
        showcase.update(ShowcaseMessage::Save);
        assert_eq!(showcase.saves(), 2);
    }

    #[test]
    fn a_link_click_is_remembered() {
        let mut showcase = Showcase::new();
        showcase.update(ShowcaseMessage::Link("https://example.com".to_owned()));
        assert_eq!(showcase.link(), Some("https://example.com"));
    }

    #[test]
    fn the_markdown_parses_into_items() {
        assert!(!Showcase::new().markdown.is_empty());
    }

    #[test]
    fn the_qr_code_data_is_valid() {
        assert!(Showcase::new().qr.is_some());
    }

    #[test]
    fn mouse_area_and_sensor_report() {
        let mut showcase = Showcase::new();
        showcase.update(ShowcaseMessage::AreaPressed);
        showcase.update(ShowcaseMessage::Sensed);
        assert_eq!(showcase.area_presses(), 1);
        assert!(showcase.sensed());
    }
}
