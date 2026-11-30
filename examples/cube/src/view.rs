//! The window: a sidebar, and the page it has chosen, under the app-wide overlays.

use iced::widget::{
    center, column, container, mouse_area, opaque, row, scrollable, span, stack, text,
};
use iced::{Color, Element, Length};
use iced_cube::application::command_palette;
use iced_cube::data::selectable_text::{selectable_text, selection_area};
use iced_cube::data::virtual_list;
use iced_cube::layout::split_pane;
use iced_cube::navigation::{document_tabs, sidebar};
use iced_cube::overlay::{context_menu, dropdown_menu, popover, toast, tooltip};
use iced_cube::{button, dialog, field, input, select};
use icedwright_probe::{ClickClock, role, semantic};

use crate::outline::Line;
use crate::{Cube, Ids, Message, Section, Status};

const PANEL: f32 = 16.0;

/// A text button annotated as a button with its label as its name.
fn action<'a>(label: &'a str, message: Message) -> Element<'a, Message> {
    semantic(button(label).on_press(message))
        .role(role::Button)
        .name(label)
        .into()
}

impl Cube {
    pub(crate) fn view(&self) -> Element<'_, Message> {
        let nav = semantic(sidebar(&self.nav).breakpoint(0.0).on_event(Message::Nav))
            .role(role::Navigation)
            .name("Sections")
            .test_id(Ids::Sections);

        let page = match self.section {
            Section::Library => self.library_page(),
            Section::Controls => self.controls_page(),
            Section::Rows => self.rows_page(),
            Section::Reading => self.reading_page(),
        };

        let page = semantic(container(page).padding(PANEL).width(Length::Fill))
            .role(role::Region)
            .name(self.section.label())
            .test_id(Ids::Page);
        let body = row![nav, page];
        let with_palette =
            command_palette::command_palette(&self.palette, body).on_event(Message::Palette);
        let with_confirm = self.confirm_dialog(with_palette.into());
        let with_toasts = toast::toasts(&self.toasts, with_confirm).on_event(Message::Toast);
        let base: Element<'_, Message> = with_toasts.into();
        if !self.plain_dialog {
            return base;
        }
        stack![base, plain_dialog()].into()
    }

    fn library_page(&self) -> Element<'_, Message> {
        let mut header = row![action(
            "Commands",
            Message::Palette(command_palette::Event::Open)
        )]
        .spacing(8);
        if let Some(error) = &self.error {
            header = header.push(
                semantic(text(error.as_str()))
                    .role(role::Alert)
                    .name(error.as_str()),
            );
        }
        let panes = split_pane(&self.panes, self.tree(), self.documents()).on_event(Message::Panes);
        column![header, panes].spacing(8).into()
    }

    fn tree(&self) -> Element<'_, Message> {
        let lines = self.outline.lines();
        let rows: Vec<Element<'_, Message>> =
            lines.into_iter().map(|line| self.tree_row(line)).collect();
        let tree = semantic(column(rows).spacing(2).width(Length::Fill))
            .role(role::Tree)
            .name("Library")
            .test_id(Ids::Tree);
        scrollable(tree).height(Length::Fill).into()
    }

    fn tree_row(&self, line: Line) -> Element<'_, Message> {
        let id = line.id;
        let indent = f32::from(line.level.saturating_sub(1)) * 20.0;
        let chevron: Element<'_, Message> = if line.folder {
            let label = if line.expanded { "Collapse" } else { "Expand" };
            semantic(button(if line.expanded { "v" } else { ">" }).on_press(Message::Toggle(id)))
                .role(role::Button)
                .name(format!("{label} {}", line.label))
                .into()
        } else {
            iced::widget::space().width(32).into()
        };
        let mut label = row![text(line.label.clone())].spacing(8);
        if line.busy {
            label = label.push(text("Loading..."));
        }
        let marker = if self.drop_target == Some(id) && self.dragging != Some(id) {
            "| "
        } else {
            ""
        };
        let content = row![
            iced::widget::space().width(indent),
            chevron,
            text(marker),
            mouse_area(container(label).width(Length::Fill).padding(4))
                .on_press(Message::RowPressed(id))
                .on_enter(Message::RowEntered(id))
                .on_release(Message::RowReleased(id)),
        ]
        .spacing(4);

        let mut annotated = semantic(content)
            .role(role::TreeItem)
            .name(line.label)
            .level(line.level)
            .position(line.position, line.siblings)
            .selected(self.selected == Some(id))
            .busy(line.busy)
            .test_id(Ids::TreeRow(id));
        if line.folder {
            annotated = annotated.expanded(line.expanded);
        }
        context_menu::keyed(&self.row_menu, id, annotated)
            .on_event(Message::RowMenu)
            .into()
    }

    fn documents(&self) -> Element<'_, Message> {
        let strip = semantic(document_tabs(&self.tabs).on_event(Message::Tabs))
            .role(role::TabList)
            .name("Documents")
            .test_id(Ids::Documents);
        let panel: Element<'_, Message> = match self.tabs.active() {
            Some(id) => {
                let label = self.outline.label(id).unwrap_or_default().to_owned();
                let body = self.documents.get(&id).map_or("Loading...", String::as_str);
                semantic(container(text(body)).padding(PANEL).width(Length::Fill))
                    .role(role::TabPanel)
                    .name(label)
                    .into()
            }
            None => text("Open a document from the tree").into(),
        };
        column![strip, panel].spacing(8).into()
    }

    fn controls_page(&self) -> Element<'_, Message> {
        let file_trigger =
            semantic(button("File").on_press(Message::FileMenu(dropdown_menu::Event::Toggle)))
                .role(role::Button)
                .name("File")
                .expanded(self.file_menu.is_open())
                .test_id(Ids::FileMenu);
        let file_menu = dropdown_menu(&self.file_menu, file_trigger).on_event(Message::FileMenu);

        let info_trigger = semantic(button("Info").on_press(Message::PopoverToggled))
            .role(role::Button)
            .name("Info")
            .expanded(self.popover_open);
        let info = popover(
            info_trigger,
            semantic(text("Popovers hold extra detail."))
                .role(role::Dialog)
                .name("Info"),
        )
        .open(self.popover_open)
        .on_dismiss(Message::PopoverDismissed);

        let help = tooltip(action("Help", Message::Notify), "Shows a toast");

        let status =
            semantic(select(&Status::ALL[..], Some(self.status)).on_select(Message::StatusChosen))
                .role(role::ComboBox)
                .name("Status")
                .value(self.status.to_string())
                .test_id(Ids::StatusSelect);

        let error = self.title_error();
        let title_input = semantic(
            input("Title", &self.title)
                .on_input(Message::TitleChanged)
                .invalid(error.is_some()),
        )
        .role(role::TextBox)
        .name("Title")
        .value(self.title.as_str())
        .required(true)
        .invalid(error.is_some())
        .description(error.unwrap_or_default())
        .test_id(Ids::TitleField);
        let title = field("Title", title_input)
            .required(true)
            .error_maybe(error);

        column![
            row![file_menu, info, help].spacing(8),
            status,
            title,
            row![
                action("Notify", Message::Notify),
                action("Open plain dialog", Message::OpenPlainDialog),
            ]
            .spacing(8),
        ]
        .spacing(16)
        .into()
    }

    fn rows_page(&self) -> Element<'_, Message> {
        let list = virtual_list(&self.rows, |_, label: &String| text(label.as_str()).into())
            .height(Length::Fill)
            .on_event(Message::Rows);
        let chosen = match &self.chosen_row {
            Some(row) => format!("Chosen: {row}"),
            None => "Chosen: none".to_owned(),
        };
        column![
            text(chosen),
            semantic(list)
                .role(role::List)
                .name("Rows")
                .test_id(Ids::Rows),
        ]
        .spacing(8)
        .into()
    }

    fn reading_page(&self) -> Element<'_, Message> {
        let area = selection_area(column![
            selectable_text::<String, _>(vec![span(
                "Double click a word to select it, or drag across the text."
            )]),
            selectable_text::<String, _>(vec![span(
                "Selections reach the app when the pointer is released."
            )]),
        ])
        .on_select(Message::TextSelected);
        let selected = match &self.selection {
            Some(text) => format!("Selected: {text}"),
            None => "Selected: nothing".to_owned(),
        };
        // Under its `icedwright` feature the area counts clicks on the probe's clock, which
        // iced-cube 0.0.23 does not declare.
        column![
            semantic(area)
                .name("Reading")
                .click_clock(ClickClock::Probe)
                .test_id(Ids::Reading),
            text(selected),
        ]
        .spacing(16)
        .into()
    }

    fn confirm_dialog<'a>(&'a self, base: Element<'a, Message>) -> Element<'a, Message> {
        let label = self
            .confirm_archive
            .and_then(|id| self.outline.label(id))
            .unwrap_or_default();
        dialog(base)
            .open(self.confirm_archive.is_some())
            .title("Archive item?")
            .description(format!("{label} will be moved to the archive."))
            .action(action("Cancel", Message::ArchiveCancelled))
            .action(action("Archive", Message::ArchiveConfirmed))
            .close_button(false)
            .on_dismiss(Message::ArchiveCancelled)
            .id(iced::widget::Id::new("cube-confirm-archive"))
            .into()
    }
}

/// A dialog from plain iced widgets: `opaque` stops the pointer, and the scrim is annotated
/// because nothing else can report it.
fn plain_dialog<'a>() -> Element<'a, Message> {
    let panel = semantic(
        container(
            column![
                text("Plain dialog"),
                text("Built with stack and opaque."),
                action("Close", Message::ClosePlainDialog),
            ]
            .spacing(12),
        )
        .padding(24)
        .style(container::rounded_box),
    )
    .role(role::Dialog)
    .name("Plain dialog")
    .modal(true)
    .test_id(Ids::PlainDialog);
    let scrim = center(panel).style(|_| container::Style {
        background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.5).into()),
        ..container::Style::default()
    });
    opaque(semantic(scrim).role(role::Scrim))
}
