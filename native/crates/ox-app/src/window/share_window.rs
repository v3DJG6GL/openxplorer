// SPDX-License-Identifier: AGPL-3.0-only
//! The share window (CMD-037): what Share opens, from the command bar,
//! the Details pane and the compact menu's strip, as Windows 11's Share
//! opens its share window.
//!
//! It is one of the app's menus ([`MenuPopover`]), so the keyboard, the
//! screen reader names, the reduced motion and the room a narrow window
//! leaves are those of every menu: the arrow keys move between its rows,
//! Enter runs one, Escape closes it and the keyboard goes back where it
//! was. It opens from the button pressed, or over the file list when a
//! menu or the keyboard ran Share. Its heading is the shared file's icon
//! and name, or "N items", and its rows are the ways this computer has to
//! share the files, a section per provider ([`PROVIDERS`]), each listed
//! only when it offers something:
//!
//! - **Devices**: the phones paired with KDE Connect or GSConnect and
//!   connected now, by name, as Windows' share window lists a phone
//!   linked with Phone Link under Nearby Share; then "Bluetooth device…",
//!   where the computer has an adapter and a sender, which asks for the
//!   device as Send to's does.
//! - **Apps**: Email, through the desktop's Email portal, as Windows lists
//!   the mail apps under "Share using". It is there also where the
//!   desktop's Email portal cannot take files, grayed, and for more files
//!   than one email takes.
//! - **The sync client**, headed with its name (such as "Nextcloud"),
//!   where every file is in a folder a connected sync client of the
//!   ownCloud family syncs (Windows 11's share window lists `OneDrive`'s
//!   own Share options; whether it lists a third-party client's is
//!   unverified): the client's Share, "Copy private link"
//!   and "Send private link by email" where it offers them, with its own
//!   texts, grayed where it grays them (`super::share_client`). The
//!   client offers them for one item only, so for several they are
//!   grayed with the reason. The app keeps it in every mode, Pure
//!   Windows mode included, by the owner's decision (2026-12-20).
//!
//! A row that cannot run is grayed and says why under its label
//! ([`MenuPopover::set_shows_reasons`]).
//!
//! "Copy as path" ends it while the menus show the app's own commands
//! (CMD-041), which Pure Windows mode turns off, as Windows' share window
//! has no such row.
//!
//! "Share with" in the right-click menus is built from the same list
//! ([`share_targets`]), with two differences: it lists Mail recipient
//! only where the desktop's Email portal can attach files, where the
//! window keeps Email and says why; and it lists the phones only while
//! the menus show the app's own commands, where the window keeps them in
//! Pure Windows mode too. The sync client's section is the window's
//! alone.
//!
//! Opening it reads only lists the app keeps: the phones the app follows
//! on the session bus, the Bluetooth sender found on a worker thread
//! ([`crate::app_context::AppContext::bluetooth_sender`]) and whether the
//! Email portal answered when the window opened. Only a sync client is
//! asked, and only as the context menus ask it (DEV-018): the window
//! shows the client's recent answer at once, else waits up to
//! [`super::cloud_menu::POPUP_WAIT`] for it, else shows a grayed
//! "Waiting for an answer…" that the answer fills in when it comes.

use std::time::{Duration, Instant};

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use ox_core::integration::MAX_ATTACHMENTS;

use ox_core::cloud_files::client_menu::OfferedItem;

use super::context_menu::client_menu::{command_target, is_client_row, Grayed};
use super::context_menu::{SendToPhone, ONE_ITEM_AT_A_TIME};
use super::menu_popover::{ItemAvailability, MenuEntry, MenuHeading, MenuItem, MenuPopover, MenuStyle};
use super::window_action::WindowAction;
use super::BrowserWindow;
use crate::announcement::announce;
use crate::icons::{Art, Icon};

/// The name of the share window a folder pane keeps
/// ([`MenuPopover::kept_by`]).
const SHARE_WINDOW: &str = "share-window";

/// The least room kept between the file list's top and the share window
/// opened over it.
const CENTRED_MARGIN: i32 = 8;

/// The room between a button and the share window it opens, as every
/// menu keeps it.
const ANCHOR_GAP: i32 = 4;

/// How long a noted anchor stands for the Share that is running: a click
/// whose action did not run (Share was disabled) leaves one behind, which
/// a later Share from the keyboard must not open from.
const ANCHOR_LIFETIME: Duration = Duration::from_secs(1);

/// Where the share window opens from: the button that ran Share, or
/// `area` of it.
#[derive(Debug, Clone)]
pub(super) struct ShareAnchor {
    widget: glib::WeakRef<gtk::Widget>,
    area: Option<gdk::Rectangle>,
    /// When the button noted it.
    noted: Instant,
}

impl ShareAnchor {
    /// The anchor `area` of `widget`, or all of it with `None`.
    pub(super) fn new(widget: &gtk::Widget, area: Option<gdk::Rectangle>) -> Self {
        Self {
            widget: widget.downgrade(),
            area,
            noted: Instant::now(),
        }
    }

    /// Whether it was noted for the Share running now, not left behind by
    /// a click whose action did not run ([`ANCHOR_LIFETIME`]).
    pub(super) fn is_fresh(&self) -> bool {
        self.noted.elapsed() < ANCHOR_LIFETIME
    }
}

/// Notes that `button`, a Share button, ran Share, so the share window
/// opens from it ([`BrowserWindow::remember_share_anchor`]).
pub(super) fn remember_share_button(button: &gtk::Button) {
    if let Some(window) = button.root().and_downcast::<BrowserWindow>() {
        window.remember_share_anchor(button.upcast_ref(), None);
    }
}

/// One way this computer has to share files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShareTarget {
    /// The desktop's Bluetooth sender, which asks for the device.
    Bluetooth,
    /// The desktop's Email portal, which opens the email app.
    Email,
    /// A phone paired with KDE Connect or GSConnect.
    Phone(SendToPhone),
}

/// The share window's sections, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShareSection {
    /// Phones and Bluetooth, as Windows' Nearby Share.
    Devices,
    /// Email, as Windows' "Share using" apps.
    Apps,
}

impl ShareSection {
    /// The section's heading.
    fn heading(self) -> &'static str {
        match self {
            ShareSection::Devices => ox_core::i18n::gettext_static("Devices"),
            ShareSection::Apps => ox_core::i18n::gettext_static("Apps"),
        }
    }
}

impl ShareTarget {
    /// The section of the share window that lists it.
    pub(crate) fn section(&self) -> ShareSection {
        match self {
            ShareTarget::Bluetooth | ShareTarget::Phone(_) => ShareSection::Devices,
            ShareTarget::Email => ShareSection::Apps,
        }
    }

    /// Its row in "Share with" and Send to, named as Windows names them
    /// there: Bluetooth device, Mail recipient, the phone's name.
    pub(crate) fn menu_item(&self) -> MenuItem {
        match self {
            ShareTarget::Bluetooth => MenuItem::new(
                ox_core::i18n::gettext_static("Bluetooth device"),
                Icon::Bluetooth,
                WindowAction::SendToBluetooth,
            ),
            ShareTarget::Email => MenuItem::new(
                ox_core::i18n::gettext_static("Mail recipient"),
                Icon::MailColor20,
                WindowAction::ShareByEmail,
            ),
            ShareTarget::Phone(phone) => phone_item(phone),
        }
    }

    /// Its row in the share window for `facts`: "Bluetooth device…",
    /// which asks for the device, Email, the phone's name.
    fn window_item(&self, facts: &ShareFacts) -> MenuItem {
        match self {
            ShareTarget::Bluetooth => MenuItem::new(
                ox_core::i18n::gettext_static("Bluetooth device…"),
                Icon::Bluetooth,
                WindowAction::SendToBluetooth,
            ),
            ShareTarget::Email => MenuItem::new(
                ox_core::i18n::gettext_static("Email"),
                Icon::MailColor20,
                WindowAction::ShareByEmail,
            )
            .disabled_because(facts.files > MAX_ATTACHMENTS, too_many_attachments())
            .disabled_because(
                !facts.can_email,
                ox_core::i18n::gettext_static("This desktop can't email files."),
            ),
            ShareTarget::Phone(phone) => phone_item(phone),
        }
    }
}

/// A phone's row, named as KDE Connect or GSConnect names it, which sends
/// the files to it.
pub(crate) fn phone_item(phone: &SendToPhone) -> MenuItem {
    MenuItem::with_text_target(
        &phone.label,
        Icon::Phone,
        WindowAction::SendToPhone,
        &phone.target,
    )
}

/// Why Email is grayed for more files than one email takes.
fn too_many_attachments() -> String {
    ox_core::i18n::format_message(
        "One email takes up to {count} files.",
        &[("count", &MAX_ATTACHMENTS.to_string())],
    )
}

/// The ways to share that the computer has, in "Share with"'s order:
/// Bluetooth device where it has a sender (`bluetooth`), Mail recipient
/// where it has an email way (`email`), then the `phones`.
pub(crate) fn share_targets(bluetooth: bool, email: bool, phones: &[SendToPhone]) -> Vec<ShareTarget> {
    let mut targets = Vec::new();
    if bluetooth {
        targets.push(ShareTarget::Bluetooth);
    }
    if email {
        targets.push(ShareTarget::Email);
    }
    targets.extend(phones.iter().cloned().map(ShareTarget::Phone));
    targets
}

/// The commands of a sync client's menu (DEV-018) that the share window
/// lists, the client's share options; the rest stay in its submenu.
pub(crate) const CLIENT_SHARE_COMMANDS: [&str; 3] = ["SHARE", "COPY_PRIVATE_LINK", "EMAIL_PRIVATE_LINK"];

/// What a sync client has answered so far for the share window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ClientOffer {
    /// Nothing yet: a grayed "Waiting for an answer…" stands for its rows.
    Waiting,
    /// Its menu for the first file, drawn as number `number`.
    Offered {
        /// The number its rows' targets carry ([`command_target`]).
        number: u64,
        /// Its items, in its order, cleaned
        /// ([`ox_core::cloud_files::client_menu::clean_text`]).
        items: Vec<OfferedItem>,
    },
    /// It offered nothing, or did not answer, after its grayed row
    /// showed: the row stays, saying why.
    Grayed(Grayed),
}

/// The sync client that syncs every file shared, and what it offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClientShare {
    /// Its name, the section's heading.
    pub(crate) title: String,
    /// What it offers.
    pub(crate) offer: ClientOffer,
}

/// What the share window is opened for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ShareFacts {
    /// The ways to share ([`share_targets`]).
    pub(crate) targets: Vec<ShareTarget>,
    /// How many files are shared.
    pub(crate) files: usize,
    /// The desktop's Email portal can attach files; Email is grayed
    /// where it cannot.
    pub(crate) can_email: bool,
    /// The menus show the app's own commands (CMD-041), so the window
    /// ends with Copy as path.
    pub(crate) own_commands: bool,
    /// The sync client that syncs every file, while it is connected and
    /// can be asked for its menu.
    pub(crate) client: Option<ClientShare>,
}

/// A section of the share window: its heading and its rows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ShareGroup {
    /// The heading over its first row.
    pub(crate) heading: String,
    /// Its rows, in order.
    pub(crate) items: Vec<MenuItem>,
}

/// What one provider offers for the files that `ShareFacts` describes; a
/// group without rows lists nothing.
type Provider = fn(&ShareFacts) -> ShareGroup;

/// The providers, in the order the window lists their sections.
const PROVIDERS: [Provider; 3] = [devices, apps, sync_client];

/// The rows of the targets of `section`, in that section's order.
fn section_group(facts: &ShareFacts, section: ShareSection, order: fn(&ShareTarget) -> u8) -> ShareGroup {
    let mut targets: Vec<&ShareTarget> = facts
        .targets
        .iter()
        .filter(|target| target.section() == section)
        .collect();
    targets.sort_by_key(|target| order(target));
    ShareGroup {
        heading: section.heading().to_owned(),
        items: targets
            .into_iter()
            .map(|target| target.window_item(facts))
            .collect(),
    }
}

/// Devices: the phones, then Bluetooth device…, as Windows' Nearby Share
/// lists a linked phone first.
fn devices(facts: &ShareFacts) -> ShareGroup {
    section_group(facts, ShareSection::Devices, |target| {
        u8::from(*target == ShareTarget::Bluetooth)
    })
}

/// Apps: Email.
fn apps(facts: &ShareFacts) -> ShareGroup {
    section_group(facts, ShareSection::Apps, |_| 0)
}

/// The sync client's section: its share options, headed with its name.
fn sync_client(facts: &ShareFacts) -> ShareGroup {
    let Some(client) = &facts.client else {
        return ShareGroup {
            heading: String::new(),
            items: Vec::new(),
        };
    };
    ShareGroup {
        heading: client.title.clone(),
        items: client_share_items(client, facts.files),
    }
}

/// The grayed row that stands for the sync client's share options under
/// its name: what it does or did, so that the row tells it and not only
/// its accessible description, as the menus' "<client>…" does.
fn client_state_row(state: Grayed) -> MenuItem {
    let label = match state {
        Grayed::Waiting => ox_core::i18n::gettext_static("Waiting for an answer…"),
        Grayed::OffersNothing => ox_core::i18n::gettext_static("Nothing to share here"),
        Grayed::NoAnswer => ox_core::i18n::gettext_static("Did not answer"),
    };
    MenuItem::new(label, Icon::Cloud, WindowAction::SyncClientMenu).disabled_when(true)
}

/// The glyph of the sync client's share option `command`.
fn client_share_glyph(command: &str) -> Icon {
    match command {
        // Not Copy as path's chain: the address opens in a browser.
        "COPY_PRIVATE_LINK" => Icon::GlobeDesktop,
        "EMAIL_PRIVATE_LINK" => Icon::MailColor20,
        _ => Icon::Share,
    }
}

/// The rows of the sync client's section for `files` files: one
/// grayed row while it has not answered or offers nothing
/// ([`client_state_row`]); else its share options ([`CLIENT_SHARE_COMMANDS`]) in its
/// order, with its texts, grayed where it grays them, and all grayed with
/// the reason for more files than one.
pub(crate) fn client_share_items(client: &ClientShare, files: usize) -> Vec<MenuItem> {
    match &client.offer {
        ClientOffer::Waiting => vec![client_state_row(Grayed::Waiting)],
        ClientOffer::Grayed(why) => vec![client_state_row(*why)],
        ClientOffer::Offered { number, items } => items
            .iter()
            .enumerate()
            .filter(|(_, item)| CLIENT_SHARE_COMMANDS.contains(&item.command.as_str()))
            .map(|(index, item)| {
                MenuItem::with_text_target(
                    &item.text,
                    client_share_glyph(&item.command),
                    WindowAction::ShareThroughClient,
                    &command_target(*number, index),
                )
                .disabled_because(
                    !item.enabled,
                    ox_core::i18n::gettext_static("Not offered for this item."),
                )
                .disabled_because(files > 1, ox_core::i18n::gettext_static(ONE_ITEM_AT_A_TIME))
            })
            .collect(),
    }
}

/// What screen readers hear of the sync client `client` for `files` files:
/// its name and the rows that can be chosen, or what its grayed rows say,
/// which the keyboard never reaches.
fn client_announcement(client: &ClientShare, files: usize) -> String {
    let rows = client_share_items(client, files);
    let (grayed, offered): (Vec<_>, Vec<_>) = rows
        .iter()
        .partition(|item| item.availability == ItemAvailability::Disabled);
    let said = if offered.is_empty() { grayed } else { offered };
    let labels: Vec<&str> = said.iter().map(|item| item.label.as_str()).collect();
    ox_core::i18n::format_message(
        "{client}: {rows}",
        &[("client", &client.title), ("rows", &labels.join(", "))],
    )
}

/// Tells screen readers what the open share window `menu` shows of the
/// sync client of `facts` ([`client_announcement`]).
pub(super) fn announce_client(menu: &MenuPopover, facts: &ShareFacts) {
    if let Some(client) = &facts.client {
        announce(
            menu,
            &client_announcement(client, facts.files),
            gtk::AccessibleAnnouncementPriority::Medium,
        );
    }
}

/// As [`announce_client`], as `menu` opens: only while the client has
/// offered nothing, as the keyboard reaches what it offers.
pub(super) fn announce_client_state(menu: &MenuPopover, facts: &ShareFacts) {
    let offers = |client: &ClientShare| matches!(client.offer, ClientOffer::Offered { .. });
    if !facts.client.as_ref().is_some_and(offers) {
        announce_client(menu, facts);
    }
}

/// The share window's rows for `facts`: each provider's section that has
/// rows, its heading over its first row, then Copy as path while the
/// app's own commands are shown.
pub(crate) fn share_window_entries(facts: &ShareFacts) -> Vec<MenuEntry> {
    let mut entries: Vec<MenuEntry> = Vec::new();
    for group in PROVIDERS.iter().map(|provider| provider(facts)) {
        let mut items = group.items.into_iter();
        let Some(first) = items.next() else {
            continue;
        };
        entries.push(first.starting_section(&group.heading).into());
        entries.extend(items.map(MenuEntry::from));
    }
    if facts.own_commands {
        if !entries.is_empty() {
            entries.push(MenuEntry::Divider);
        }
        entries.push(
            MenuItem::new(
                ox_core::i18n::gettext_static("Copy as path"),
                Icon::CopyAsPath,
                WindowAction::CopyPathFromShare,
            )
            .with_shortcut("Ctrl+Shift+C")
            .into(),
        );
    }
    entries
}

impl BrowserWindow {
    /// What the share window lists for `files` files: every phone the app
    /// follows, also where the menus show only Windows' commands, as
    /// Windows' share window lists a phone linked with Phone Link; the
    /// Bluetooth sender as last found; and Email, always, grayed where the
    /// desktop cannot email files.
    fn share_facts(&self, files: usize) -> ShareFacts {
        let bluetooth = self.context().bluetooth_sender().is_some();
        ShareFacts {
            targets: share_targets(bluetooth, true, &self.followed_phones()),
            files,
            can_email: self.share_portal().is_some(),
            own_commands: self.own_menu_commands(),
            client: None,
        }
    }

    /// The share window's heading for the files at `sources`: the one
    /// selected item's icon and name, or "N items". Screen readers hear
    /// "Share “name”", or "Share N items".
    fn share_heading(&self, sources: &[String]) -> MenuHeading {
        let one = || -> Option<(Art, String)> {
            if let Some(uri) = self.selected_home_file() {
                let name = gtk::gio::File::for_uri(&uri)
                    .basename()
                    .map(|name| name.to_string_lossy().into_owned())?;
                // Drawn as Home draws the row.
                return Some((Art::for_file_name(&name), name));
            }
            let items = self.folder_pane().model().selected_items();
            let [item] = items.as_slice() else {
                return None;
            };
            Some((item.art(), item.entry().name.clone()))
        };
        if let (1, Some((art, title))) = (sources.len(), one()) {
            let name = ox_core::i18n::format_message("Share “{name}”", &[("name", &title)]);
            return MenuHeading { art, title, name };
        }
        let count = u64::try_from(sources.len()).unwrap_or(u64::MAX);
        let shown = count.to_string();
        let title = crate::folder_view::details::column_text::item_count_text(
            u32::try_from(sources.len()).unwrap_or(u32::MAX),
        );
        let name = ox_core::i18n::format_message(
            &ox_core::i18n::ngettext("Share {count} item", "Share {count} items", count),
            &[("count", &shown)],
        );
        MenuHeading {
            art: Art::Glyph(Icon::DocumentCopy),
            title,
            name,
        }
    }

    /// Opens the share window for the selected files from `anchor`, or
    /// over the file list without one or when the anchor is not shown
    /// (a compact window hides the command bar's Share). Nothing opens
    /// for a selection Share cannot share.
    pub(super) fn open_share_window(&self, anchor: Option<ShareAnchor>) {
        let Some((sources, folder)) = self.share_window_sources().filter(|_| self.share_offered()) else {
            return;
        };
        let pane: gtk::Widget = self.folder_pane().clone().upcast();
        if pane.root().is_none() {
            return;
        }
        // The keyboard goes back where it was once the window closes.
        let focus = GtkWindowExt::focus(self).map(|focus| focus.downgrade());
        let menu = MenuPopover::kept_by(&pane, SHARE_WINDOW);
        let mut facts = self.share_facts(sources.len());
        if folder {
            // Devices and Apps take files only (`super::share_client`).
            facts.targets.clear();
        }
        let waits = self.ask_share_client(&menu, &mut facts);
        menu.set_legacy_look(false, false);
        menu.set_windows_10_look(false);
        menu.set_shows_reasons(true);
        menu.set_entries(share_window_entries(&facts));
        menu.set_style_and_strip(MenuStyle::Classic, Vec::new());
        menu.set_heading(Some(self.share_heading(&sources)));
        menu.set_heading_shown(!anchor.as_ref().is_some_and(|anchor| self.names_the_file(anchor)));
        if let Some(area) = anchor.and_then(|anchor| anchor_area(&anchor, &pane)) {
            menu.set_halign(gtk::Align::Start);
            menu.set_pointing_to(Some(&area));
        } else {
            // Centred over the file list, as Windows centres its share
            // window over the window when no button opened it.
            menu.set_halign(gtk::Align::Center);
        }
        place_share_window(&menu, Placing::Opening);
        let window = self.downgrade();
        menu.after_close(move |_| {
            if let Some(window) = window.upgrade() {
                window.forget_share_client_when_idle();
            }
            let focus = focus.as_ref().and_then(glib::WeakRef::upgrade);
            if let Some(focus) = focus.filter(WidgetExt::is_drawable) {
                focus.grab_focus();
            } else if let Some(window) = window.upgrade() {
                window.folder_pane().input_widget().grab_focus();
            }
        });
        // Waiting for the sync client, the window shows once it answered,
        // or after a moment (`super::share_client`).
        if !waits {
            menu.popup();
            announce_client_state(&menu, &facts);
        }
    }

    /// Opens the share window `menu` from `area` of the folder pane without
    /// leaving the window, as GTK keeps a menu on the monitor only: its
    /// left edge at the area's, else its right edge at the area's right,
    /// as at the Details pane's Share, else against the window's right
    /// edge; below the area, or above it where only that has the room,
    /// also for the rows a sync client's answer is still to bring, so the
    /// open window does not change sides under the pointer.
    fn keep_in_window(&self, menu: &MenuPopover, area: &gdk::Rectangle, placing: Placing) {
        // Where a right-click menu was, the menu's own height decides
        // (`menu_popover/height.rs`).
        let at_a_point = area.width() <= 1;
        menu.set_offset(0, ANCHOR_GAP);
        // The menu without the shadow around it.
        let (Some(frame), Some(room)) = (
            menu.first_child(),
            self.child()
                .and_then(|content| content.compute_bounds(self.folder_pane())),
        ) else {
            return;
        };
        #[expect(clippy::cast_possible_truncation, reason = "window coordinates are small")]
        let [left, top, right, bottom] = [
            room.x(),
            room.y(),
            room.x() + room.width(),
            room.y() + room.height(),
        ]
        .map(|edge| edge.round() as i32);
        let width = frame.measure(gtk::Orientation::Horizontal, -1).1;
        let height = frame.measure(gtk::Orientation::Vertical, width).1;
        let start = [area.x(), area.x() + area.width() - width]
            .into_iter()
            .find(|start| *start >= left && start + width <= right)
            .unwrap_or_else(|| (right - width).max(left));
        menu.set_offset(start - area.x(), ANCHOR_GAP);
        if at_a_point {
            return;
        }
        if placing == Placing::Opening {
            // The client's answer may bring as many more rows.
            let to_come = if menu.items().iter().any(is_client_row) {
                let row = menu
                    .row_at(0)
                    .map_or(0, |row| row.measure(gtk::Orientation::Vertical, -1).1);
                row * i32::try_from(CLIENT_SHARE_COMMANDS.len()).unwrap_or(0)
            } else {
                0
            };
            let below = bottom - (area.y() + area.height() + ANCHOR_GAP);
            let above = area.y() - ANCHOR_GAP - top;
            let side = [height + to_come, height].into_iter().find_map(|height| {
                if height <= below {
                    Some(gtk::PositionType::Bottom)
                } else {
                    (height <= above).then_some(gtk::PositionType::Top)
                }
            });
            menu.set_position(side.unwrap_or(gtk::PositionType::Bottom));
        }
        if menu.position() == gtk::PositionType::Top {
            menu.set_offset(start - area.x(), -ANCHOR_GAP);
        }
    }

    /// Whether the share window opens from `anchor` right under the
    /// shared file's own name and icon, the Details pane's Share, so its
    /// heading would repeat them and is left out (the owner's decision,
    /// 2026-12-20, in every mode, Pure Windows mode too).
    fn names_the_file(&self, anchor: &ShareAnchor) -> bool {
        anchor
            .widget
            .upgrade()
            .is_some_and(|widget| widget.is_ancestor(self.details_pane()))
    }

    /// The share window of the folder pane shown, for tests: open or not.
    #[cfg(test)]
    pub(super) fn share_window(&self) -> Option<MenuPopover> {
        super::widget_tree::children(self.folder_pane())
            .filter_map(|child| child.downcast::<MenuPopover>().ok())
            .find(|menu| menu.widget_name() == SHARE_WINDOW)
    }
}

/// When a share window is placed for its rows ([`place_share_window`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Placing {
    /// Before it shows.
    Opening,
    /// While it shows, as its rows changed: it stays on its side of the
    /// button, or where it is over the file list.
    Open,
}

/// Places `menu`, a share window, for the rows it has now; again once a
/// sync client's answer changed them: over the middle of the pane it
/// hangs from (centred), or by the button it opened from. An open one over
/// the pane keeps its top, so the rows above the new ones stay, but moves
/// up as far as the new ones need.
pub(super) fn place_share_window(menu: &MenuPopover, placing: Placing) {
    let Some(pane) = menu.parent() else {
        return;
    };
    // Placed for its rows before it opens, when a hidden menu has not
    // built them yet, nor cut its heading's name to their width.
    menu.build_stale_rows();
    if menu.halign() != gtk::Align::Center {
        let window = pane.root().and_downcast::<BrowserWindow>();
        if let (Some(window), (true, area)) = (window, menu.pointing_to()) {
            window.keep_in_window(menu, &area, placing);
        }
        return;
    }
    // The popover measures nothing until it shows; its content does, at
    // the width it will have, as a name's lines depend on it.
    let height = menu.child().map_or(0, |content| {
        content
            .measure(gtk::Orientation::Vertical, menu.content_width())
            .1
    });
    let top = match placing {
        Placing::Opening => (pane.height() - height) / 2,
        Placing::Open => menu
            .pointing_to()
            .1
            .y()
            .min(pane.height() - CENTRED_MARGIN - height),
    }
    .max(CENTRED_MARGIN);
    menu.set_position(gtk::PositionType::Bottom);
    menu.set_offset(0, 0);
    menu.set_pointing_to(Some(&gdk::Rectangle::new(0, top, pane.width().max(1), 1)));
}

/// The area of `pane` that `anchor` covers, a whole button with its
/// padding and border, `None` when its widget is gone or not shown, as
/// Share in a compact window's "…" menu.
fn anchor_area(anchor: &ShareAnchor, pane: &gtk::Widget) -> Option<gdk::Rectangle> {
    let widget = anchor.widget.upgrade().filter(WidgetExt::is_drawable)?;
    #[expect(clippy::cast_precision_loss, reason = "widget coordinates are small")]
    let area = match anchor.area {
        Some(area) => {
            let corner =
                widget.compute_point(pane, &gtk::graphene::Point::new(area.x() as f32, area.y() as f32))?;
            gtk::graphene::Rect::new(corner.x(), corner.y(), area.width() as f32, area.height() as f32)
        }
        None => widget.compute_bounds(pane)?,
    };
    #[expect(clippy::cast_possible_truncation, reason = "widget coordinates are small")]
    let [x, y, width, height] =
        [area.x(), area.y(), area.width(), area.height()].map(|measure| measure.round() as i32);
    Some(gdk::Rectangle::new(x, y, width.max(1), height.max(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phone(name: &str) -> SendToPhone {
        SendToPhone {
            label: name.to_owned(),
            target: format!("kdeconnect:/modules/kdeconnect/devices/{}", name.len()),
        }
    }

    /// The labels of `entries`, a divider as "-", a section's heading in
    /// brackets before its first row.
    fn labels(entries: &[MenuEntry]) -> Vec<String> {
        let mut labels = Vec::new();
        for entry in entries {
            match entry {
                MenuEntry::Item(item) => {
                    if let Some(section) = &item.section {
                        labels.push(format!("[{section}]"));
                    }
                    labels.push(item.label.clone());
                }
                MenuEntry::Divider => labels.push("-".to_owned()),
            }
        }
        labels
    }

    /// Devices lists the phones, then Bluetooth device…; Apps lists
    /// Email; Copy as path ends it with the app's own commands.
    ///
    /// parity: CMD-037
    #[test]
    fn the_share_window_lists_devices_then_apps() {
        let facts = ShareFacts {
            targets: share_targets(true, true, &[phone("Test phone")]),
            files: 1,
            can_email: true,
            own_commands: true,
            client: None,
        };
        assert_eq!(
            labels(&share_window_entries(&facts)),
            [
                "[Devices]",
                "Test phone",
                "Bluetooth device…",
                "[Apps]",
                "Email",
                "-",
                "Copy as path"
            ]
        );
    }

    /// A section with nothing in it is left out; without the app's own
    /// commands, as Pure Windows mode sets them, there is no Copy as path,
    /// which Windows' share window lacks, but the phones stay, as Windows
    /// lists a phone linked with Phone Link.
    ///
    /// parity: CMD-037, CMD-041
    #[test]
    fn empty_sections_and_the_apps_own_row_are_left_out() {
        let email_only = ShareFacts {
            targets: share_targets(false, true, &[]),
            files: 2,
            can_email: true,
            own_commands: false,
            client: None,
        };
        assert_eq!(labels(&share_window_entries(&email_only)), ["[Apps]", "Email"]);
        let windows = ShareFacts {
            targets: share_targets(false, true, &[phone("Test phone")]),
            files: 1,
            can_email: true,
            own_commands: false,
            client: None,
        };
        assert_eq!(
            labels(&share_window_entries(&windows)),
            ["[Devices]", "Test phone", "[Apps]", "Email"]
        );
    }

    /// Each row runs the way it names; Email is grayed with the reason for
    /// more files than one email takes, and the others stay.
    ///
    /// parity: CMD-037
    #[test]
    fn rows_run_their_way_and_email_says_when_it_takes_too_many() {
        let test_phone = phone("Test phone");
        let facts = ShareFacts {
            targets: share_targets(true, true, std::slice::from_ref(&test_phone)),
            files: MAX_ATTACHMENTS + 1,
            can_email: true,
            own_commands: false,
            client: None,
        };
        let items: Vec<MenuItem> = share_window_entries(&facts)
            .into_iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item(item) => Some(item),
                MenuEntry::Divider => None,
            })
            .collect();
        let actions: Vec<(super::super::menu_popover::MenuAction, Option<String>)> = items
            .iter()
            .map(|item| {
                (
                    item.action,
                    item.target.as_ref().and_then(glib::Variant::get::<String>),
                )
            })
            .collect();
        assert_eq!(
            actions,
            [
                (WindowAction::SendToPhone.into(), Some(test_phone.target.clone())),
                (WindowAction::SendToBluetooth.into(), None),
                (WindowAction::ShareByEmail.into(), None),
            ]
        );
        let email = items.last().expect("Email");
        assert_eq!(
            email.availability,
            super::super::menu_popover::ItemAvailability::Disabled
        );
        assert_eq!(
            email.disabled_reason.as_deref(),
            Some("One email takes up to 16 files.")
        );
        assert!(items[..2]
            .iter()
            .all(|item| item.availability != super::super::menu_popover::ItemAvailability::Disabled));
    }

    /// "Share with" is built from the share window's list of ways, each
    /// under Windows' name for it in the menu.
    ///
    /// parity: CMD-037, CMD-038
    #[test]
    fn share_with_names_the_same_ways_as_windows_menu_does() {
        let targets = share_targets(true, true, &[phone("Test phone")]);
        let labels: Vec<String> = targets.iter().map(|target| target.menu_item().label).collect();
        assert_eq!(labels, ["Bluetooth device", "Mail recipient", "Test phone"]);
        assert_eq!(
            share_targets(false, false, &[]),
            Vec::<ShareTarget>::new(),
            "nothing where the computer has no way"
        );
    }

    fn offered(command: &str, enabled: bool, text: &str) -> OfferedItem {
        OfferedItem {
            command: command.into(),
            enabled,
            text: text.into(),
        }
    }

    /// The sync client's section, headed with its name after Apps, lists
    /// only its share options, in its order and with its texts, grayed
    /// where it grays them; each names the menu and the item's own index.
    /// For several files every row is grayed with the reason; while the
    /// client has not answered a grayed row that says so stands for them;
    /// a client that offers nothing to share has no section.
    ///
    /// parity: CMD-037, DEV-018
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "the section in each of its states, one after another: offered, for several files, waiting, heard and offering nothing"
    )]
    fn the_sync_clients_section_lists_its_share_options() {
        let items = vec![
            offered("LOCKED_FILE_OWNER", false, "Locked by Demo"),
            offered("SHARE", true, "Share options"),
            offered("OPEN_PRIVATE_LINK", true, "Open in browser"),
            offered("COPY_PRIVATE_LINK", true, "Copy internal link"),
            offered("EMAIL_PRIVATE_LINK", false, "Send private link by email"),
            offered("MAKE_ONLINE_ONLY", true, "Free up local space"),
        ];
        let client = |offer| ClientShare {
            title: "ExampleCloud".to_owned(),
            offer,
        };
        let facts = |files, offer| ShareFacts {
            targets: share_targets(false, true, &[]),
            files,
            can_email: true,
            own_commands: true,
            client: Some(client(offer)),
        };
        let offer = ClientOffer::Offered {
            number: 7,
            items: items.clone(),
        };
        let one = share_window_entries(&facts(1, offer.clone()));
        assert_eq!(
            labels(&one),
            [
                "[Apps]",
                "Email",
                "[ExampleCloud]",
                "Share options",
                "Copy internal link",
                "Send private link by email",
                "-",
                "Copy as path"
            ]
        );
        let rows = client_share_items(&client(offer.clone()), 1);
        let targets: Vec<Option<String>> = rows
            .iter()
            .map(|item| item.target.as_ref().and_then(glib::Variant::get::<String>))
            .collect();
        assert_eq!(
            targets,
            [
                Some("7:1".to_owned()),
                Some("7:3".to_owned()),
                Some("7:4".to_owned())
            ]
        );
        assert!(rows
            .iter()
            .all(|item| item.action == WindowAction::ShareThroughClient.into()));
        let disabled = super::super::menu_popover::ItemAvailability::Disabled;
        let grayed: Vec<bool> = rows.iter().map(|item| item.availability == disabled).collect();
        assert_eq!(grayed, [false, false, true]);
        assert_eq!(
            rows[2].disabled_reason.as_deref(),
            Some("Not offered for this item.")
        );
        assert_ne!(
            rows[1].glyph.name(),
            Icon::CopyAsPath.name(),
            "Copy internal link is not drawn as Copy as path"
        );

        let several = client_share_items(&client(offer.clone()), 2);
        assert_eq!(several.len(), 3);
        for item in &several {
            assert_eq!(item.availability, disabled);
            assert_eq!(
                item.disabled_reason.as_deref(),
                Some("Select only one item for this command.")
            );
        }

        let waiting = client_share_items(&client(ClientOffer::Waiting), 1);
        assert_eq!(
            waiting.iter().map(|item| item.label.as_str()).collect::<Vec<_>>(),
            ["Waiting for an answer…"]
        );
        assert_eq!(waiting[0].availability, disabled);

        // What screen readers hear of each.
        let said = |offer, files| client_announcement(&client(offer), files);
        assert_eq!(
            said(ClientOffer::Waiting, 1),
            "ExampleCloud: Waiting for an answer…"
        );
        assert_eq!(
            said(ClientOffer::Grayed(Grayed::NoAnswer), 1),
            "ExampleCloud: Did not answer"
        );
        assert_eq!(
            said(offer.clone(), 1),
            "ExampleCloud: Share options, Copy internal link"
        );

        let nothing = facts(
            1,
            ClientOffer::Offered {
                number: 8,
                items: items[5..].to_vec(),
            },
        );
        assert_eq!(
            labels(&share_window_entries(&nothing)),
            ["[Apps]", "Email", "-", "Copy as path"]
        );
    }
}
