// SPDX-License-Identifier: AGPL-3.0-only
//! A Markdown file formatted in the panes and in Quick preview's
//! ([`crate::window::quick_preview::markdown`]): where the page sits, the
//! links that leave it, and its keys in the panes.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib};
use ox_core::markdown::Target;

use super::contents::{MARGIN, MARKDOWN, TEXT_INSET, TEXT_LEADING, TEXT_PADDING};
use super::document_text::offer_text_menu;
use super::preview_page::PreviewFile;
use super::DetailsPane;
use crate::window::preview_zoom;
use crate::window::quick_preview::markdown::{
    is_dark_page, read_markdown, top_line, Formatted, MarkdownPage, PageLook, ReadMarkdown,
};

/// How a Markdown file shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) enum ShownMarkdown<'a> {
    /// Formatted, with its caption as a text, or where the link the
    /// keyboard is on leads.
    Formatted(&'a str),
    /// As written: it is too large to format.
    TooLarge,
    /// Not at all: it is no text, or may not be read.
    Nothing,
}

type Told = dyn Fn(ShownMarkdown<'_>);

/// Whom the pane tells how a Markdown file shows.
#[derive(Clone)]
pub(super) struct MarkdownShown(Rc<Told>);

impl std::fmt::Debug for MarkdownShown {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("MarkdownShown")
    }
}

impl DetailsPane {
    /// Calls `shown` with how a Markdown file that is to show formatted
    /// does, and when one does not show either way.
    pub(in crate::window) fn connect_markdown_shown(&self, shown: impl Fn(ShownMarkdown<'_>) + 'static) {
        self.imp()
            .markdown_shown
            .replace(Some(MarkdownShown(Rc::new(shown))));
    }

    /// Reads the Markdown `file` at `path` for the selection `generation`
    /// and shows it if that is still the selection.
    pub(super) async fn markdown_page(
        pane: glib::WeakRef<Self>,
        generation: u64,
        path: std::path::PathBuf,
        file: PreviewFile,
        cancellation: gio::Cancellable,
    ) {
        let Some(dark) = pane.upgrade().map(|pane| is_dark_page(&pane.contents().text)) else {
            return;
        };
        let local_only = file.local_only;
        let read = gio::spawn_blocking(move || read_markdown(&path, local_only, dark, &cancellation)).await;
        let Some(pane) = pane.upgrade().filter(|pane| pane.is_current(generation)) else {
            return;
        };
        match read {
            Ok(Some(ReadMarkdown::Formatted(read))) => {
                let caption = read.caption.clone();
                crate::crash_guard::guarded("the Preview pane", || pane.show_markdown(*read, file));
                pane.tell_markdown(ShownMarkdown::Formatted(&caption));
            }
            Ok(Some(ReadMarkdown::TooLarge(text))) => {
                crate::crash_guard::guarded("the Preview pane", || pane.show_text(&text));
                pane.tell_markdown(ShownMarkdown::TooLarge);
            }
            _ => {
                pane.show_no_preview(None);
                pane.tell_markdown(ShownMarkdown::Nothing);
            }
        }
    }

    /// Tells how the Markdown file shows, or that a text does not.
    pub(super) fn tell_markdown(&self, how: ShownMarkdown<'_>) {
        let told = self.imp().markdown_shown.borrow().clone();
        if let Some(MarkdownShown(told)) = told {
            told(how);
        }
    }

    /// Notes the line of the file at the top of the text shown, which is
    /// about to show again the other way ([`Self::kept_line`]).
    pub(in crate::window) fn keep_text_place(&self) {
        let line = match self.markdown_shown_now() {
            Some(page) => page.view.source_line(),
            None => top_line(&self.contents().text),
        };
        let kept = self.shown_file().map(|file| (file, line));
        self.imp().kept_line.replace(kept);
    }

    /// The line to start at of the file shown, if it is the one noted.
    pub(super) fn kept_line(&self) -> Option<f64> {
        let (file, line) = self.imp().kept_line.take()?;
        (self.shown_file()? == file && line > 0.0).then_some(line)
    }

    /// Shows `read`, the Markdown `file`, from its top.
    fn show_markdown(&self, read: Formatted, file: PreviewFile) {
        let follow = {
            let pane = self.downgrade();
            Rc::new(move |target: &Target| {
                let window = pane.upgrade().and_then(|pane| pane.root());
                if let Some(window) = window.and_downcast::<crate::window::BrowserWindow>() {
                    window.follow_markdown_link(&file, target);
                }
            })
        };
        let take_keyboard: Rc<dyn Fn()> = {
            let pane = self.downgrade();
            Rc::new(move || {
                if let Some(pane) = pane.upgrade() {
                    pane.take_markdown_keyboard();
                }
            })
        };
        let look = self.markdown_look();
        let caption = read.caption.clone();
        let page = MarkdownPage::new(read, look, follow, &take_keyboard);
        page.view.connect_stop(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move |address| pane.tell_markdown(ShownMarkdown::Formatted(address.unwrap_or(&caption)))
        ));
        if look.in_pane {
            for set_margin in [
                WidgetExt::set_margin_start,
                WidgetExt::set_margin_end,
                WidgetExt::set_margin_top,
                WidgetExt::set_margin_bottom,
            ] {
                set_margin(&page.scroller, MARGIN);
            }
            Self::read_markdown_keys(&page);
        }
        offer_text_menu(page.view.upcast_ref(), move || take_keyboard());
        let contents = self.fresh_contents();
        page.set_wrapped(contents.text.wrap_mode() != gtk::WrapMode::None);
        contents.show_alone(MARKDOWN, &page.scroller);
        contents.markdown.replace(Some(page.clone()));
        self.zoom_text();
        if let Some(line) = self.kept_line() {
            page.view.show_source_line(line);
        }
    }

    /// Puts the keyboard where a click on the text should: as on the pages
    /// of a document in Quick preview, on the text itself in the panes.
    fn take_markdown_keyboard(&self) {
        if let Some(page) = self.markdown_shown_now().filter(|_| self.markdown_look().in_pane) {
            page.view.grab_focus();
        } else {
            self.take_text_keyboard();
        }
    }

    /// Lays the page shown out again in the room it has now.
    pub(super) fn lay_out_markdown(&self) {
        if let Some(page) = self.markdown_shown_now() {
            page.set_look(self.markdown_look());
        }
    }

    /// How a formatted page sits here: as the text beside it.
    fn markdown_look(&self) -> PageLook {
        let room = self.imp().page_room.get();
        let in_pane = room == super::PageRoom::default();
        let width = self.width().max(self.picture_width());
        if in_pane {
            return PageLook {
                top: TEXT_PADDING,
                bottom: TEXT_PADDING,
                side: TEXT_PADDING,
                leading: 0,
                width: width - 2 * MARGIN,
                in_pane,
            };
        }
        PageLook {
            top: room.top,
            bottom: room.bottom,
            side: room.side + TEXT_INSET,
            leading: TEXT_LEADING,
            width,
            in_pane,
        }
    }

    /// The formatted page, while the contents show it.
    pub(in crate::window) fn markdown_shown_now(&self) -> Option<MarkdownPage> {
        let contents = self.contents();
        let page = contents.markdown.borrow().clone()?;
        let shown = contents.stack.visible_child();
        (shown.as_ref() == Some(page.scroller.upcast_ref())).then_some(page)
    }

    /// Tab goes from link to link in the pane's `page` and then on, Enter
    /// follows the link it is on, once while it is held.
    fn read_markdown_keys(page: &MarkdownPage) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = view)]
            page.view,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| {
                let held = gdk::ModifierType::CONTROL_MASK
                    | gdk::ModifierType::ALT_MASK
                    | gdk::ModifierType::SUPER_MASK;
                let back = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
                let taken = !modifiers.intersects(held)
                    && match key {
                        gdk::Key::Tab | gdk::Key::KP_Tab | gdk::Key::ISO_Left_Tab => view.move_to_link(!back),
                        gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter => view
                            .root()
                            .and_downcast::<crate::window::BrowserWindow>()
                            .is_some_and(|window| window.enter_link(Some(&view))),
                        _ => false,
                    };
                if taken {
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
        ));
        page.view.add_controller(keys);
        let focus = gtk::EventControllerFocus::new();
        focus.connect_leave(glib::clone!(
            #[weak(rename_to = view)]
            page.view,
            move |_| view.go_to_stop(None)
        ));
        page.view.add_controller(focus);
    }

    /// What Quick preview's text zoom scales: the page's tag, or the
    /// text's.
    pub(super) fn text_target(&self) -> preview_zoom::Target {
        let contents = self.contents();
        match self.markdown_shown_now() {
            Some(page) => preview_zoom::Target::text(page.view.upcast_ref(), &page.zoom_tag()),
            None => preview_zoom::Target::text(&contents.text, &contents.zoom_tag),
        }
    }

    /// The text view shown: the formatted page's, or the text's.
    pub(super) fn text_view(&self) -> gtk::TextView {
        match self.markdown_shown_now() {
            Some(page) => page.view.upcast(),
            None => self.contents().text.clone(),
        }
    }
}
