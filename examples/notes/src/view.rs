//! What each window shows.

use iced::widget::{
    Column, button, column, container, mouse_area, responsive, row, scrollable, span, stack, text,
    text_editor, text_input,
};
use iced::{Element, Fill, window};
use iced_cube::{selectable_text, selection_area};
use icedwright_probe::{role, semantic};

use crate::app::{Editing, Format, Ids, Message, Notes};
use crate::markdown::Segment;

/// Below this width the note list folds away behind a button.
pub const NARROW: f32 = 600.0;

const READER: &str = "reader";
const TITLE_LABEL: &str = "title-label";

impl Notes {
    pub fn view(&self, window: window::Id) -> Element<'_, Message> {
        if Some(window) == self.about {
            return self.about_view();
        }
        let page = column![
            self.drag_area(),
            self.toolbar(),
            self.banners(),
            responsive(move |size| self.body(size.width)),
        ]
        .height(Fill);
        if !self.hovering_files {
            return page.into();
        }
        let zone = container(text("Drop a Markdown file to import it"))
            .center(Fill)
            .style(container::bordered_box);
        stack![
            page,
            semantic(zone)
                .role(role::Region)
                .name("Drop zone")
                .test_id(Ids::DropZone)
        ]
        .into()
    }

    fn about_view(&self) -> Element<'_, Message> {
        let close = semantic(button(text("Close")).on_press(Message::CloseAbout))
            .role(role::Button)
            .name("Close");
        let content = column![
            semantic(text("Notes").size(24))
                .role(role::Heading)
                .name("Notes")
                .level(1),
            text(format!("Version {}", env!("CARGO_PKG_VERSION"))),
            text(format!("Language: {}", self.deps.locale.tag())),
            close,
        ]
        .spacing(12)
        .padding(16);
        semantic(content)
            .role(role::Dialog)
            .name("About Notes")
            .into()
    }

    fn drag_area(&self) -> Element<'_, Message> {
        let bar = container(text("Notes")).padding([6, 12]).width(Fill);
        semantic(mouse_area(bar).on_press(Message::DragWindow))
            .name("Drag area")
            .test_id(Ids::DragArea)
            .into()
    }

    fn toolbar(&self) -> Element<'_, Message> {
        let dirty = self.editing.as_ref().is_some_and(Editing::is_dirty);
        // --8<-- [start:save-button]
        let save = semantic(button(text("Save")).on_press_maybe(dirty.then_some(Message::Save)))
            .role(role::Button)
            .name("Save")
            .disabled(!dirty)
            .test_id(Ids::Save);
        // --8<-- [end:save-button]
        let bar = row![
            action("Refresh", Message::Refresh),
            save,
            action("Import", Message::Import),
            action("About", Message::OpenAbout),
        ]
        .spacing(8)
        .padding([4, 12]);
        semantic(bar)
            .role(role::Toolbar)
            .name("Notes")
            .test_id(Ids::Toolbar)
            .into()
    }

    fn banners(&self) -> Element<'_, Message> {
        let mut banners = Column::new().spacing(4).padding([0, 12]);
        if self.offline {
            let retry = semantic(button(text("Retry")).on_press(Message::Retry))
                .role(role::Button)
                .name("Retry")
                .test_id(Ids::Retry);
            let banner = container(
                row![
                    text("You are offline. Your changes are kept on this computer.").width(Fill),
                    retry,
                ]
                .spacing(8),
            )
            .padding(8)
            .width(Fill)
            .style(container::warning);
            banners = banners.push(
                semantic(banner)
                    .role(role::Alert)
                    .name("Offline")
                    .test_id(Ids::Offline),
            );
        }
        if let Some(error) = &self.error {
            let dismiss = semantic(button(text("Dismiss")).on_press(Message::DismissError))
                .role(role::Button)
                .name("Dismiss");
            let banner = container(row![text(error).width(Fill), dismiss].spacing(8))
                .padding(8)
                .width(Fill)
                .style(container::danger);
            banners = banners.push(semantic(banner).role(role::Alert).name(error.as_str()));
        }
        banners.into()
    }

    fn body(&self, width: f32) -> Element<'_, Message> {
        if width >= NARROW {
            return row![self.sidebar(), self.document()]
                .spacing(12)
                .padding(12)
                .height(Fill)
                .into();
        }
        let label = if self.sidebar_open {
            "Hide notes"
        } else {
            "Show notes"
        };
        let shown = if self.sidebar_open {
            self.sidebar()
        } else {
            self.document()
        };
        column![action(label, Message::ToggleSidebar), shown]
            .spacing(8)
            .padding(12)
            .height(Fill)
            .into()
    }

    fn sidebar(&self) -> Element<'_, Message> {
        let open = self.editing.as_ref().map(|editing| editing.id.as_str());
        let count = u32::try_from(self.summaries.len()).unwrap_or(u32::MAX);
        let rows = self.summaries.iter().zip(1..).map(|(summary, position)| {
            let title = summary.title.as_str();
            let link = semantic(
                button(text(title))
                    .on_press(Message::Open(summary.id.clone()))
                    .style(button::text)
                    .width(Fill),
            )
            .role(role::Link)
            .name(title);
            semantic(link)
                .role(role::ListItem)
                .name(title)
                .selected(open == Some(summary.id.as_str()))
                .position(position, count)
                .into()
        });
        let list = semantic(Column::with_children(rows).spacing(2))
            .role(role::List)
            .name("Notes")
            .test_id(Ids::NoteList);
        let sidebar = container(scrollable(list)).width(220).height(Fill);
        semantic(sidebar)
            .role(role::Navigation)
            .name("Notes")
            .test_id(Ids::Sidebar)
            .into()
    }

    fn document(&self) -> Element<'_, Message> {
        let Some(editing) = &self.editing else {
            return container(text("Pick a note to read it."))
                .center(Fill)
                .into();
        };
        let body = editing.content.text();
        let tab = semantic(button(text(editing.title.as_str())).style(button::secondary))
            .role(role::Tab)
            .name(editing.title.as_str())
            .selected(true)
            .test_id(Ids::EditorTab);
        let tabs = semantic(row![tab]).role(role::TabList).name("Open notes");
        // --8<-- [start:title-field]
        let title = row![
            semantic(text("Title")).key(TITLE_LABEL),
            semantic(
                text_input("Title", &editing.title)
                    .on_input(Message::TitleChanged)
                    .width(Fill),
            )
            .role(role::TextBox)
            .name("Title")
            .labelled_by(TITLE_LABEL)
            .value(editing.title.as_str())
            .test_id(Ids::Title),
        ]
        .spacing(8)
        .align_y(iced::Center);
        // --8<-- [end:title-field]
        let editor = semantic(
            text_editor(&editing.content)
                .on_action(Message::Edit)
                .height(200),
        )
        .role(role::TextBox)
        .name("Body")
        .multiline(true)
        .value(body)
        .test_id(Ids::Body);
        let mut document = Column::new()
            .spacing(8)
            .width(Fill)
            .height(Fill)
            .push(tabs)
            .push(title);
        if let Some(status) = self.status() {
            let line = container(text(status.text())).padding([4, 8]).width(Fill);
            document = document.push(
                semantic(line)
                    .role(role::Status)
                    .name(status.text())
                    .test_id(Ids::Status),
            );
        }
        document = document.push(formatting()).push(editor);
        if !editing.updated_at.is_empty() {
            let updated = format!(
                "{} {}",
                self.deps.locale.updated_label(),
                editing.updated_at
            );
            document = document.push(semantic(text(updated)).test_id(Ids::UpdatedAt));
        }
        document.push(reader(editing)).push(links(editing)).into()
    }
}

fn action(label: &'static str, message: Message) -> Element<'static, Message> {
    semantic(button(text(label)).on_press(message))
        .role(role::Button)
        .name(label)
        .into()
}

fn formatting() -> Element<'static, Message> {
    let bar = row![
        action("Bold", Message::Format(Format::Bold)),
        action("Italic", Message::Format(Format::Italic)),
        action("Heading", Message::Format(Format::Heading)),
        action("Link", Message::Format(Format::Link)),
        action("Undo", Message::Undo),
    ]
    .spacing(4);
    semantic(bar)
        .role(role::Toolbar)
        .name("Formatting")
        .test_id(Ids::Formatting)
        .into()
}

fn reader(editing: &Editing) -> Element<'_, Message> {
    let paragraphs = editing.reader.iter().map(|paragraph| {
        let spans: Vec<_> = paragraph
            .segments
            .iter()
            .map(|segment| match segment {
                Segment::Text(text) => span(text.as_str()),
                Segment::Link { label, url } => span(label.as_str()).link(url.clone()),
            })
            .collect();
        selectable_text(spans)
            .on_link_click(Message::OpenLink)
            .width(Fill)
            .into()
    });
    let area = selection_area(scrollable(Column::with_children(paragraphs).spacing(8)))
        .id(READER)
        .on_select(Message::Selected)
        .on_copy(Message::Copy);
    // iced-cube reports the area as a document.
    let named = semantic(area).name("Reader").test_id(Ids::Reader);
    container(named).height(Fill).into()
}

fn links(editing: &Editing) -> Element<'_, Message> {
    let rows = editing
        .reader
        .iter()
        .flat_map(|paragraph| paragraph.links())
        .map(|(label, url)| {
            let open = semantic(
                button(text(label))
                    .on_press(Message::OpenLink(url.to_owned()))
                    .style(button::text),
            )
            .role(role::Link)
            .name(label);
            let copy =
                semantic(button(text("Copy link")).on_press(Message::CopyLink(url.to_owned())))
                    .role(role::Button)
                    .name("Copy link")
                    .description(url);
            row![open, copy].spacing(8).into()
        });
    Column::with_children(rows).spacing(4).into()
}
