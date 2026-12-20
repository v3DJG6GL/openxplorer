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

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use ox_core::i18n::gettext;

use crate::icons::ArtImage;
use crate::window::{BrowserWindow, ButtonStyle};

use crate::online_only::{say, DOWNLOADING, DOWNLOAD_AND_PREVIEW, ONLINE_ONLY};

use super::preview_page::OnlineOnly;
use super::DetailsPane;

/// The size of the file's icon, in pixels, as above "No preview
/// available.".
const ICON_SIZE: i32 = 96;

/// The room between the page's parts, in pixels.
const SPACING: i32 = 12;

impl DetailsPane {
    /// Shows the page of `online`, the selection of `generation`.
    pub(super) fn show_online_only(&self, generation: u64, online: &OnlineOnly) {
        let page = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(SPACING)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .css_classes(["preview-online-only"])
            .build();
        let icon = ArtImage::new(online.art, ICON_SIZE);
        icon.add_css_class("preview-message-icon");
        page.append(&icon);
        let message = gtk::Label::builder()
            .label(gettext(ONLINE_ONLY))
            .justify(gtk::Justification::Center)
            .wrap(true)
            .max_width_chars(28)
            .css_classes(["preview-message"])
            .build();
        page.append(&message);
        let button = gtk::Button::builder()
            .label(gettext(DOWNLOAD_AND_PREVIEW))
            .halign(gtk::Align::Center)
            .css_classes([ButtonStyle::Bordered.css_class()])
            .build();
        page.append(&button);
        let busy = Rc::new(Cell::new(false));
        button.connect_clicked(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            #[weak]
            message,
            #[strong]
            online,
            move |button| {
                // Pressed again while it waits: it goes on waiting.
                if !busy.replace(true) {
                    pane.download_and_preview(generation, &online, button, &message, &busy);
                }
            }
        ));
        self.show_online_page(page.upcast_ref());
    }

    /// Downloads the file of `online` and shows its page, if the selection
    /// is still that of `generation`; `button` waits meanwhile, `busy`
    /// until it is done, and `message` says how it goes.
    fn download_and_preview(
        &self,
        generation: u64,
        online: &OnlineOnly,
        button: &gtk::Button,
        message: &gtk::Label,
        busy: &Rc<Cell<bool>>,
    ) {
        let imp = self.imp();
        if imp.page_generation.get() != generation {
            return;
        }
        let cancellable = gio::Cancellable::new();
        // Cancelled when the pane shows another page: the read stops
        // waiting for the file.
        imp.page_cancellation.replace(Some(cancellable.clone()));
        // The button stays where the keyboard focus is, busy.
        button.update_state(&[gtk::accessible::State::Busy(true)]);
        say(message, &gettext(DOWNLOADING));
        let pane = self.downgrade();
        let button = button.downgrade();
        let message = message.downgrade();
        let busy = Rc::clone(busy);
        let online = online.clone();
        glib::spawn_future_local(async move {
            let downloaded = crate::online_only::download(online.uri.clone(), cancellable).await;
            let Some(pane) = pane
                .upgrade()
                .filter(|pane| pane.imp().page_generation.get() == generation)
            else {
                return;
            };
            match downloaded {
                Ok(()) => {
                    pane.forget_page();
                    pane.show_page(Some(&online.page));
                    // The views draw its thumbnail now, and the details
                    // pane reads what it can of it.
                    if let Some(window) = pane.root().and_downcast::<BrowserWindow>() {
                        window.refresh_item_icon(&online.uri);
                        window.update_details_pane();
                    }
                }
                Err(error) => {
                    if let Some(message) = message.upgrade() {
                        say(&message, &error);
                    }
                    if let Some(button) = button.upgrade() {
                        button.update_state(&[gtk::accessible::State::Busy(false)]);
                    }
                    busy.set(false);
                }
            }
        });
    }

    /// The words of the page of a file kept online only, while it is
    /// shown, for tests.
    #[cfg(test)]
    pub(in crate::window) fn online_only_message(&self) -> Option<String> {
        let page = self.shown_online_page()?;
        descendant::<gtk::Label>(&page).map(|label| label.text().to_string())
    }

    /// The button of the page of a file kept online only, while it is
    /// shown, for tests.
    #[cfg(test)]
    pub(in crate::window) fn online_only_button(&self) -> Option<gtk::Button> {
        descendant::<gtk::Button>(&self.shown_online_page()?)
    }
}

/// The first widget of type `W` inside `widget`, depth first.
#[cfg(test)]
fn descendant<W: IsA<gtk::Widget>>(widget: &gtk::Widget) -> Option<W> {
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Ok(found) = current.clone().downcast::<W>() {
            return Some(found);
        }
        if let Some(found) = descendant::<W>(&current) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}
