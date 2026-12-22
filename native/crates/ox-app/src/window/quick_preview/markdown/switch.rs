// SPDX-License-Identifier: AGPL-3.0-only
//! What the window does for a formatted Markdown file: it follows its
//! links, and in Quick preview switches between formatted and source (the
//! bar's Markdown toggle, M) and goes from link to link with Tab.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use ox_core::i18n::{format_message, gettext};
use ox_core::markdown::Target;

use super::super::{readable_path, QuickPreview, TABBED};
use super::link_leads_to_file;
use super::view::MarkdownView;
use crate::window::details_pane::{is_markdown, PreviewFile, ShownMarkdown};
use crate::window::BrowserWindow;

impl BrowserWindow {
    /// Follows a link of the Markdown `file` that leaves its page: a web or
    /// mail address opens in the program for it; a file is looked for again
    /// and then shown in Quick preview, never opened with a program or
    /// started.
    pub(in crate::window) fn follow_markdown_link(&self, file: &PreviewFile, target: &Target) {
        match target {
            Target::Web(address) => {
                let launcher = gtk::UriLauncher::new(address);
                glib::spawn_future_local(glib::clone!(
                    #[weak(rename_to = window)]
                    self,
                    async move {
                        let launched = launcher.launch_future(Some(&window)).await;
                        if let Err(error) = launched {
                            if !error.matches(gtk::DialogError::Dismissed) {
                                window.show_message(&ox_core::system_error::message_of(&error));
                            }
                        }
                    }
                ));
            }
            Target::File(path) if self.takes_quick_preview() => {
                let (file, path) = (file.clone(), path.clone());
                glib::spawn_future_local(glib::clone!(
                    #[weak(rename_to = window)]
                    self,
                    async move {
                        window.show_linked_file(&file, path).await;
                    }
                ));
            }
            Target::File(_) | Target::Heading(_) => {}
        }
    }

    /// Shows the file at `path` from the folder of `document` on in Quick
    /// preview, if it is still a plain file there.
    async fn show_linked_file(&self, document: &PreviewFile, path: String) {
        let local_only = document.local_only;
        let linked = gio::File::for_uri(&document.uri)
            .parent()
            .map(|folder| folder.resolve_relative_path(&path).uri());
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        let is_there = match readable_path(document.uri.clone(), local_only).await {
            Ok(from) => gio::spawn_blocking(move || link_leads_to_file(&from, &path, local_only))
                .await
                .unwrap_or(false),
            Err(_) => false,
        };
        let Some(uri) = linked.filter(|_| is_there) else {
            self.show_message(&format_message(
                &gettext("File not found: {name}"),
                &[("name", &name)],
            ));
            return;
        };
        // From Quick preview, what opened it has the keyboard again.
        let opened_by = self
            .quick_preview()
            .filter(|_| self.shows_quick_preview())
            .and_then(|preview| preview.state.borrow().invoker.clone());
        let invoker = match opened_by {
            Some(invoker) => invoker.upgrade(),
            None => GtkWindowExt::focus(self),
        };
        self.quick_preview_file_at(&uri, invoker);
        if let Some(preview) = self.quick_preview() {
            preview.linked.replace(Some(uri.to_string()));
        }
    }

    /// Has the bar's Markdown toggle switch the file shown, and the file's
    /// caption and the toggle follow how it shows.
    pub(in crate::window::quick_preview) fn connect_quick_markdown(&self, preview: &QuickPreview) {
        preview.controls.connect_markdown(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                window.show_quick_markdown_again();
                window.save_quick_preview_options();
            }
        ));
        // On the window: the link may move the keyboard elsewhere, or to
        // another program, which then gets the release.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let followed = Rc::clone(&preview.enter_followed);
        keys.connect_key_released(move |_, key, _, _| {
            if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter) {
                followed.set(false);
            }
        });
        self.add_controller(keys);
        let followed = Rc::clone(&preview.enter_followed);
        self.connect_is_active_notify(move |_| followed.set(false));
        preview.pane.connect_markdown_shown(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |shown| {
                let Some(preview) = window.quick_preview() else {
                    return;
                };
                match shown {
                    ShownMarkdown::Formatted(caption) => window.show_quick_caption(caption),
                    ShownMarkdown::TooLarge => preview.controls.refuse_markdown(),
                    ShownMarkdown::Nothing => preview.controls.show_markdown(false),
                }
            }
        ));
    }

    /// Shows the Markdown file shown again, formatted or as written, as the
    /// user now wants it; the page before stays until it is read.
    pub(in crate::window::quick_preview) fn show_quick_markdown_again(&self) {
        let Some(preview) = self.quick_preview().filter(|preview| preview.layer.is_shown()) else {
            return;
        };
        let item = preview.state.borrow().item.clone();
        let Some(item) = item.filter(|item| is_markdown(&item.entry().name)) else {
            return;
        };
        preview.controls.show_markdown(true);
        preview.pane.keep_text_place();
        let folder_uri = self.current_uri().unwrap_or_default();
        let rules = self.preview_rules(&folder_uri, std::slice::from_ref(&item));
        let content = self.quick_pane_content(&item, rules);
        preview.pane.set_content(&content);
    }

    /// M: switches a Markdown file, or mutes a recording.
    pub(in crate::window::quick_preview) fn m_in_quick_preview(&self) {
        let switches = !self.quick_preview_loads()
            && self
                .quick_preview()
                .is_some_and(|preview| preview.controls.toggle_markdown());
        if !switches {
            self.mute_quick_preview();
        }
    }

    /// Tab on Quick preview's content goes to the next link of a formatted
    /// Markdown file, or the one before; whether there was one.
    pub(in crate::window::quick_preview) fn tab_to_quick_link(&self, direction: gtk::DirectionType) -> bool {
        let Some(preview) = self.quick_preview().filter(|preview| preview.body.is_focus()) else {
            return false;
        };
        let forward = direction != gtk::DirectionType::TabBackward;
        let page = preview.pane.markdown_shown_now();
        let moved = page.is_some_and(|page| page.view.move_to_link(forward));
        if moved {
            // The ring is around the link.
            preview.body.remove_css_class(TABBED);
        }
        moved
    }

    /// Enter follows the link the keyboard is on in the formatted `page`;
    /// held down, it does so once. Whether that was all it does.
    pub(in crate::window) fn enter_link(&self, page: Option<&MarkdownView>) -> bool {
        let Some(preview) = self.quick_preview() else {
            return false;
        };
        let followed = &preview.enter_followed;
        followed.set(followed.get() || page.is_some_and(MarkdownView::follow_link));
        followed.get()
    }

    /// Enter follows the link the keyboard is on, or opens the item shown;
    /// held down, it does not open what the link showed.
    pub(in crate::window::quick_preview) fn enter_quick_preview(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let page = preview.pane.markdown_shown_now();
        if !self.enter_link(page.as_ref().map(|page| &page.view)) {
            self.open_quick_previewed();
        }
    }
}
