//! Drawing the list, plain or annotated.

use iced::widget::{
    button, center, checkbox, column, container, opaque, pick_list, responsive, row, scrollable,
    stack, text, text_input,
};
use iced::{Center, Color, Element, Fill, Renderer, Theme};
use icedwright_probe::{Semantic, role, semantic};

use crate::store::Item;
use crate::{Annotations, Filter, Ids, Message, SortOrder, Todo};

/// The width from which the new item's label sits beside its input rather than above it.
pub const WIDE_FROM: f32 = 400.0;

type Annotated<'a> = Semantic<'a, Message, Theme, Renderer>;

/// Wraps `content` with `describe` only in the annotated build.
fn annotate<'a>(
    on: Annotations,
    content: impl Into<Element<'a, Message>>,
    describe: impl FnOnce(Annotated<'a>) -> Element<'a, Message>,
) -> Element<'a, Message> {
    let content = content.into();
    match on {
        Annotations::Off => content,
        Annotations::On => describe(semantic(content)),
    }
}

impl Todo {
    /// Draws the list, with the toast and the confirmation dialog over it.
    pub fn view(&self) -> Element<'_, Message> {
        let on = self.annotations;
        let content = column![self.entry(), self.toolbar(), self.list()]
            .spacing(12)
            .padding(16);
        let content = match &self.error {
            Some(error) => {
                content.push(text(error.to_string()).color(Color::from_rgb8(0xb0, 0x20, 0x20)))
            }
            None => content,
        };

        let mut layers = stack![content].width(Fill).height(Fill);
        if self.toast.is_some() {
            let toast = container(text("Saved"))
                .padding(10)
                .style(container::rounded_box);
            let toast = annotate(on, toast, |t| t.role(role::Status).name("Saved").into());
            layers = layers.push(
                container(toast)
                    .width(Fill)
                    .height(Fill)
                    .align_x(Center)
                    .align_bottom(Fill)
                    .padding(16),
            );
        }
        if let Some(item) = self.confirming.and_then(|id| self.item(id)) {
            layers = layers.push(self.dialog(item));
        }
        layers.into()
    }

    fn entry(&self) -> Element<'_, Message> {
        let on = self.annotations;
        responsive(move |size| {
            let label = text("New item");
            let input = annotate(
                on,
                text_input("What needs doing?", &self.draft)
                    .on_input(Message::DraftChanged)
                    .on_submit(Message::Add)
                    .width(Fill),
                |input| {
                    input
                        .role(role::TextBox)
                        .name("New item")
                        .placeholder("What needs doing?")
                        .value(self.draft.as_str())
                        .test_id(Ids::NewItem)
                        .into()
                },
            );
            let add = annotate(on, button("Add").on_press(Message::Add), |add| {
                add.role(role::Button).name("Add").test_id(Ids::Add).into()
            });
            if size.width >= WIDE_FROM {
                row![label, input, add].spacing(8).align_y(Center).into()
            } else {
                column![label, row![input, add].spacing(8)]
                    .spacing(4)
                    .into()
            }
        })
        .height(64)
        .into()
    }

    fn toolbar(&self) -> Element<'_, Message> {
        let on = self.annotations;
        let filters = Filter::ALL.map(|filter| {
            let button = button(filter.label()).on_press(Message::Filter(filter));
            let button = if filter == self.filter {
                button.style(button::primary)
            } else {
                button.style(button::secondary)
            };
            annotate(on, button, |b| {
                b.role(role::ToggleButton)
                    .name(filter.label())
                    .pressed(filter == self.filter)
                    .into()
            })
        });
        let show_completed = annotate(
            on,
            checkbox(self.show_completed)
                .label("Show completed")
                .on_toggle(Message::ShowCompleted),
            |c| {
                c.role(role::CheckBox)
                    .name("Show completed")
                    .checked(self.show_completed)
                    .into()
            },
        );
        let sort = annotate(
            on,
            pick_list(SortOrder::ALL, self.sort, Message::Sort).placeholder("Sort"),
            |p| {
                p.role(role::ComboBox)
                    .name("Sort")
                    .value(self.sort.map(|order| order.to_string()).unwrap_or_default())
                    .into()
            },
        );
        let reload = annotate(on, button("Reload").on_press(Message::Reload), |r| {
            r.role(role::Button)
                .name("Reload")
                .busy(self.loading)
                .into()
        });
        row(filters)
            .push(show_completed)
            .push(sort)
            .push(reload)
            .spacing(8)
            .align_y(Center)
            .wrap()
            .vertical_spacing(8)
            .into()
    }

    fn list(&self) -> Element<'_, Message> {
        let on = self.annotations;
        let visible = self.visible();
        let count = u32::try_from(visible.len()).unwrap_or(u32::MAX);
        let rows = visible
            .into_iter()
            .zip(1..)
            .map(|(item, index)| self.row(item, index, count));
        let list = annotate(on, column(rows).spacing(6).padding([0, 12]), |l| {
            l.role(role::List)
                .name("Todos")
                .test_id(Ids::TodoList)
                .into()
        });
        scrollable(list).height(Fill).width(Fill).into()
    }

    fn row<'a>(&'a self, item: &'a Item, index: u32, count: u32) -> Element<'a, Message> {
        let on = self.annotations;
        let id = item.id;
        let check = annotate(
            on,
            checkbox(item.done)
                .label(item.title.as_str())
                .on_toggle(move |done| Message::Toggle(id, done))
                .width(Fill),
            |c| {
                c.role(role::CheckBox)
                    .name(item.title.as_str())
                    .checked(item.done)
                    .into()
            },
        );
        let delete = annotate(on, button("Delete").on_press(Message::AskDelete(id)), |d| {
            d.role(role::Button)
                .name("Delete")
                .test_id(Ids::Delete(id))
                .into()
        });
        annotate(on, row![check, delete].spacing(8).align_y(Center), |r| {
            r.role(role::ListItem)
                .name(item.title.as_str())
                .position(index, count)
                .into()
        })
    }

    fn dialog<'a>(&'a self, item: &'a Item) -> Element<'a, Message> {
        let on = self.annotations;
        let question = format!("Delete {}?", item.title);
        let delete = annotate(on, button("Delete").on_press(Message::ConfirmDelete), |d| {
            d.role(role::Button).name("Delete").into()
        });
        let cancel = annotate(
            on,
            button("Cancel")
                .on_press(Message::CancelDelete)
                .style(button::secondary),
            |c| c.role(role::Button).name("Cancel").into(),
        );
        let panel =
            container(column![text(question.clone()), row![delete, cancel].spacing(8)].spacing(12))
                .padding(16)
                .style(container::rounded_box);
        let panel = annotate(on, panel, |p| {
            p.role(role::Dialog).name(question).modal(true).into()
        });
        let scrim = center(panel).style(|_theme| container::Style {
            background: Some(Color::from_rgba8(0, 0, 0, 0.4).into()),
            ..container::Style::default()
        });
        let scrim = annotate(on, scrim, |s| s.role(role::Scrim).into());
        opaque(scrim)
    }
}
