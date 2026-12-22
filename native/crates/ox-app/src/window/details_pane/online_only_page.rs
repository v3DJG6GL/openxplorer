// SPDX-License-Identifier: AGPL-3.0-only
//! The Preview pane's page of a file a cloud client keeps online only
//! (DEV-016): the file's icon, "Available when online" and "Download and
//! preview". Nothing of the file is read until the button is pressed:
//! then it is read to its end off the main thread, which has the client
//! download it ([`crate::online_only::download`]), while the page says
//! "Downloading…"; once it is here its own page is shown, and its
//! thumbnail made. Another selection stops waiting for it; the client
//! may still finish the download, since a file system of virtual files
//! fetches a file whole once it is opened. The button keeps the keyboard
//! focus while it waits, doing nothing, and screen readers hear
//! "Downloading…" and any error.

use gtk::gio;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::window::BrowserWindow;

use super::preview_page::OnlineOnly;
use super::DetailsPane;

impl DetailsPane {
    /// Shows the page of `online`, the selection of `generation`
    /// ([`crate::online_only::download_page`]).
    pub(super) fn show_online_only(&self, generation: u64, online: &OnlineOnly) {
        let pane = self.downgrade();
        let current = move || {
            pane.upgrade()
                .filter(|pane| pane.imp().page_generation.get() == generation)
        };
        let start = {
            let current = current.clone();
            move || {
                let pane = current()?;
                let cancellable = gio::Cancellable::new();
                // Cancelled when the pane shows another page: the read
                // stops waiting for the file.
                pane.imp().page_cancellation.replace(Some(cancellable.clone()));
                Some(cancellable)
            }
        };
        let shown = online.page.clone();
        let downloaded = move |ok| {
            let pane = current()?;
            if ok {
                pane.forget_page();
                pane.show_page(Some(&shown));
            }
            pane.root().and_downcast::<BrowserWindow>()
        };
        let page = crate::online_only::download_page(
            online.art,
            online.uri.clone(),
            "preview-message",
            28,
            start,
            downloaded,
        );
        page.add_css_class("preview-online-only");
        if let Some(icon) = page.first_child() {
            icon.add_css_class("preview-message-icon");
        }
        self.show_online_page(page.upcast_ref());
    }

    /// The words of the page of a file kept online only, while it is
    /// shown, for tests.
    #[cfg(test)]
    pub(in crate::window) fn online_only_message(&self) -> Option<String> {
        let page = self.shown_online_page()?;
        crate::window::widget_tree::descendants::<gtk::Label>(&page)
            .first()
            .map(|label| label.text().to_string())
    }

    /// The button of the page of a file kept online only, while it is
    /// shown, for tests.
    #[cfg(test)]
    pub(in crate::window) fn online_only_button(&self) -> Option<gtk::Button> {
        crate::window::widget_tree::descendants::<gtk::Button>(&self.shown_online_page()?)
            .into_iter()
            .next()
    }
}
