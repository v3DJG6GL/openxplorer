// SPDX-License-Identifier: AGPL-3.0-only
//! Quick preview: Space in the file list shows the item with keyboard
//! focus in a card over the window, as Quick Look and Dolphin's and Files'
//! previewers do. Windows 11 File Explorer has none; the owner keeps it
//! on in Pure Windows mode (`native/docs/ui-spec.md` §1.2, rule 2), and
//! Settings > Files & folders > "Press Space to quick-preview files"
//! turns it off, leaving Space selecting the item.
//!
//! It is also the Preview and Details panes' enlarged preview (#40): the
//! Expand button on the pane's preview opens it on the item the pane shows
//! ([`BrowserWindow::open_quick_preview_of`]), as Settings' "Show an
//! enlarge button on previews in the panes" allows (off in Pure Windows
//! mode). A recording the pane plays goes on playing in it, the same
//! playback shown larger, and a picture the pane shows shows at once while
//! its larger picture is decoded.
//!
//! The item menus and the command bar's "…" menu also offer it, as Quick
//! preview, for one selected item (the window action `quick-preview`),
//! with "Space" beside it while Space opens it. Windows has no such
//! command, so Settings' "Show Quick preview in menus" takes it out of
//! the menus, as Pure Windows mode does; Space keeps working.
//!
//! Space opens it only when no type-to-select prefix is active: with one,
//! Space is part of the typed name (SEL-035). Ctrl+Space still toggles the
//! selection and Shift+Space still selects. While it is open:
//!
//! * Esc, Ctrl+W and Close close it; Space too, or with Settings' "Space
//!   in the enlarged preview" it plays and pauses a recording. A click on
//!   the dimmed window around the card closes it when both its press and
//!   its release are there and the pointer did not move. With "Open
//!   with" or the volume open, Esc closes that popup alone.
//! * ← and → show the item before or after, selecting it in the list as
//!   the list's own arrows do; with several items selected they go through
//!   those alone and keep the selection. Alt+← and Alt+→ always step, also
//!   from a focused control. ↑ and ↓ never step: they zoom a picture in
//!   and out, go 10 seconds on and back in a recording, and scroll what
//!   scrolls. Shift with the arrows pans a picture zoomed past Fit.
//! * Enter opens the item and closes it. F or F11 fills the window, I
//!   shows the Details strip, K or the Play/Pause key plays and pauses, M
//!   mutes, Shift+← and Shift+→ seek 5 seconds and J and L 10 (#43).
//! * Ctrl+0 fits what shows: a picture (a small one enlarged to the room),
//!   a video, or a document's pages, whose fit it turns between Fit width
//!   and Fit page once fitted; Ctrl+1 shows a picture or a video at its
//!   own size, a text at its own. The wheel over a picture zooms it at
//!   the pointer; over what scrolls it scrolls. Page Up and Page Down go
//!   a page, or two side by side, through a document's pages. In the
//!   window Ctrl+1 is the first tab, as Windows has it.
//!
//! The card ("Peek sheet"): a header with the item's icon, name and type,
//! Open, Open with, "Show only files with a preview" (with several files),
//! Details, Fill window and Close; the body, with the Details strip at its
//! right; the controls of the kind of file shown with ▭ ‹ "n of m" ›
//! ([`PreviewControls`]); and the filmstrip of the items ← and → go
//! through ([`filmstrip`], #42). Ctrl+B shows or hides the filmstrip,
//! Ctrl+Home and Ctrl+End go to the first and the last item. In Fill
//! window the header, the controls and the filmstrip float over the
//! preview and fade when not wanted ([`fill`]).
//!
//! What it shows is [`kind::kind_of`]'s choice, made from the name and
//! type alone, and nothing is read on the main thread. The Preview pane's
//! own pages show text, rich text, PDFs and office documents: a
//! [`DetailsPane`] in Preview mode, whose reading and limits this module
//! only calls. A picture is decoded within the app's limits for pictures
//! ([`crate::picture_guard`]), or, for a type the app cannot read (HEIC,
//! AVIF or a camera's raw file without a gdk-pixbuf loader), taken from the
//! desktop's thumbnailer ([`crate::thumbnails`]) as the folder views'
//! preview settings allow. A recording plays in a player process of its
//! own ([`crate::media_player`]). Code ([`code`]), tables ([`table`]),
//! fonts ([`font`]) and archives ([`archive`]) have readers here. A file
//! on a network share, a phone or a camera is not read while Settings'
//! network previews are off, as thumbnails and the Preview pane decide
//! (VIEW-058).

mod code;
mod fill;
mod filmstrip;
mod font;
mod header_fold;
mod kind;
mod layer;
pub(super) mod markdown;
mod preload;
mod table;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib};
use ox_core::i18n::gettext;
use ox_core::location::{is_smb_location, parent_location};
use ox_core::settings::EnlargedPreviewSpace;

use crate::folder_view::item::FileItem;
use crate::icons::{self, Art, ArtImage, Icon};
use crate::media_details::{self, MediaKind, ReaderProcess};
use crate::picture_guard::{self, Limits};

use super::archive_list::{read_archive, ArchiveList, ReadArchive, Unlisted};
use super::audio_card::AudioCard;
use super::cut_name::CutName;
use super::details_pane::{self, DetailsPane, FolderLine, PaneFacts, PaneMode, TextKey};
use super::details_pane::{DIMENSIONS, FRAME_SIZE, LENGTH, PAGES, SIZE};
use super::folder_pane::{FolderView, PanePage};
use super::location_view::{folder_names, DriveCrumb};
use super::menu_popover::{MenuEntry, NamedKey};
use super::preview_controls::{clock_text, rule, set_tip, PageMove, PreviewControls, Tools};
use super::preview_loading::{self, Hold, LoadingView, NextHold};
use super::preview_zoom::{self, Zoom, ZoomPaintable};
use super::session::TabId;
use super::window_action::WindowAction;
use super::{BrowserWindow, ButtonStyle};

use kind::has_preview;
pub(super) use kind::Kind;
pub(super) use layer::{reduces_motion, QuickPreviewLayer};

/// How long an item must stay shown before it is read while steps follow
/// one another within it, so stepping through a folder reads only the item
/// it stops on ([`wait_before_reading`]).
pub(super) const SETTLE: Duration = Duration::from_millis(90);

/// How long the item a step shows waits before it is read, the step's
/// time noted in `last_step`: nothing after a pause of [`SETTLE`], so a
/// single step reads at once; [`SETTLE`] while steps follow one another,
/// or while what shows it, not `laid_out` yet, has no size to read it at.
/// The panes and Quick preview each keep their own steps.
pub(super) fn wait_before_reading(
    last_step: &std::cell::Cell<Option<std::time::Instant>>,
    laid_out: bool,
) -> Duration {
    let now = std::time::Instant::now();
    let following = last_step
        .replace(Some(now))
        .is_some_and(|before| now.duration_since(before) < SETTLE);
    if following || !laid_out {
        SETTLE
    } else {
        Duration::ZERO
    }
}

#[cfg(test)]
thread_local! {
    /// How much longer than [`SETTLE`] tests have an item wait to be read,
    /// to see what shows meanwhile.
    pub(super) static READ_LATER: std::cell::Cell<Duration> = const { std::cell::Cell::new(Duration::ZERO) };
}

/// The icon in the header.
const HEADER_ICON: i32 = 32;

/// The large icon of an item without a preview.
const LARGE_ICON: i32 = 96;

/// The header's buttons' glyphs.
const GLYPH: i32 = 20;

/// The glyph in a narrow card's Open with, beside its small chevron.
const SMALL_GLYPH: i32 = 16;

/// Between the file's name and "n of m" beside it.
const NAME_SPACING: i32 = 8;

/// The least size of the header's icon buttons, a pointer's target.
const TARGET: i32 = 40;

/// The edge the thumbnailer's picture is asked at, in device pixels:
/// freedesktop's largest thumbnail size.
const THUMBNAIL_EDGE: i32 = 1024;

/// The longest side a zoomed picture is decoded again at, in device
/// pixels (VIEW-078); the limits for pictures shown hold too.
const MOST_SHARPENED: i32 = 8192;

/// The room around the contents, in logical pixels.
const MARGIN: i32 = 12;

/// The room around a text and pages in the card, and between two pages.
const PAGE_MARGIN: i32 = 24;
const PAGE_GAP: i32 = 16;

/// The header's and the controls' heights, as laid out, for the room a
/// player is asked to fill before the card is laid out.
const HEADER_HEIGHT: i32 = 64;
const CONTROLS_HEIGHT: i32 = 49;

/// A card shorter than this drops its header's second line (§4).
const SHORT_CARD: i32 = 440;

/// The floating controls' least and most width in Fill window (§3.1),
/// which their controls are dropped for.
const FLOATING_MOST: i32 = 720;

/// The Details strip's width.
const STRIP_WIDTH: i32 = 280;

/// The narrowest card that has the Details strip beside the preview; in a
/// narrower one, and in Fill window, it lies over the preview's right.
const STRIP_BESIDE: i32 = 760;

/// How far Shift+← and Shift+→ seek, in microseconds.
const SEEK_STEP: i64 = 5_000_000;

/// The pages of the body.
const PANE: &str = "pane";
const ROOM: &str = "room";

/// Whether `key` moves a slider: the arrows, Home, End and the pages.
fn moves_slider(key: gdk::Key) -> bool {
    matches!(
        key,
        gdk::Key::Left
            | gdk::Key::Right
            | gdk::Key::Up
            | gdk::Key::Down
            | gdk::Key::KP_Left
            | gdk::Key::KP_Right
            | gdk::Key::KP_Up
            | gdk::Key::KP_Down
            | gdk::Key::Page_Up
            | gdk::Key::Page_Down
            | gdk::Key::Home
            | gdk::Key::End
            | gdk::Key::KP_Page_Up
            | gdk::Key::KP_Page_Down
            | gdk::Key::KP_Home
            | gdk::Key::KP_End
    )
}

/// The content's class while Tab brought the keyboard to it: its border
/// shows then alone (resources/skin/quick-preview.css).
const TABBED: &str = "tabbed";

/// An archive's list a step left ([`QuickPreview::leave_archive`]).
#[derive(Debug)]
struct LeftArchive {
    /// The archive's item.
    uri: String,
    list: ArchiveList,
    /// The item the step went to: the list is there for the step straight
    /// back from it.
    left_for: String,
}

/// How a step to another item begins ([`QuickPreview::step_to`]).
#[derive(Debug, Clone, Copy)]
enum Step {
    /// Back within the hold to the item whose content still shows: it
    /// stays as it is.
    Back,
    /// To another item, whose loading view waits until then, if at all.
    To(Option<std::time::Instant>),
}

/// What the body's room shows, for tests and the accessible description.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shows {
    /// The item's large icon and, for a file, "No preview available."
    Icon,
    /// A picture.
    Picture,
    /// A player.
    Player,
    /// Coloured code.
    Code,
    /// A table.
    Table,
    /// A font's specimen.
    Font,
    /// An archive's members.
    Archive,
    /// The Preview pane's own page.
    Pane,
    /// A file kept online only: its icon, "Available when online" and
    /// "Download and preview" (DEV-016).
    OnlineOnly,
    /// The next file's thumbnail or icon while it loads (#77).
    Loading,
}

/// What is told that the item shown changed: the controls' "n of m", and
/// the filmstrip (#42).
type CurrentChanged = Rc<dyn Fn(&BrowserWindow)>;

/// The quick preview of a window: its layer, card and what it shows.
pub(super) struct QuickPreview {
    layer: QuickPreviewLayer,
    art: ArtImage,
    title: CutName,
    subtitle: gtk::Label,
    /// "n of m" beside the name, in Fill window.
    place_label: gtk::Label,
    open: gtk::Button,
    open_with: gtk::MenuButton,
    /// "Show only files with a preview" and "Show filmstrip" (#42), and
    /// whether one is being set to its setting, not by the user.
    only_previewable: gtk::ToggleButton,
    strip_toggle: gtk::ToggleButton,
    syncing_toggles: Cell<bool>,
    details: gtk::ToggleButton,
    fill: gtk::ToggleButton,
    close: gtk::Button,
    /// What the header gives up in a narrow card.
    header_fold: header_fold::HeaderFold,
    /// The header, which floats over the preview in Fill window.
    header: gtk::Box,
    /// The body and the Details strip.
    middle: gtk::Box,
    body: gtk::Stack,
    pane: DetailsPane,
    room: gtk::Box,
    /// The zoom of the room's picture and code (VIEW-078); the pane has
    /// its own.
    zoom: Zoom,
    /// The room's loading view (#77), and how long the content of the file
    /// before stays.
    loading: LoadingView,
    hold: Hold,
    /// The Details strip at the body's right, and its rows.
    strip: gtk::Revealer,
    strip_pane: DetailsPane,
    /// The body and the Details strip, over which the controls float in
    /// Fill window.
    stage: gtk::Overlay,
    controls: PreviewControls,
    /// The items ← and → go through, under the controls (#42).
    filmstrip: filmstrip::Filmstrip,
    /// The card's height and the layer's, as last laid out.
    heights: Cell<(i32, i32)>,
    /// Fill window's floating bars and their pins.
    chrome: fill::Chrome,
    /// How much of a video has played, along the bottom of Fill window
    /// while its controls are away.
    progress: gtk::Box,
    /// Reads what a recording says of itself; stopped with the item.
    reader: ReaderProcess,
    state: RefCell<State>,
    /// When the last step came ([`wait_before_reading`]).
    last_step: std::cell::Cell<Option<std::time::Instant>>,
    /// The first pages of the files next to the one shown, drawn while
    /// the card rests (#78).
    preload: preload::Preloader,
    /// The archives' lists left for the file shown, which the step
    /// straight back shows again, folder and all (#93). Kept apart from
    /// the pages kept for #78: an archive is never read ahead.
    left_archives: RefCell<Vec<LeftArchive>>,
    current_changed: RefCell<Vec<CurrentChanged>>,
    /// The file a link of a Markdown file showed last
    /// (`markdown/switch.rs`).
    linked: RefCell<Option<String>>,
    /// Enter followed a link and is still down (`markdown/switch.rs`).
    enter_followed: Rc<Cell<bool>>,
}

impl std::fmt::Debug for QuickPreview {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("QuickPreview")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// What the quick preview shows now.
#[derive(Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent fact about the item shown, not a state"
)]
struct State {
    /// The item's display position in the list, as last found.
    position: Option<u32>,
    /// The item.
    item: Option<FileItem>,
    /// The tab and folder it was opened in: going elsewhere closes it.
    place: Option<(Option<TabId>, Option<String>)>,
    /// What it shows.
    kind: Option<Kind>,
    /// What the room shows.
    shows: Option<Shows>,
    /// The pane shows a plain text, whose caption counts its lines.
    plain_text: bool,
    /// The header's second line: the type and size, then the length and
    /// what else a read adds.
    subtitle: String,
    file_line: String,
    length: String,
    detail: String,
    /// The song shown over the controls, if it is one.
    song: Option<AudioCard>,
    /// What the header says of the file that its Details name too.
    facts: Vec<(&'static str, String)>,
    /// Counts the items shown, so a read for an earlier one is dropped.
    generation: u64,
    /// Cancels the read of the item shown.
    cancellable: Option<gio::Cancellable>,
    /// The wait before the item is read.
    timer: Option<glib::SourceId>,
    /// The player of the recording shown, in its own process.
    player: Option<crate::media_player::PlayerStream>,
    /// The picture shown, which a zoom decodes again larger.
    picture_source: Option<PictureSource>,
    /// The larger decode under way, and the longest side it asks for.
    sharpening: Option<(gio::Cancellable, i32)>,
    /// Counts the larger decodes asked for, so only the last one asked
    /// is drawn.
    sharpen_sequence: u64,
    /// The player is the pane's, shown larger: it is never ended here.
    borrowed: bool,
    /// The card played the pane's player, which was paused: it pauses
    /// again when the card lets go of it.
    started_paused: bool,
    /// The card's handlers of the player's signals, let go with it.
    player_handlers: Vec<glib::SignalHandlerId>,
    /// It was opened on one of several selected items, which ← and → go
    /// through ([`filmstrip::Scope`]); else the whole list.
    in_selection: bool,
    /// Where among the items ← and → go through the item shown is, or
    /// was, as last found.
    step_index: usize,
    /// The item shown was found among them since it showed.
    placed: bool,
    /// What opened it, which has the keyboard again once it closes,
    /// unless the user stepped to another item.
    invoker: Option<glib::WeakRef<gtk::Widget>>,
    /// The user stepped to another item since it opened.
    stepped: bool,
    /// Whether text and code wrap their lines, once the user chose; saved.
    wrap: Option<bool>,
    /// The toggle is being set to the item's state, not by the user.
    syncing_wrap: bool,
    /// The last thing read to screen readers, for tests.
    announced: String,
    /// The file shown is loading (#77): its loading view shows, or will,
    /// in the room or the pane, with the bar of `pending_tools`.
    loading: bool,
    pending_tools: Option<Tools>,
    /// The item whose content the body shows, in the room or the pane,
    /// and what shows it: what a step back to it within the hold keeps
    /// ([`QuickPreview::step_to`]). Its loading view is no content.
    content: Option<(String, Shows)>,
    /// The pane's page is a document's, which has no sheet of words.
    pane_pages: bool,
    /// The list's selection model watched while the card is open, so
    /// "n of m" follows files added and removed, and the handler.
    place_watch: Option<(gtk::MultiSelection, glib::SignalHandlerId)>,
    /// The wait before "n of m" is said again after the list changed.
    place_refresh: Option<glib::SourceId>,
    /// The private copy the ZIP member shown is read from, kept while it
    /// shows ([`MemberCopy`]).
    member_copy: Option<MemberCopy>,
}

/// A private read-only copy of a ZIP's member that Quick preview reads it
/// from ([`BrowserWindow::read_quick_member`]), removed with its folder
/// once the card shows another item or closes, or the window goes: the
/// card is its only reader, and a player that has it open plays on
/// (ARC-026). The copies are in the runtime folder, which lives in memory.
#[derive(Debug)]
struct MemberCopy {
    /// The address of the member it is a copy of.
    member_uri: String,
    /// The copy.
    copy: ox_core::archive::PreviewCopy,
}

impl Drop for MemberCopy {
    fn drop(&mut self) {
        ox_core::archive::remove_preview_copy(&self.copy.path);
    }
}

/// The picture Quick preview shows, as a zoom decodes it again.
#[derive(Debug, Clone)]
struct PictureSource {
    /// Its path, as it was found readable.
    path: PathBuf,
    /// Network previews were off: no path on a network file system.
    local_only: bool,
    /// The longest side it was first decoded at, unzoomed, in device
    /// pixels.
    fitted: i32,
    /// The longest side the picture drawn was decoded at.
    drawn: i32,
}

impl State {
    /// Forgets the picture shown and stops decoding it again.
    fn forget_picture(&mut self) {
        self.picture_source = None;
        if let Some((cancellable, _)) = self.sharpening.take() {
            cancellable.cancel();
        }
    }
}

/// The plain file at `path`, opened for reading: a link is followed, but
/// a pipe or a device is never opened, nor waited on when one is swapped
/// in after that check (the open does not block), and it is refused by
/// the opened descriptor's own type, as the Preview pane opens a file.
/// Blocks.
fn open_plain_file(path: &Path) -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
        .open(path)
        .ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

/// Colours the code in `buffer` by `runs`, those of one look with one tag;
/// the tags.
fn tag_code(buffer: &gtk::TextBuffer, runs: &[code::Run]) -> Vec<gtk::TextTag> {
    let mut tags: Vec<(code::Run, gtk::TextTag)> = Vec::new();
    // From the last to the first: GTK finds a place in a line slower with
    // every run before it.
    for run in runs.iter().rev() {
        let same_look = |known: &code::Run| {
            known.colour == run.colour && known.bold == run.bold && known.italic == run.italic
        };
        let tag = if let Some((_, tag)) = tags.iter().find(|(known, _)| same_look(known)) {
            tag.clone()
        } else {
            let tag = gtk::TextTag::builder()
                .foreground(format!(
                    "#{:02x}{:02x}{:02x}",
                    run.colour.0, run.colour.1, run.colour.2
                ))
                .build();
            if run.bold {
                tag.set_weight(700);
            }
            if run.italic {
                tag.set_style(gtk::pango::Style::Italic);
            }
            buffer.tag_table().add(&tag);
            tags.push((*run, tag.clone()));
            tag
        };
        buffer.apply_tag(
            &tag,
            &buffer.iter_at_offset(run.start),
            &buffer.iter_at_offset(run.end),
        );
    }
    tags.into_iter().map(|(_, tag)| tag).collect()
}

/// Why a file is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Unread {
    /// A cloud client keeps it online only, so reading it would download
    /// it (DEV-016): it waits for "Download and preview".
    OnlineOnly,
    /// It has no path to read, or is on a network file system with
    /// network previews off.
    Refused,
}

/// The path the file at `uri` is read through, if it may be read: its
/// own, or for an SMB file a kernel mount's or `GVfs`'s FUSE export's; with
/// `local_only` (network previews off) only one on no network file system,
/// and never one a cloud client keeps online only, whatever its row said
/// of it, asked of the file system now.
pub(super) async fn readable_path(uri: String, local_only: bool) -> Result<PathBuf, Unread> {
    gio::spawn_blocking(move || {
        let path = ox_core::network::local_path(&uri)
            .filter(|path| !local_only || !crate::thumbnails::is_on_network_filesystem(path))
            .ok_or(Unread::Refused)?;
        if crate::online_only::is_online_only_path(&path) {
            return Err(Unread::OnlineOnly);
        }
        Ok(path)
    })
    .await
    .unwrap_or(Err(Unread::Refused))
}

/// A flat icon button of the header, with the tooltip `tip` and the
/// accessible name `name`.
fn header_button<B: IsA<gtk::Button>>(button: B, icon: Icon, name: &str, tip: &str) -> B {
    let plain = button.upcast_ref::<gtk::Button>();
    plain.set_child(Some(&icons::image(icon, GLYPH)));
    plain.set_valign(gtk::Align::Center);
    plain.set_tooltip_text(Some(tip));
    plain.set_size_request(TARGET, TARGET);
    plain.add_css_class("flat");
    plain.add_css_class("quick-preview-icon-button");
    // A click leaves the keyboard where it was, as on the controls' bar.
    plain.set_focus_on_click(false);
    plain.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

/// The card's header: the item's icon, name and details, Open, Open with,
/// a rule, then what is about Quick preview itself: with several files
/// "only files with a preview" and the filmstrip's toggle (owner,
/// 2026-12-21), Details, Fill window and Close.
struct Header {
    row: gtk::Box,
    art: ArtImage,
    title: CutName,
    subtitle: gtk::Label,
    place: gtk::Label,
    open: gtk::Button,
    open_with: gtk::MenuButton,
    only_previewable: gtk::ToggleButton,
    strip_toggle: gtk::ToggleButton,
    details: gtk::ToggleButton,
    fill: gtk::ToggleButton,
    close: gtk::Button,
    fold: header_fold::HeaderFold,
}

impl Header {
    /// Open with, its words, and the icon that takes their place in a
    /// narrow card.
    fn open_with() -> (gtk::MenuButton, gtk::Label, gtk::Image) {
        let open_with_label = gettext("Open with");
        let open_with_words = gtk::Label::new(Some(&open_with_label));
        let open_with_icon = icons::image(Icon::OpenWith, SMALL_GLYPH);
        open_with_icon.set_visible(false);
        let open_with_content = super::drop_down_content(&open_with_words);
        open_with_content.prepend(&open_with_icon);
        let open_with = gtk::MenuButton::builder()
            .child(&open_with_content)
            .valign(gtk::Align::Center)
            .css_classes([ButtonStyle::Bordered.css_class()])
            .build();
        crate::accessible_names::describe_menu_button(&open_with, Some(&open_with_label));
        (open_with, open_with_words, open_with_icon)
    }

    fn new() -> Self {
        let header = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(8)
            .css_classes(["quick-preview-header"])
            .build();
        let art = ArtImage::new(Art::Folder, HEADER_ICON);
        let words = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .valign(gtk::Align::Center)
            .hexpand(true)
            .margin_start(4)
            .build();
        let title = CutName::new("quick-preview-title");
        let subtitle = gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["quick-preview-subtitle"])
            .build();
        let place = gtk::Label::builder()
            .visible(false)
            .css_classes(["quick-preview-place"])
            .build();
        let line = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(NAME_SPACING)
            .build();
        line.append(&title);
        line.append(&place);
        words.append(&line);
        words.append(&subtitle);
        let open = gtk::Button::builder()
            .label(gettext("Open"))
            .valign(gtk::Align::Center)
            .css_classes([ButtonStyle::Bordered.css_class()])
            .build();
        let (open_with, open_with_words, open_with_icon) = Self::open_with();
        // With several files, the filter of those with a preview (#42).
        let only_previewable = header_button(
            gtk::ToggleButton::new(),
            Icon::Filter,
            &gettext("Show only files with a preview"),
            &gettext("Show only files with a preview"),
        );
        only_previewable.set_visible(false);
        let strip_toggle = header_button(
            gtk::ToggleButton::new(),
            Icon::Filmstrip,
            &gettext("Show filmstrip"),
            &gettext("Show filmstrip (Ctrl+B)"),
        );
        strip_toggle.set_visible(false);
        let details = header_button(
            gtk::ToggleButton::new(),
            Icon::Info,
            &gettext("Details"),
            &gettext("Details (I)"),
        );
        let fill = header_button(
            gtk::ToggleButton::new(),
            Icon::FullScreenMaximize,
            &gettext("Fill window"),
            &gettext("Fill window (F)"),
        );
        let close = header_button(
            gtk::Button::new(),
            Icon::Dismiss,
            &gettext("Close"),
            &gettext("Close (Esc)"),
        );
        header.append(&art);
        header.append(&words);
        header.append(&open);
        header.append(&open_with);
        header.append(&rule());
        header.append(&only_previewable);
        header.append(&strip_toggle);
        header.append(&details);
        let fold = header_fold::HeaderFold::new(open_with_words, open_with_icon);
        header.append(&fold.more);
        header.append(&fill);
        header.append(&close);
        Self {
            row: header,
            art,
            title,
            subtitle,
            place,
            open,
            open_with,
            only_previewable,
            strip_toggle,
            details,
            fill,
            close,
            fold,
        }
    }
}

/// The card's body: the Preview pane's own page, for what it shows, and
/// the room the rest shows in, with its zoom.
fn card_body() -> (gtk::Stack, DetailsPane, gtk::Box, Zoom) {
    let body = gtk::Stack::builder()
        .hexpand(true)
        .vexpand(true)
        .hhomogeneous(false)
        .vhomogeneous(false)
        .transition_type(gtk::StackTransitionType::None)
        // The content takes the keyboard as the card opens, as Peek's
        // does, rather than a header button a second Space would press.
        .focusable(true)
        .css_classes(["quick-preview-body"])
        .build();
    body.update_property(&[gtk::accessible::Property::Label(&gettext("Preview"))]);
    let pane: DetailsPane = glib::Object::new();
    pane.set_mode(PaneMode::Preview);
    // The card's preview is a page, not the Details pane: a right-click
    // on it opens no pane options.
    pane.set_offers_options_menu(false);
    pane.set_hexpand(true);
    pane.set_vexpand(true);
    pane.set_visible(false);
    body.add_named(&pane, Some(PANE));
    let room = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .margin_start(MARGIN)
        .margin_end(MARGIN)
        .margin_top(MARGIN)
        .margin_bottom(MARGIN)
        .build();
    let zoom = Zoom::with_plain_wheel();
    zoom.attach(&room);
    let room_overlay = gtk::Overlay::builder().child(&room).build();
    zoom.add_badge(&room_overlay);
    body.add_named(&room_overlay, Some(ROOM));
    (body, pane, room, zoom)
}

/// The Details strip at the body's right, sliding in, with the Details
/// pane's own rows of the item: its revealer and its pane.
fn details_strip() -> (gtk::Revealer, DetailsPane) {
    // The Details strip: the Details pane's own rows of the item.
    let strip_pane: DetailsPane = glib::Object::new();
    strip_pane.set_offers_options_menu(false);
    strip_pane.set_full_preview(false);
    strip_pane.set_hides_media(true);
    strip_pane.set_rows_only(true);
    strip_pane.set_vexpand(true);
    let strip_room = gtk::Box::builder()
        .width_request(STRIP_WIDTH)
        .css_classes(["quick-preview-strip"])
        .build();
    strip_room.append(&strip_pane);
    let strip = gtk::Revealer::builder()
        .transition_type(gtk::RevealerTransitionType::SlideLeft)
        .transition_duration(STRIP_SLIDE)
        .child(&strip_room)
        .halign(gtk::Align::End)
        .css_classes(["quick-preview-details"])
        .reveal_child(false)
        .build();
    (strip, strip_pane)
}

impl QuickPreview {
    /// Has a press in the Details strip let go of the document's text
    /// selected before it: Ctrl+C copies a value selected there then.
    fn connect_details_values(&self) {
        let press = gtk::GestureClick::new();
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        let pane = self.pane.downgrade();
        press.connect_pressed(move |_, _, _, _| {
            if let Some(pane) = pane.upgrade() {
                pane.deselect_document();
            }
        });
        self.strip.add_controller(press);
    }

    /// The card and its layer over `overlay`'s content.
    fn new(overlay: &gtk::Overlay) -> Self {
        let card = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["quick-preview-card"])
            .focusable(true)
            .overflow(gtk::Overflow::Hidden)
            .build();
        let Header {
            row: header,
            art,
            title,
            subtitle,
            place: place_label,
            open,
            open_with,
            only_previewable,
            strip_toggle,
            details,
            fill,
            close,
            fold: header_fold,
        } = Header::new();
        card.append(&header);

        let middle = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .vexpand(true)
            .build();
        let (body, pane, room, zoom) = card_body();
        let loading = LoadingView::default();
        loading.set_busy_target(&body);
        middle.append(&body);

        let (strip, strip_pane) = details_strip();
        middle.append(&strip);
        let stage = gtk::Overlay::builder().child(&middle).vexpand(true).build();
        // What floats over the preview in Fill window clips to the card.
        stage.set_overflow(gtk::Overflow::Hidden);
        let progress = gtk::Box::builder()
            .can_target(false)
            .visible(false)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .css_classes(["quick-preview-progress"])
            .build();
        stage.add_overlay(&progress);
        card.append(&stage);

        let controls = PreviewControls::new();
        controls.follow_zoom(&zoom);
        controls.follow_zoom(pane.zoom());
        card.append(controls.widget());
        // Under the controls, last in the Tab order (§7).
        let filmstrip = filmstrip::Filmstrip::new();
        card.append(filmstrip.widget());
        let layer = QuickPreviewLayer::install_over(overlay, &card);
        Self {
            layer,
            art,
            title,
            subtitle,
            place_label,
            open,
            open_with,
            only_previewable,
            strip_toggle,
            syncing_toggles: Cell::new(false),
            details,
            fill,
            close,
            header_fold,
            header,
            middle,
            body,
            pane,
            room,
            zoom,
            loading,
            hold: Hold::default(),
            strip,
            strip_pane,
            stage,
            controls,
            filmstrip,
            heights: Cell::new((0, 0)),
            chrome: fill::Chrome::new(),
            progress,
            reader: ReaderProcess::default(),
            state: RefCell::default(),
            last_step: std::cell::Cell::default(),
            preload: preload::Preloader::default(),
            left_archives: RefCell::default(),
            current_changed: RefCell::default(),
            linked: RefCell::default(),
            enter_followed: Rc::default(),
        }
    }

    /// Puts `widget` alone in the room, and says what it shows: the
    /// loading view, or what the file loading shows in its place.
    pub(super) fn fill_room(&self, widget: &impl IsA<gtk::Widget>, shows: Shows) {
        if shows != Shows::Loading {
            self.content_shown(shows);
        }
        self.pane.set_visible(false);
        self.zoom.clear_target();
        self.state.borrow_mut().forget_picture();
        while let Some(child) = self.room.first_child() {
            self.room.remove(&child);
        }
        self.room.append(widget);
        self.body.set_visible_child_name(ROOM);
        self.state.borrow_mut().shows = Some(shows);
        // A picture sits on a viewer's canvas (§8).
        if let Some(room) = self.room.parent() {
            super::widget_tree::toggle_class(&room, "quick-preview-canvas", shows == Shows::Picture);
        }
        let is_video = widget.as_ref().has_css_class("quick-preview-video-room");
        let pictured = shows == Shows::Loading && self.loading.shows_thumbnail();
        self.has_words(shows != Shows::Picture && !is_video && !pictured);
        self.keep_room_under_bars();
    }

    /// Whether the body shows words, which get a sheet of their own over
    /// Fill window's smoke, or only a picture, a video or pages.
    fn has_words(&self, words: bool) {
        super::widget_tree::toggle_class(&self.body, "has-words", words);
    }

    /// Shows `art` large in the room, with `message` under it, if any;
    /// "No preview available." in the loading view's place once it shows.
    fn show_icon(&self, art: Art, message: Option<&str>) {
        if message.is_some() && self.loading.fail(false) {
            return;
        }
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(MARGIN)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .hexpand(true)
            .vexpand(true)
            .build();
        column.append(&ArtImage::new(art, LARGE_ICON));
        if let Some(message) = message {
            column.append(
                &gtk::Label::builder()
                    .label(gettext(message))
                    .wrap(true)
                    .justify(gtk::Justification::Center)
                    .css_classes(["quick-preview-note"])
                    .build(),
            );
        }
        self.fill_room(&column, Shows::Icon);
        self.controls.show_tools(Tools::None, None);
    }

    /// "No preview available." under an archive's icon `art`, and why, if
    /// known.
    fn say_no_list(&self, art: Art, reason: Option<String>) {
        match reason {
            Some(reason) => self.loading.fail_because(art, reason),
            None => self.show_icon(art, Some("No preview available.")),
        }
    }

    /// The body's size in logical pixels, less `margin` all around, once
    /// laid out; before that, as [`Self::planned_body_size`] has it.
    fn room_size(&self, margin: i32) -> (i32, i32) {
        let laid_out = (self.body.width(), self.body.height());
        let (width, height) = if laid_out.0 > 1 && laid_out.1 > 1 {
            laid_out
        } else {
            self.planned_body_size()
        };
        ((width - 2 * margin).max(1), (height - 2 * margin).max(1))
    }

    /// Whether the Details strip lies over the preview in a card
    /// `card_width` wide, rather than beside it.
    fn strip_lies_over(&self, card_width: i32) -> bool {
        self.layer.fills() || card_width < STRIP_BESIDE
    }

    /// Whether the Details strip lies over the preview now.
    fn strip_is_over(&self) -> bool {
        self.strip.parent().as_ref() == Some(self.stage.upcast_ref())
    }

    /// The body's size as the card is about to lay it out: the card's size
    /// on the layer, less the header, the controls, the filmstrip and the
    /// Details strip while it shows beside it; in Fill window all of it.
    fn planned_body_size(&self) -> (i32, i32) {
        // The layer takes the size of the window's content, which is laid
        // out before the layer is first shown.
        let room = self
            .layer
            .parent()
            .map_or((0, 0), |parent| (parent.width(), parent.height()));
        let (width, height) = layer::card_size(room.0, room.1, self.layer.fills());
        if self.layer.fills() {
            return (width.max(1), height.max(1));
        }
        let strip = if self.details.is_active() && !self.strip_lies_over(width) {
            STRIP_WIDTH
        } else {
            0
        };
        let filmstrip = if self.filmstrip.widget().is_visible() {
            filmstrip::HEIGHT
        } else {
            0
        };
        (
            (width - strip).max(1),
            (height - HEADER_HEIGHT - CONTROLS_HEIGHT - filmstrip).max(1),
        )
    }

    /// Shows `toggle`, one of the header's that write a setting, pressed
    /// as the setting has it.
    fn show_toggled(&self, toggle: &gtk::ToggleButton, on: bool) {
        self.syncing_toggles.set(true);
        toggle.set_active(on);
        self.syncing_toggles.set(false);
    }

    /// Shows "Show only files with a preview" pressed while it is on.
    fn show_only_previewable(&self, only: bool) {
        self.show_toggled(&self.only_previewable, only);
    }

    /// Shows whether the filmstrip is on, and whether the card has `room`
    /// for it (§4): without, its toggle cannot be pressed and says why.
    fn show_strip_toggle(&self, on: bool, room: bool) {
        self.show_toggled(&self.strip_toggle, on);
        self.strip_toggle.set_sensitive(room);
        let tip = if !room {
            gettext("Show filmstrip (needs a taller window)")
        } else if on {
            gettext("Hide filmstrip (Ctrl+B)")
        } else {
            gettext("Show filmstrip (Ctrl+B)")
        };
        set_tip(&self.strip_toggle, &tip);
    }

    /// Whether the window is dark: its text is light.
    fn is_dark(&self) -> bool {
        let colour = self.title.color();
        colour.red() + colour.green() + colour.blue() > 1.5
    }

    /// The text colour, as bytes.
    fn text_colour(&self) -> (u8, u8, u8) {
        let colour = self.title.color();
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0 to 255")]
        let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        (byte(colour.red()), byte(colour.green()), byte(colour.blue()))
    }

    /// Says `detail` in the header's second line, after the type, the size
    /// and a recording's length.
    fn add_detail(&self, detail: &str) {
        detail.clone_into(&mut self.state.borrow_mut().detail);
        self.show_subtitle();
    }

    /// Says a recording's length, in microseconds, in the header's second
    /// line and the Details strip.
    fn add_length(&self, micros: i64) {
        let length = clock_text(micros);
        self.state.borrow_mut().length.clone_from(&length);
        self.show_subtitle();
        self.add_fact(LENGTH, length);
    }

    /// Says `value` as the file's `name` in the Details strip.
    fn add_fact(&self, name: &'static str, value: String) {
        {
            let mut state = self.state.borrow_mut();
            state.facts.retain(|(known, _)| *known != name);
            state.facts.push((name, value.clone()));
        }
        if self.details.is_active() {
            self.strip_pane.add_media_property(name, value);
        }
    }

    /// Puts the header's second line together.
    fn show_subtitle(&self) {
        let mut state = self.state.borrow_mut();
        let parts = [&state.file_line, &state.length, &state.detail];
        let line = parts
            .into_iter()
            .filter(|part| !part.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" · ");
        self.subtitle.set_text(&line);
        state.subtitle = line;
    }

    /// Stops reading and playing what is shown. The pane's player shown
    /// larger is only let go: its owner, the pane, ends it.
    fn stop(&self) {
        self.progress.set_visible(false);
        // Taken out first: a player's and a read's ends call back here.
        let (timer, cancellable, player, borrowed, handlers) = {
            let mut state = self.state.borrow_mut();
            state.generation = state.generation.wrapping_add(1);
            state.started_paused = false;
            (
                state.timer.take(),
                state.cancellable.take(),
                state.player.take(),
                std::mem::take(&mut state.borrowed),
                std::mem::take(&mut state.player_handlers),
            )
        };
        self.reader.stop();
        if let Some(timer) = timer {
            timer.remove();
        }
        if let Some(cancellable) = cancellable {
            cancellable.cancel();
        }
        if let Some(player) = player {
            if borrowed {
                // The pane's player goes on without the card's handlers.
                for handler in handlers {
                    player.disconnect(handler);
                }
            } else {
                player.end();
            }
        }
    }

    /// Whether `generation` is still the item shown.
    fn is_current(&self, generation: u64) -> bool {
        self.state.borrow().generation == generation
    }

    /// The item's own content shows, as `shows`: its loading ends.
    fn content_shown(&self, shows: Shows) {
        self.loading.done();
        self.hold.end();
        self.pane.cancel_loading();
        let mut state = self.state.borrow_mut();
        state.loading = false;
        state.content = state.item.as_ref().map(|item| (item.entry().uri.clone(), shows));
    }

    /// Whether the room shows the item's own content, as `shows`.
    fn shows_own(&self, shows: Shows) -> bool {
        let state = self.state.borrow();
        state.shows == Some(shows)
            && state
                .content
                .as_ref()
                .zip(state.item.as_ref())
                .is_some_and(|((uri, content), item)| *content == shows && *uri == item.entry().uri)
    }

    /// The body no longer shows the room: what loads there stops.
    fn room_left(&self) {
        self.loading.cancel();
        self.state.borrow_mut().content = None;
    }

    /// Keeps the archive's list the room shows for the step straight back
    /// from the item at `uri`, unless that is the archive itself; a list
    /// left for another item goes, unless `uri` is its archive.
    fn leave_archive(&self, uri: &str) {
        let mut left = self.left_archives.borrow_mut();
        left.retain(|left| left.left_for == uri || left.uri == uri);
        let content = self.state.borrow().content.clone();
        let Some((archive, _)) = content.filter(|(shown, shows)| *shows == Shows::Archive && shown != uri)
        else {
            return;
        };
        let Some(list) = self.room.first_child().and_downcast::<ArchiveList>() else {
            return;
        };
        left.retain(|left| left.uri != archive);
        left.push(LeftArchive {
            uri: archive,
            list,
            left_for: uri.to_owned(),
        });
    }

    /// Begins the step to the item at `uri` (#77), the one place that
    /// decides what the body keeps: the loading of the item before stops,
    /// in the room and in the pane, so no loading view of another file
    /// shows later. A step back within the hold to the item whose content
    /// still shows keeps it as it is ([`Step::Back`]); any other waits for
    /// its loading view until the hold, counted from the first step away
    /// from the content, or not at all after a loading view.
    fn step_to(&self, uri: &str) -> Step {
        self.leave_archive(uri);
        let shows_content = self.shows_content();
        self.loading.cancel();
        self.pane.stop_loading();
        let mut state = self.state.borrow_mut();
        state.loading = false;
        state.pending_tools = None;
        // Its content still shows: stepped back within the hold, or shown
        // again, as when the file changed on disk, with no loading view.
        let back = state
            .content
            .as_ref()
            .filter(|(content, shows)| {
                content == uri && (self.hold.holds() || shows_content && state.shows == Some(*shows))
            })
            .map(|(_, shows)| *shows);
        if let Some(shows) = back {
            state.shows = Some(shows);
            drop(state);
            self.hold.end();
            if shows != Shows::Pane {
                self.pane.set_visible(false);
            }
            return Step::Back;
        }
        drop(state);
        Step::To(self.hold.until(shows_content))
    }

    /// The pane's page of the item shown is there: the content kept while
    /// the next item loads.
    fn note_pane_content(&self) {
        let mut state = self.state.borrow_mut();
        state.content = state
            .item
            .as_ref()
            .map(|item| (item.entry().uri.clone(), Shows::Pane));
    }

    /// The pane takes the body: its loading view or its page.
    fn show_pane_body(&self) {
        self.body.set_visible_child_name(PANE);
        self.room_left();
        let pages = self.state.borrow().pane_pages;
        self.has_words(!pages);
        self.keep_room_under_bars();
    }

    /// Whether the body shows a file's content, not a loading view: what
    /// the next file's loading view waits for a moment before it takes
    /// its place (#77).
    fn shows_content(&self) -> bool {
        let state = self.state.borrow();
        if state.loading && !self.loading.has_failed() {
            return false;
        }
        match self.body.visible_child_name().as_deref() {
            Some(PANE) => self.pane.shows_content(),
            _ => state.shows.is_some(),
        }
    }

    /// The bar of the file loading, its content controls off: once its
    /// loading view shows, the bar of the file before goes.
    fn show_loading_bar(&self) {
        let tools = self.state.borrow_mut().pending_tools.take();
        if let Some(tools) = tools {
            self.controls.show_tools(tools, None);
        }
        self.controls.set_loading(true);
    }

    /// The file loading is there, or has no preview: its bar, on, or
    /// after a failure only ‹ n of m ›.
    fn finish_loading(&self, failed: bool) {
        let tools = {
            let mut state = self.state.borrow_mut();
            state.loading = false;
            // The view says it in the ring's place under the icon.
            if failed && state.shows == Some(Shows::Loading) {
                state.shows = Some(Shows::Icon);
            }
            state.pending_tools.take()
        };
        self.hold.end();
        if failed {
            self.controls.show_tools(Tools::None, None);
        } else if let Some(tools) = tools {
            self.controls.show_tools(tools, None);
        }
        self.controls.set_loading(false);
    }

    /// Makes the player shown scale its frames to the room it has now, in
    /// device pixels.
    fn fit_player(&self, scale: i32) {
        let Some(player) = self.state.borrow().player.clone() else {
            return;
        };
        self.controls
            .set_video_fills_height(preview_zoom::fills_height(&self.body, &player));
        // At its own size (1:1), its frames as large as they come.
        if self.controls.shows_actual_size() {
            let most = crate::media_player::MAX_FRAME_SIDE;
            player.scale_to(most, most);
            return;
        }
        let (width, height) = self.planned_body_size();
        let pixels = |side: i32| u32::try_from((side * scale).max(1)).unwrap_or(1);
        player.scale_to(pixels(width), pixels(height));
    }
}

impl BrowserWindow {
    /// Puts the quick preview's layer over the window's content, above
    /// the in-window dialogs' layer.
    pub(super) fn install_quick_preview(&self) {
        let Some(overlay) = self.dialog_layer().parent().and_downcast::<gtk::Overlay>() else {
            return;
        };
        let preview = QuickPreview::new(&overlay);
        self.connect_quick_preview(&preview);
        self.connect_quick_loading(&preview);
        self.connect_quick_filmstrip(&preview);
        self.imp()
            .quick_preview
            .set(preview)
            .expect("the quick preview is installed once");
        // The controls' "n of m" and the card's description follow the
        // item shown.
        self.connect_quick_preview_current(BrowserWindow::show_quick_place);
    }

    pub(super) fn quick_preview(&self) -> Option<&QuickPreview> {
        self.imp().quick_preview.get()
    }

    /// Follows the loading views of the room and the pane (#77): the
    /// room's takes the content's place, the pane shows once its own
    /// does or its page is there, and the bar follows.
    fn connect_quick_loading(&self, preview: &QuickPreview) {
        preview.loading.connect_shown(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                if let Some(preview) = window.quick_preview() {
                    preview.hold.end();
                    preview.fill_room(&preview.loading, Shows::Loading);
                    window.show_quick_loading_bar();
                }
            }
        ));
        // A thumbnail needs no sheet of words in Fill window.
        preview.loading.connect_thumbnail_drawn(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                if let Some(preview) = window
                    .quick_preview()
                    .filter(|preview| preview.state.borrow().shows == Some(Shows::Loading))
                {
                    preview.has_words(false);
                }
            }
        ));
        preview.loading.connect_gave_up(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                if let Some(preview) = window.quick_preview() {
                    preview.stop();
                    preview.loading.fail(true);
                }
            }
        ));
        preview.loading.connect_finished(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                if let Some(preview) = window.quick_preview() {
                    preview.finish_loading(preview.loading.has_failed());
                }
            }
        ));
        preview.pane.connect_loading_shown(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.show_quick_pane(true)
        ));
        preview.pane.connect_loading_finished(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.show_quick_pane(false)
        ));
    }

    /// The bar of the file loading, what acts on its content off (#77):
    /// the keyboard on a control that turned off or hid goes to the bar's
    /// Tab stop.
    fn show_quick_loading_bar(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let on_bar = self.focused_quick_control();
        preview.show_loading_bar();
        self.keep_quick_keyboard(on_bar, false);
    }

    /// Keeps the keyboard that was on the bar's `on_bar` as its controls
    /// change: from a control that hid to the content (`hidden_to_content`)
    /// or to the bar's Tab stop, from one turned off to the Tab stop. One
    /// still there takes it again, as GTK would otherwise move it to the
    /// card once its group hid and showed again.
    fn keep_quick_keyboard(&self, on_bar: Option<gtk::Widget>, hidden_to_content: bool) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        match on_bar {
            Some(control) if !control.is_mapped() && hidden_to_content => self.focus_quick_content(),
            Some(control) if !control.is_mapped() || !control.is_sensitive() => preview.controls.focus_stop(),
            // A page field that still has the keyboard keeps it as it is:
            // grabbed again, GTK's text loses the selection Enter made.
            Some(control)
                if control.is::<gtk::Text>() && GtkWindowExt::focus(self).as_ref() == Some(&control) => {}
            Some(control) => {
                control.grab_focus();
            }
            None => {}
        }
    }

    /// Shows the pane in the body once its loading view shows (`loading`)
    /// or its page is there, if it shows the item.
    fn show_quick_pane(&self, loading: bool) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        if preview.state.borrow().shows != Some(Shows::Pane) {
            return;
        }
        preview.hold.end();
        preview.show_pane_body();
        if loading {
            self.show_quick_loading_bar();
        } else {
            preview.note_pane_content();
            preview.finish_loading(false);
            self.show_quick_page();
        }
    }

    /// Has the volume's `slider`, once clicked, leave the arrows to the
    /// card, as the position does: its popup closes. A popup keeps its keys
    /// from the card's own controller.
    fn leave_clicked_volume_to_card(&self, slider: &gtk::Scale) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |keys, key, _, modifiers| {
                let clicked = keys
                    .widget()
                    .filter(|slider| slider.has_css_class(super::preview_controls::CLICKED));
                let Some(slider) = clicked.filter(|_| moves_slider(key)) else {
                    return glib::Propagation::Proceed;
                };
                if let Some(popup) = slider
                    .ancestor(gtk::Popover::static_type())
                    .and_downcast::<gtk::Popover>()
                {
                    popup.popdown();
                }
                window.focus_quick_content();
                window.quick_preview_key(key, modifiers)
            }
        ));
        slider.add_controller(keys);
    }

    /// Connects the header's Close, Open, Details and Fill window.
    fn connect_quick_header(&self, preview: &QuickPreview) {
        preview.close.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.close_quick_preview()
        ));
        preview.open.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.open_quick_previewed()
        ));
        preview.details.connect_toggled(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |toggle| window.show_quick_details(toggle.is_active())
        ));
        preview.fill.connect_toggled(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |toggle| window.fill_with_quick_preview(toggle.is_active())
        ));
    }

    /// Connects the card's keys, buttons and the click around it.
    fn connect_quick_preview(&self, preview: &QuickPreview) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| window.quick_preview_key(key, modifiers)
        ));
        let enter_followed = Rc::clone(&preview.enter_followed);
        keys.connect_key_released(move |_, _, _, _| enter_followed.set(false));
        preview.layer.add_controller(keys);
        self.leave_clicked_volume_to_card(&preview.controls.volume_slider());
        preview.connect_details_values();
        // A click on a document's text leaves the keyboard with the
        // content, as opening does: its border shows only after Tab.
        preview.pane.set_text_keyboard(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.focus_quick_content()
        ));
        self.connect_quick_chrome(preview);
        self.connect_quick_smoke(preview);
        self.connect_quick_header(preview);
        preview.controls.connect_step(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |by| window.step_quick_preview(by)
        ));
        preview.controls.wrap().connect_toggled(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |toggle| {
                let Some(preview) = window.quick_preview() else {
                    return;
                };
                if preview.state.borrow().syncing_wrap {
                    return;
                }
                preview.state.borrow_mut().wrap = Some(toggle.is_active());
                window.wrap_quick_preview_lines();
                window.save_quick_preview_options();
            }
        ));
        self.connect_quick_markdown(preview);
        preview.pane.connect_text_shown(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |text| window.show_quick_text_caption(text)
        ));
        // "Page n of m" follows the pages as they scroll and are drawn.
        preview.pane.connect_document_scrolled(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.show_quick_page()
        ));
        preview.controls.connect_page_moved(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |moved| window.move_quick_page(moved)
        ));
        let pane = preview.pane.downgrade();
        preview.controls.connect_page_layout(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |two_pages, fit_page| {
                if let Some(pane) = pane.upgrade() {
                    pane.set_page_layout(two_pages, fit_page);
                    window.show_quick_page();
                }
                window.save_quick_preview_options();
            }
        ));
        preview.controls.connect_table_fit(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |fits| {
                if let Some(view) = window.quick_preview_shown::<gtk::ColumnView>() {
                    table::fit_columns(&view, fits);
                }
                window.save_quick_preview_options();
            }
        ));
        preview.controls.connect_video_fit(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |actual| window.show_quick_video_at(actual)
        ));
        preview.controls.connect_copy_picture(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.copy_quick_picture()
        ));
        self.connect_quick_open_with(preview);
        self.connect_quick_more(preview);
        let window = self.downgrade();
        preview.zoom.connect_settled(move |level| {
            if let Some(window) = window.upgrade() {
                window.sharpen_quick_picture(level);
            }
        });
    }

    /// Connects Fill window's bars: their places, pins and keyboard, and
    /// the bands the card's size sets.
    fn connect_quick_chrome(&self, preview: &QuickPreview) {
        // The pointer in a bar's band shows it (`fill.rs`).
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, x, y| window.quick_pointer_moved(x, y)
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.quick_pointer_left()
        ));
        preview.layer.add_controller(motion);
        preview.stage.connect_get_child_position(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            None,
            move |stage, child| window.place_quick_chrome(stage, child)
        ));
        for pin in preview.chrome.pins() {
            pin.connect_toggled(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_| {
                    window.keep_room_under_quick_bars();
                    window.refresh_quick_chrome();
                    window.save_quick_preview_options();
                }
            ));
        }
        // The keyboard leaving a bar lets it fade as the pointer does.
        for bar in [
            preview.controls.widget().upcast_ref::<gtk::Widget>(),
            preview.header.upcast_ref(),
            preview.filmstrip.widget().upcast_ref(),
        ] {
            let focus = gtk::EventControllerFocus::new();
            focus.connect_enter(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_| window.refresh_quick_chrome()
            ));
            focus.connect_leave(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_| window.refresh_quick_chrome()
            ));
            bar.add_controller(focus);
        }
        let window = self.downgrade();
        preview
            .layer
            .connect_card_sized(move |card_width, card_height, layer_width, layer_height| {
                if let Some(window) = window.upgrade() {
                    window.follow_quick_card_size(card_width, card_height, layer_width, layer_height);
                }
            });
    }

    /// Connects the filmstrip: a tile chosen shows its file, the wheel over
    /// it steps as ← and → do, the title bar's toggle shows or hides it,
    /// and its filter goes through only the files with a preview (#42).
    fn connect_quick_filmstrip(&self, preview: &QuickPreview) {
        preview.filmstrip.connect_chosen(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |position, choice| window.show_quick_tile(position, choice)
        ));
        // The wheel over the strip goes as ← and → do (#80).
        preview.filmstrip.connect_stepped(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |by| window.step_quick_preview(by)
        ));
        let on_toggled = |toggle: &gtk::ToggleButton, chosen: fn(&BrowserWindow, bool)| {
            toggle.connect_toggled(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |toggle| {
                    let syncing = window
                        .quick_preview()
                        .is_some_and(|preview| preview.syncing_toggles.get());
                    if !syncing {
                        chosen(&window, toggle.is_active());
                    }
                }
            ));
        };
        on_toggled(
            &preview.only_previewable,
            BrowserWindow::toggle_quick_only_previewable,
        );
        on_toggled(&preview.strip_toggle, |window, _| window.toggle_quick_filmstrip());
        if let Some(row) = preview.filmstrip.list().hadjustment() {
            row.connect_page_size_notify(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_| {
                    if let Some(preview) = window.quick_preview() {
                        preview.filmstrip.keep_centred();
                    }
                }
            ));
        }
        // Tab into the filmstrip lands on the current tile.
        let focus = gtk::EventControllerFocus::new();
        focus.connect_enter(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| {
                if let Some(preview) = window.quick_preview() {
                    preview.filmstrip.focus_current();
                }
            }
        ));
        preview.filmstrip.list().add_controller(focus);
    }

    /// Drops the controls a narrow bar has no room for, and a short
    /// card's header line (§4): the bar is the card's width, or floating
    /// in Fill window as wide as the window allows, at most 720 px.
    fn follow_quick_card_size(&self, card_width: i32, card_height: i32, layer_width: i32, layer_height: i32) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        // A short card has no room for the filmstrip (§4).
        if preview.heights.replace((card_height, layer_height)) != (card_height, layer_height) {
            self.show_quick_filmstrip();
        }
        let width = if preview.layer.fills() {
            (layer_width - 24).min(FLOATING_MOST)
        } else {
            card_width
        };
        preview.controls.set_width(width);
        if let Some(card) = preview.layer.card() {
            super::widget_tree::toggle_class(&card, "short", card_height < SHORT_CARD);
        }
        self.show_quick_header_lines();
        // Not while the card is being laid out.
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                window.place_quick_details();
                if let Some(preview) = window.quick_preview() {
                    preview.fit_header(Some(card_width));
                    preview.fit_player(window.scale_factor().max(1));
                }
            }
        ));
    }

    /// Lays the Details strip over the preview's right, raised, or puts it
    /// beside the preview, as the card's width and Fill window have it.
    pub(super) fn place_quick_details(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let card_width = preview.layer.card().map_or(0, |card| card.width());
        let over = preview.strip_lies_over(card_width);
        if over == preview.strip_is_over() {
            return;
        }
        if over {
            preview.middle.remove(&preview.strip);
            preview.stage.add_overlay(&preview.strip);
        } else {
            preview.stage.remove_overlay(&preview.strip);
            preview.middle.append(&preview.strip);
        }
        super::widget_tree::toggle_class(&preview.strip, "raised", over);
        preview.keep_room_under_bars();
        preview.fit_player(self.scale_factor().max(1));
    }

    /// The header's second line, the type and size, shows unless the card
    /// is short or fills the window, whose title bar has "n of m" instead.
    pub(super) fn show_quick_header_lines(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let short = preview
            .layer
            .card()
            .is_some_and(|card| card.has_css_class("short"));
        preview.subtitle.set_visible(!short && !preview.layer.fills());
    }

    /// Moves through a document's pages as the bar's buttons or field
    /// say.
    fn move_quick_page(&self, moved: PageMove) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let Some((page, count)) = preview.pane.document_page() else {
            return;
        };
        let index = match moved {
            PageMove::To(index) => index,
            PageMove::By(by) => (page - 1).saturating_add_signed(isize::try_from(by).unwrap_or_default()),
        };
        // Two side by side start at an odd page: 1-2, 3-4.
        let (two_pages, _) = preview.controls.page_layout();
        let index = index.min(super::preview_controls::reachable_pages(count).saturating_sub(1));
        let index = if two_pages { index - index % 2 } else { index };
        preview.pane.show_document_page(index);
        self.show_quick_page();
    }

    /// Page Up and Page Down over a document's pages: a page back or on,
    /// or two side by side. Whether it shows pages.
    fn step_quick_pages(&self, back: bool) -> bool {
        let Some(preview) = self.quick_preview() else {
            return false;
        };
        if preview.controls.shown_tools() != Tools::Document || preview.pane.document_page().is_none() {
            return false;
        }
        let step = if preview.controls.page_layout().0 { 2 } else { 1 };
        self.move_quick_page(PageMove::By(if back { -step } else { step }));
        true
    }

    /// Shows the video at its own size (`actual`, 1:1) or fitted to the
    /// room, centred either way.
    fn show_quick_video_at(&self, actual: bool) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let picture = super::widget_tree::descendants::<gtk::Picture>(&preview.room)
            .into_iter()
            .find(|picture| picture.has_css_class("quick-preview-video"));
        if let Some(picture) = picture {
            picture.set_can_shrink(!actual);
            picture.set_content_fit(if actual {
                gtk::ContentFit::Fill
            } else {
                gtk::ContentFit::Contain
            });
        }
        preview.fit_player(self.scale_factor().max(1));
    }

    /// Has a click on the smoke close the card.
    fn connect_quick_smoke(&self, preview: &QuickPreview) {
        // A click on the smoke closes the card only when its press and its
        // release are both there and the pointer did not move: a drag that
        // ends outside the card, as a selection or a pan, never closes it.
        let click = gtk::GestureClick::new();
        let pressed_outside: Rc<std::cell::Cell<Option<(f64, f64)>>> = Rc::default();
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[strong]
            pressed_outside,
            move |gesture, _, x, y| {
                let outside = window
                    .quick_preview()
                    .is_some_and(|preview| preview.layer.is_outside_card(x, y));
                pressed_outside.set(outside.then_some((x, y)));
                if outside {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                }
            }
        ));
        click.connect_released(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[strong]
            pressed_outside,
            move |_, _, x, y| {
                let Some((from_x, from_y)) = pressed_outside.take() else {
                    return;
                };
                let threshold = f64::from(window.settings().gtk_dnd_drag_threshold());
                let still = (x - from_x).abs() <= threshold && (y - from_y).abs() <= threshold;
                let outside = window
                    .quick_preview()
                    .is_some_and(|preview| preview.layer.is_outside_card(x, y));
                if still && outside {
                    window.close_quick_preview();
                }
            }
        ));
        click.connect_cancel(glib::clone!(
            #[strong]
            pressed_outside,
            move |_, _| pressed_outside.set(None)
        ));
        preview.layer.add_controller(click);
    }

    /// Zooms what the quick preview shows as `step` says: its picture or
    /// code, or its Preview pane's page. Ctrl+0 fits as the bar's Fit does
    /// (#43), also as the window's text size key, which GTK runs first.
    pub(super) fn zoom_quick_preview_key(&self, step: preview_zoom::KeyStep) -> bool {
        let Some(preview) = self.quick_preview() else {
            return false;
        };
        if self.quick_preview_loads() || step == preview_zoom::KeyStep::Reset && preview.controls.fit_key() {
            return true;
        }
        preview.zoom.key(step) || (preview.pane.is_visible() && preview.pane.zoom().key(step))
    }

    /// Zooms the quick preview's picture and code, and its Preview pane's
    /// pages, as Settings says.
    pub(super) fn follow_quick_preview_zoom(&self, on: bool) {
        if let Some(preview) = self.quick_preview() {
            preview.zoom.set_enabled(on);
            preview.pane.set_zoom_enabled(on);
        }
    }

    /// Decodes the picture shown again for the zoom's `level`, larger than
    /// it was, and draws it sharp in place: only while it may still be
    /// read as it was (not kept online only since, DEV-016, nor on a
    /// network file system with network previews off), one decode at a
    /// time, the last asked for.
    pub(super) fn sharpen_quick_picture(&self, level: f64) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let (source, generation, sequence) = {
            let mut state = preview.state.borrow_mut();
            let Some(source) = state.picture_source.clone() else {
                return;
            };
            #[expect(clippy::cast_possible_truncation, reason = "a picture's side in pixels")]
            let edge =
                ((f64::from(source.fitted) * level).round() as i32).min(MOST_SHARPENED.max(source.fitted));
            let asked = state.sharpening.as_ref().map(|(_, asked)| *asked);
            if asked == Some(edge) {
                return;
            }
            if let Some((cancellable, _)) = state.sharpening.take() {
                cancellable.cancel();
            }
            if edge <= source.drawn {
                return;
            }
            let cancellable = gio::Cancellable::new();
            state.sharpening = Some((cancellable.clone(), edge));
            state.sharpen_sequence = state.sharpen_sequence.wrapping_add(1);
            (
                (source, edge, cancellable),
                state.generation,
                state.sharpen_sequence,
            )
        };
        let (source, edge, cancellable) = source;
        let weak = self.downgrade();
        glib::spawn_future_local(async move {
            let reading = cancellable.clone();
            let path = source.path.clone();
            let local_only = source.local_only;
            let decoded = gio::spawn_blocking(move || {
                // Asked of the file system again: the client may have freed
                // up its space since it was shown.
                if (local_only && crate::thumbnails::is_on_network_filesystem(&path))
                    || crate::online_only::is_online_only_path(&path)
                {
                    return None;
                }
                let file = open_plain_file(&path)?;
                let decoded =
                    picture_guard::decode_file_to_fit(file, edge, edge, Limits::DISPLAY, Some(&reading))
                        .ok()?;
                Some(gdk::Texture::for_pixbuf(&decoded.pixbuf))
            })
            .await
            .ok()
            .flatten();
            let Some(window) = still_showing(&weak, generation) else {
                return;
            };
            let Some(preview) = window.quick_preview() else {
                return;
            };
            {
                let mut state = preview.state.borrow_mut();
                // A later decode was asked for: this one is not drawn.
                if state.sharpen_sequence != sequence || cancellable.is_cancelled() {
                    return;
                }
                state.sharpening = None;
                if let (Some(shown), true) = (state.picture_source.as_mut(), decoded.is_some()) {
                    shown.drawn = edge;
                }
            }
            let Some(texture) = decoded else {
                return;
            };
            let paintable = preview
                .room
                .first_child()
                .and_downcast::<gtk::Picture>()
                .and_then(|picture| picture.paintable())
                .and_downcast::<ZoomPaintable>();
            if let Some(paintable) = paintable {
                paintable.set_sharper(&texture);
            }
        });
    }

    /// "Open with": the item's applications, as the right-click menu's
    /// Open with lists them ([`crate::integration::menu_applications`]),
    /// then "Choose another app". Each closes the card first.
    fn connect_quick_open_with(&self, preview: &QuickPreview) {
        let (list, popover) = super::preview_controls::small_menu();
        preview.open_with.set_popover(Some(&popover));
        // The applications of the item shown, by row; `None` is "Choose
        // another app".
        let choices: Rc<RefCell<Vec<Option<crate::integration::ApplicationChoice>>>> = Rc::default();
        popover.connect_show(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            list,
            #[strong]
            choices,
            move |_| {
                let item = window
                    .quick_preview()
                    .and_then(|preview| preview.state.borrow().item.clone());
                *choices.borrow_mut() = item.as_ref().map(open_with_rows).unwrap_or_default();
                fill_open_with(&list, &choices.borrow());
            }
        ));
        list.connect_row_activated(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            popover,
            move |_, row| {
                let choice = usize::try_from(row.index())
                    .ok()
                    .and_then(|index| choices.borrow().get(index).cloned());
                popover.popdown();
                let Some(choice) = choice else {
                    return;
                };
                window.open_quick_previewed_with(choice.as_ref().map(|app| app.id.as_str()));
            }
        ));
    }

    /// Closes the card and opens its item with the application `id`, or
    /// one chosen in Open with.
    fn open_quick_previewed_with(&self, id: Option<&str>) {
        let item = self
            .quick_preview()
            .and_then(|preview| preview.state.borrow().item.clone());
        self.close_quick_preview();
        match (item, id) {
            (Some(item), Some(id)) => self.open_item_with_app(&item, id),
            (Some(item), None) => self.open_item_with_chooser(&item),
            (None, _) => {}
        }
    }

    /// A key pressed while the quick preview is shown (see the module's
    /// keys). No other key reaches the items behind it, which a dialog in
    /// front shields too ([`Self::dialog_in_front`]).
    fn quick_preview_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> glib::Propagation {
        let handled = self.handle_quick_preview_key(key, modifiers);
        // A key that moved the keyboard into a floating bar shows it.
        let window = self.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(window) = window.upgrade() {
                window.refresh_quick_chrome();
            }
        });
        handled
    }

    /// [`Self::quick_preview_key`]'s job.
    fn handle_quick_preview_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> glib::Propagation {
        let held =
            gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK;
        if matches!(key, gdk::Key::Tab | gdk::Key::ISO_Left_Tab | gdk::Key::KP_Tab) {
            return glib::Propagation::Proceed;
        }
        // The keys for the content do nothing while it loads (#77).
        let loads = self.quick_preview_loads();
        // Ctrl+plus, Ctrl+minus and Ctrl+0 zoom what it shows (VIEW-078).
        if let Some(step) = preview_zoom::key_step(key, modifiers) {
            self.zoom_quick_preview_key(step);
            return glib::Propagation::Stop;
        }
        let only =
            |modifier: gdk::ModifierType| modifiers & (held | gdk::ModifierType::SHIFT_MASK) == modifier;
        let left = matches!(key, gdk::Key::Left | gdk::Key::KP_Left);
        let right = matches!(key, gdk::Key::Right | gdk::Key::KP_Right);
        if only(gdk::ModifierType::CONTROL_MASK) && matches!(key.to_lower(), gdk::Key::w) {
            self.close_quick_preview();
            return glib::Propagation::Stop;
        }
        // Ctrl+1: actual size, in Quick preview only (#43).
        if only(gdk::ModifierType::CONTROL_MASK) && matches!(key, gdk::Key::_1 | gdk::Key::KP_1) {
            if let Some(preview) = self.quick_preview().filter(|_| !loads) {
                preview.controls.actual_size_key();
            }
            return glib::Propagation::Stop;
        }
        // Ctrl+C and Ctrl+A copy and select a document's text (VIEW-079) or
        // the text or code shown.
        if !self.focus_is_in_text_field()
            && ((!loads && self.text_pane().document_text_key(key, modifiers))
                || self.quick_text_key(key, modifiers))
        {
            return glib::Propagation::Stop;
        }
        // Alt+← and Alt+→ always step, also from text, a slider or the
        // strip of the items before and after, as Peek's do.
        if only(gdk::ModifierType::ALT_MASK) && (left || right) {
            self.step_quick_preview(if left { -1 } else { 1 });
            return glib::Propagation::Stop;
        }
        // Ctrl+B, Ctrl+Home and Ctrl+End (#42).
        if only(gdk::ModifierType::CONTROL_MASK) && self.quick_filmstrip_key(key) {
            return glib::Propagation::Stop;
        }
        // Backspace and Alt+↑ go up a folder of an archive (#93).
        if ArchiveList::is_up_key(key, modifiers) && !self.focus_is_in_text_field() {
            self.quick_archive_up();
            return glib::Propagation::Stop;
        }
        if modifiers.intersects(held) {
            // The page field cuts, copies and pastes as any text field.
            let edits = only(gdk::ModifierType::CONTROL_MASK)
                && self.focus_is_in_text_field()
                && matches!(
                    key.to_lower(),
                    gdk::Key::a | gdk::Key::c | gdk::Key::v | gdk::Key::x
                );
            return if edits {
                glib::Propagation::Proceed
            } else {
                glib::Propagation::Stop
            };
        }
        if self.quick_preview_control_takes(key) {
            return glib::Propagation::Proceed;
        }
        let up = matches!(key, gdk::Key::Up | gdk::Key::KP_Up);
        let down = matches!(key, gdk::Key::Down | gdk::Key::KP_Down);
        if modifiers.contains(gdk::ModifierType::SHIFT_MASK) && (left || right || up || down) {
            if !loads {
                self.shift_arrow_quick_preview((left, right), (up, down));
            }
            return glib::Propagation::Stop;
        }
        match key {
            // Leaves the page field, which says the page in view again.
            gdk::Key::Escape if self.focus_is_in_text_field() => self.focus_quick_content(),
            gdk::Key::Escape => self.close_quick_preview(),
            gdk::Key::space | gdk::Key::KP_Space => self.quick_preview_space(),
            gdk::Key::Left | gdk::Key::KP_Left => self.step_quick_preview(-1),
            gdk::Key::Right | gdk::Key::KP_Right => self.step_quick_preview(1),
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter => self.enter_quick_preview(),
            gdk::Key::F11 => self.toggle_quick_fill(),
            _ if self.quick_content_key(key, up) => {}
            _ => match key.to_lower() {
                gdk::Key::f => self.toggle_quick_fill(),
                gdk::Key::i => {
                    if let Some(preview) = self.quick_preview() {
                        preview.details.set_active(!preview.details.is_active());
                    }
                }
                gdk::Key::m => self.m_in_quick_preview(),
                _ => {}
            },
        }
        glib::Propagation::Stop
    }

    /// Whether `key` acts on the content shown: ↑ ↓ (`up` or not), the
    /// page keys, play and pause, and the steps back and on. They do
    /// nothing while it loads (#77).
    fn quick_content_key(&self, key: gdk::Key, up: bool) -> bool {
        let loads = self.quick_preview_loads();
        match key {
            gdk::Key::Up | gdk::Key::KP_Up | gdk::Key::Down | gdk::Key::KP_Down => {
                if !loads {
                    self.up_or_down_quick_preview(key, up);
                }
            }
            gdk::Key::Page_Up
            | gdk::Key::Page_Down
            | gdk::Key::Home
            | gdk::Key::End
            | gdk::Key::KP_Page_Up
            | gdk::Key::KP_Page_Down
            | gdk::Key::KP_Home
            | gdk::Key::KP_End => {
                if !loads {
                    self.page_or_scroll_quick_preview(key);
                }
            }
            gdk::Key::AudioPlay | gdk::Key::AudioPause => {
                if !loads {
                    self.play_or_pause_quick_preview();
                }
            }
            _ => match key.to_lower() {
                gdk::Key::k | gdk::Key::j | gdk::Key::l if loads => {}
                gdk::Key::k => self.play_or_pause_quick_preview(),
                gdk::Key::j => self.seek_quick_preview(-super::preview_controls::SKIP_BY),
                gdk::Key::l => self.seek_quick_preview(super::preview_controls::SKIP_BY),
                _ => return false,
            },
        }
        true
    }

    /// ↑ and ↓ act on the file shown and never step to another (owner,
    /// 2026-12-21): a picture zooms in and out, a recording goes 10
    /// seconds on and back, and what scrolls scrolls, to its ends.
    fn up_or_down_quick_preview(&self, key: gdk::Key, up: bool) {
        let Some(shows) = self.quick_preview().map(|preview| preview.state.borrow().shows) else {
            return;
        };
        match shows {
            Some(Shows::Picture) => {
                self.zoom_quick_preview_key(if up {
                    preview_zoom::KeyStep::In
                } else {
                    preview_zoom::KeyStep::Out
                });
            }
            Some(Shows::Player) => {
                let by = super::preview_controls::SKIP_BY;
                self.seek_quick_preview(if up { by } else { -by });
            }
            _ => {
                self.scroll_quick_preview(key);
            }
        }
    }

    /// Shift+arrows: pan a picture zoomed past Fit; Shift+← and Shift+→
    /// seek a recording 5 seconds.
    fn shift_arrow_quick_preview(&self, (left, right): (bool, bool), (up, down): (bool, bool)) {
        let notches = |back: bool, on: bool| f64::from(i8::from(on) - i8::from(back));
        let Some(preview) = self.quick_preview() else {
            return;
        };
        if !preview.zoom.pan_notches(notches(left, right), notches(up, down)) && (left || right) {
            self.seek_quick_preview(if left { -SEEK_STEP } else { SEEK_STEP });
        }
    }

    /// Page Up and Page Down go through a document's pages (#43); else
    /// they, Home and End scroll.
    fn page_or_scroll_quick_preview(&self, key: gdk::Key) {
        let pages = matches!(
            key,
            gdk::Key::Page_Up | gdk::Key::Page_Down | gdk::Key::KP_Page_Up | gdk::Key::KP_Page_Down
        );
        if !(pages && self.step_quick_pages(matches!(key, gdk::Key::Page_Up | gdk::Key::KP_Page_Up))) {
            self.scroll_quick_preview(key);
        }
    }

    /// Copies the picture shown, as decoded, to the clipboard (the
    /// picture's "…", Copy picture).
    fn copy_quick_picture(&self) {
        if let Some(texture) = self
            .quick_preview()
            .and_then(|preview| preview.zoom.shown_texture())
        {
            self.clipboard().set_texture(&texture);
        }
    }

    /// Space inside the card: closes it, or with Settings' "Space in the
    /// enlarged preview" on playing, plays or pauses a recording.
    pub(super) fn quick_preview_space(&self) {
        let plays = self.context().settings_data().preferences.enlarged_preview_space
            == EnlargedPreviewSpace::PlaysMedia;
        let has_player = self
            .quick_preview()
            .is_some_and(|preview| preview.state.borrow().player.is_some());
        // A recording still loading would play: Space waits for it (#77).
        let recording_loads = self.quick_preview_loads()
            && self.quick_preview().is_some_and(|preview| {
                matches!(preview.state.borrow().kind, Some(Kind::Audio | Kind::Video))
            });
        if plays && recording_loads {
            return;
        }
        if plays && has_player {
            self.play_or_pause_quick_preview();
        } else {
            self.close_quick_preview();
        }
    }

    /// Whether the file shown is still loading (#77): its content's keys
    /// do nothing then.
    fn quick_preview_loads(&self) -> bool {
        self.quick_preview()
            .is_some_and(|preview| preview.state.borrow().loading)
    }

    /// Plays the recording shown, or pauses it (K, the Play/Pause key), as
    /// the bar's Play does.
    fn play_or_pause_quick_preview(&self) {
        if let Some(preview) = self.quick_preview() {
            preview.controls.play_or_pause();
        }
    }

    /// Mutes the recording shown, or lets it be heard again (M).
    fn mute_quick_preview(&self) {
        if let Some(preview) = self.quick_preview() {
            preview.controls.toggle_mute();
        }
    }

    /// Seeks the recording shown `by` microseconds (Shift+← and Shift+→,
    /// J and L), as the bar's ±10 s do.
    fn seek_quick_preview(&self, by: i64) {
        if let Some(preview) = self.quick_preview() {
            preview.controls.skip(by);
        }
    }

    /// F and F11: fills the window with the card, or not.
    fn toggle_quick_fill(&self) {
        if let Some(preview) = self.quick_preview() {
            preview.fill.set_active(!preview.fill.is_active());
        }
    }

    /// Shows the Details strip with the item's rows, or hides it.
    fn show_quick_details(&self, shown: bool) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        // It slides in, unless motion is reduced (ACC-010).
        let slide = if layer::reduces_motion(&preview.strip) {
            0
        } else {
            STRIP_SLIDE
        };
        preview.strip.set_transition_duration(slide);
        preview.strip.set_reveal_child(shown);
        preview.keep_room_under_bars();
        if shown {
            let item = preview.state.borrow().item.clone();
            if let Some(item) = item {
                self.describe_in_quick_strip(&item);
            }
        }
        preview.fit_player(self.scale_factor().max(1));
    }

    /// Puts `item`'s Details rows in the strip, while it shows.
    fn describe_in_quick_strip(&self, item: &FileItem) {
        let Some(preview) = self.quick_preview().filter(|preview| preview.details.is_active()) else {
            return;
        };
        let folder_uri = self.current_uri().unwrap_or_default();
        let rules = self.preview_rules(&folder_uri, std::slice::from_ref(item));
        let locations = self.imp().locations.borrow();
        let content = details_pane::pane_content(&PaneFacts {
            selection: std::slice::from_ref(item),
            folder_uri: &folder_uri,
            folder_item_count: 1,
            locations: &locations,
            network: &[],
            known_folders: &[],
            condensed_dates: false,
            preview_rules: rules,
            previews: crate::thumbnails::PreviewPolicy::default(),
        });
        let facts = preview.state.borrow().facts.clone();
        let entry = item.entry();
        // Its folder by the address bar's names, a recycled file's the
        // Recycle Bin.
        let shown_in = parent_location(entry.item_uri()).unwrap_or_else(|| entry.item_uri().to_owned());
        let drives = DriveCrumb::of_volumes(&self.imp().volumes.borrow());
        let folder = FolderLine {
            names: folder_names(&locations, &shown_in, &self.context().known_folders(), &drives),
            copied: locations.copied_location(&details_pane::container_of(entry)),
        };
        preview.strip_pane.describe_alone(&content, &facts, folder);
    }

    /// Whether the control with keyboard focus inside the card takes `key`
    /// itself: a button (Open, Close, a player's Play or Mute) its
    /// activation keys, a slider (a player's position or volume) its
    /// arrow, page and end keys. The card's own keys wait for them.
    fn quick_preview_control_takes(&self, key: gdk::Key) -> bool {
        let Some(card) = self.quick_preview().and_then(|preview| preview.layer.card()) else {
            return false;
        };
        let Some(focus) =
            GtkWindowExt::focus(self).filter(|focus| *focus != card && focus.is_ancestor(&card))
        else {
            return false;
        };
        let is_a = |kind: glib::Type| focus.type_().is_a(kind) || focus.ancestor(kind).is_some();
        // A popup's rows and sliders, "Open with" or the volume, keep
        // every key while it is open, Esc included, which closes the popup
        // alone; the next Esc closes the card.
        let popup = focus
            .clone()
            .downcast::<gtk::Popover>()
            .ok()
            .or_else(|| focus.ancestor(gtk::Popover::static_type()).and_downcast());
        if popup.is_some_and(|popup| popup.is_visible()) {
            return true;
        }
        // A slider merely clicked leaves the keys to the card: ← and →
        // always go to another file (owner, 2026-12-21).
        if focus.has_css_class(super::preview_controls::CLICKED) {
            self.focus_quick_content();
            return false;
        }
        // The page field takes what is typed in it, and its arrows; Esc
        // leaves it.
        if is_a(gtk::Text::static_type()) {
            return key != gdk::Key::Escape;
        }
        let activates = matches!(
            key,
            gdk::Key::Return
                | gdk::Key::KP_Enter
                | gdk::Key::ISO_Enter
                | gdk::Key::space
                | gdk::Key::KP_Space
        );
        let moves = moves_slider(key);
        let button = is_a(gtk::Button::static_type())
            || is_a(gtk::ScaleButton::static_type())
            || is_a(gtk::MenuButton::static_type());
        // The bar is one toolbar: ← → Home and End go between its buttons
        // rather than to another file (§7). So is the line over an archive's
        // list, whose rows keep the keys that move from row to row; ← → go
        // to another file from there too.
        let roves = matches!(
            key,
            gdk::Key::Left
                | gdk::Key::Right
                | gdk::Key::Home
                | gdk::Key::End
                | gdk::Key::KP_Left
                | gdk::Key::KP_Right
                | gdk::Key::KP_Home
                | gdk::Key::KP_End
        );
        let in_bar = self
            .quick_preview()
            .is_some_and(|preview| focus.is_ancestor(preview.controls.widget()));
        let list = self.quick_archive_list();
        let in_line = list.as_ref().is_some_and(ArchiveList::has_keyboard_in_line);
        if list.is_some_and(|list| list.row_takes(key)) {
            return true;
        }
        // The filmstrip's tiles take the arrows, Home, End and the pages
        // to move between them, Space to show one and Enter to open it
        // (§7, §9).
        let in_strip = self
            .quick_preview()
            .is_some_and(|preview| preview.filmstrip.has_keyboard(self));
        (in_strip && (activates || moves))
            || (button && (activates || (roves && (in_bar || in_line))))
            || (is_a(gtk::Range::static_type()) && moves)
    }

    /// The list position of the item the quick preview shows: where it was
    /// last, if it is still there, else found by its address, as files
    /// added, removed or renamed in the folder move it. `None` once it is
    /// gone.
    fn quick_preview_position(&self) -> Option<u32> {
        let (uri, known) = {
            let state = self.quick_preview()?.state.borrow();
            (
                state.item.as_ref().map(|item| item.entry().uri.clone())?,
                state.position,
            )
        };
        let model = self.folder_pane().model();
        if let Some(position) =
            known.filter(|&position| model.item(position).is_some_and(|item| item.entry().uri == uri))
        {
            return Some(position);
        }
        model.position_of_uri(&uri)
    }

    /// The pane whose document's text the keys and the menu copy: Quick
    /// preview's while it is open, else the window's.
    pub(super) fn text_pane(&self) -> DetailsPane {
        self.quick_preview()
            .filter(|preview| preview.layer.is_shown())
            .map_or_else(|| self.details_pane().clone(), |preview| preview.pane.clone())
    }

    /// The scroller of what the card shows, if any.
    fn quick_preview_scroller(&self) -> Option<gtk::ScrolledWindow> {
        self.quick_preview_shown()
    }

    /// The first widget of a kind that the card's content shows.
    fn quick_preview_shown<W: IsA<gtk::Widget>>(&self) -> Option<W> {
        let shown = self.quick_preview()?.body.visible_child()?;
        super::widget_tree::descendants::<W>(&shown)
            .into_iter()
            .find(WidgetExt::is_mapped)
    }

    /// Ctrl+C or Ctrl+Insert copies the value selected in the Details
    /// strip, else what is selected in the plain text or code shown; Ctrl+A
    /// selects all of that text; wherever the keyboard is in the card.
    /// Whether `key` was one of them.
    fn quick_text_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        let Some(command) = TextKey::of(key, modifiers) else {
            return false;
        };
        // The values take no keyboard, so the key does not reach them.
        let copies = command == TextKey::Copy;
        let value = self.quick_preview().filter(|_| copies).and_then(|preview| {
            super::widget_tree::descendants::<gtk::Label>(&preview.strip)
                .into_iter()
                .find(|value| value.is_mapped() && value.selection_bounds().is_some())
        });
        if let Some(value) = value {
            value.emit_copy_clipboard();
            return true;
        }
        let name = match command {
            TextKey::Copy => "copy",
            TextKey::SelectAll => "select-all",
        };
        self.run_quick_text_choice(name)
    }

    /// Runs the text menu's choice `name`, `copy` or `select-all`, on the
    /// table, text or code the card shows; whether it shows one.
    pub(super) fn run_quick_text_choice(&self, name: &str) -> bool {
        // The text or code shown is that of the file before while the
        // next one loads (#77).
        if self.quick_preview_loads() {
            return false;
        }
        if self
            .quick_preview_shown::<gtk::ColumnView>()
            .is_some_and(|view| table::run_choice(&view, name))
        {
            return true;
        }
        let Some(text) = self.quick_preview_shown::<gtk::TextView>() else {
            return false;
        };
        details_pane::run_text_view_choice(&text, name);
        true
    }

    /// Page Up, Page Down, Home, End, ↑ and ↓ scroll what the card shows: a
    /// long text, code, table, archive or document.
    fn scroll_quick_preview(&self, key: gdk::Key) {
        let Some(scroller) = self.quick_preview_scroller() else {
            return;
        };
        let adjustment = scroller.vadjustment();
        let page = adjustment.page_size();
        // Not laid out yet, or all of it in view: nothing scrolls.
        if page <= 0.0 || adjustment.upper() - adjustment.lower() <= page {
            return;
        }
        let line = (page / 10.0).max(24.0);
        let value = match key {
            gdk::Key::Page_Up | gdk::Key::KP_Page_Up => adjustment.value() - page,
            gdk::Key::Page_Down | gdk::Key::KP_Page_Down => adjustment.value() + page,
            gdk::Key::Up | gdk::Key::KP_Up => adjustment.value() - line,
            gdk::Key::Down | gdk::Key::KP_Down => adjustment.value() + line,
            gdk::Key::Home | gdk::Key::KP_Home => adjustment.lower(),
            _ => adjustment.upper() - page,
        };
        adjustment.set_value(value.clamp(
            adjustment.lower(),
            (adjustment.upper() - page).max(adjustment.lower()),
        ));
    }

    /// Tab and Shift+Tab while the quick preview is shown go round the
    /// card's controls, as in a dialog (ACC-004). Whether it was shown.
    pub(super) fn tab_round_quick_preview(&self, direction: gtk::DirectionType) -> bool {
        let Some(card) = self
            .quick_preview()
            .filter(|preview| preview.layer.is_shown())
            .and_then(|preview| preview.layer.card())
        else {
            return false;
        };
        if self.tab_to_quick_link(direction) {
            return true;
        }
        // The card itself takes the keyboard when it opens, so its keys
        // reach it, but it is no stop of the Tab ring: while it is
        // focusable GTK would land on it again and never reach its
        // controls.
        card.set_focusable(false);
        let inside = GtkWindowExt::focus(self).is_some_and(|focus| focus != card && focus.is_ancestor(&card));
        let moved = inside && card.child_focus(direction);
        if !moved {
            // Start again from the card's first control (its last).
            GtkWindowExt::set_focus(self, None::<&gtk::Widget>);
            if !card.child_focus(direction) {
                card.set_focusable(true);
                card.grab_focus();
            }
        }
        card.set_focusable(true);
        // Reached with Tab, the content shows where the keyboard is.
        if let Some(preview) = self.quick_preview() {
            super::widget_tree::toggle_class(&preview.body, TABBED, preview.body.is_focus());
        }
        true
    }

    /// Whether the window can show the quick preview: it has one, and it
    /// is no Open or Save dialog. Space and the menus' Quick preview both
    /// follow this.
    fn takes_quick_preview(&self) -> bool {
        self.quick_preview().is_some() && !self.is_picking()
    }

    /// Space in the file list, with no typed prefix, in Gallery or on a
    /// Recent or Favorites row of Home: opens the quick preview of the item
    /// with keyboard focus, or of Home's row selected, when Settings has it on,
    /// outside an Open or Save dialog. Whether it opened. Shift+Space never
    /// calls it: the folder view leaves it out, and Home's rows take only
    /// a plain Space.
    pub(super) fn quick_preview_with_space(&self) -> bool {
        let wanted = self.context().settings_data().preferences.space_quick_preview;
        if !wanted || !self.takes_quick_preview() {
            return false;
        }
        let pane = self.folder_pane();
        // Gallery's photos are drawn on one canvas, which knows its own.
        let focused = if self.shows_gallery() {
            pane.focused_position()
        } else {
            GtkWindowExt::focus(self).and_then(|focus| pane.owners().position_of(&focus))
        };
        if let Some(position) = focused {
            return self.open_quick_preview(position);
        }
        let home_file = self.quick_preview_home_file();
        if let Some(uri) = &home_file {
            self.quick_preview_file_at(uri, self.home_row_of(uri));
        }
        home_file.is_some()
    }

    /// Adds Quick preview, which shows the one selected item: in the
    /// folder's list, or the Recent or Favorites row selected on Home.
    pub(super) fn install_quick_preview_action(&self) {
        self.add_action_entries([
            super::actions::plain_action(WindowAction::QuickPreview, |window| {
                if let Some(position) = window.quick_preview_target() {
                    window.open_quick_preview(position);
                } else if let Some(uri) = window.quick_preview_home_file() {
                    window.quick_preview_file_at(&uri, window.home_row_of(&uri));
                }
            }),
            // The controls' level menu (#43).
            super::actions::text_action(WindowAction::QuickPreviewLevel, |window, value| {
                if let Some(preview) = window.quick_preview() {
                    preview.controls.choose_level(value);
                }
            }),
            // The header's "…" in a narrow card.
            super::actions::text_action(WindowAction::QuickPreviewMore, BrowserWindow::choose_quick_more),
        ]);
    }

    /// Shows the file at `uri`, a file of Home's Recent or Favorites or one
    /// a Markdown file links to, in the quick preview, once its type and
    /// size are read, as a double-click reads them; `invoker`, the row
    /// standing for it on Home, has the keyboard again once it closes. A
    /// file that cannot be read is said so, as Open says it.
    fn quick_preview_file_at(&self, uri: &str, invoker: Option<gtk::Widget>) {
        let file = gio::File::for_uri(uri);
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = window)]
            self,
            async move {
                let read = file
                    .query_info_future(
                        ox_core::entry::ATTRIBUTES,
                        gio::FileQueryInfoFlags::NONE,
                        glib::Priority::DEFAULT,
                    )
                    .await;
                match read {
                    Ok(info) => {
                        let item = FileItem::new(ox_core::entry::entry_from_info(&file, &info));
                        window.open_quick_preview_of(&item, invoker.as_ref());
                    }
                    Err(error) => window.show_message(error.message()),
                }
            }
        ));
    }

    /// The list position of the item Quick preview shows: the one item
    /// selected in the folder's list, where the window can show it
    /// ([`Self::takes_quick_preview`]). `None` for no item or several.
    fn quick_preview_target(&self) -> Option<u32> {
        let pane = self.folder_pane();
        if !self.takes_quick_preview() || pane.page() != Some(PanePage::Listing) {
            return None;
        }
        // The selection's size, not its positions: Ctrl+A in a large
        // folder must not list them all at each change.
        let selected = pane.model().selection().selection();
        (selected.size() == 1).then(|| selected.minimum())
    }

    /// The file of the Recent or Favorites row selected on Home, which
    /// Quick preview shows there, where the window can show it.
    fn quick_preview_home_file(&self) -> Option<String> {
        self.takes_quick_preview()
            .then(|| self.selected_home_file())
            .flatten()
    }

    /// Enables Quick preview while it has an item to show.
    pub(super) fn update_quick_preview_action(&self) {
        let enabled = self.quick_preview_target().is_some() || self.quick_preview_home_file().is_some();
        self.set_action_enabled(WindowAction::QuickPreview, enabled);
    }

    /// Whether the menus offer Quick preview: Settings' "Show Quick
    /// preview in menus" and the app's own commands are on, which Pure
    /// Windows mode turns off, and the window is no Open or Save dialog.
    /// The command itself works either way.
    pub(super) fn offers_quick_preview(&self) -> bool {
        let preferences = &self.context().settings_data().preferences;
        preferences.quick_preview_in_menus && preferences.own_menu_commands && !self.is_picking()
    }

    /// Whether Settings' "Show thumbnails in network folders" off keeps
    /// Quick preview from reading the file or ZIP at `uri`: it is on a
    /// share, a phone or a camera (VIEW-058).
    pub(super) fn withholds_preview_at(&self, uri: &str) -> bool {
        let rules = self.preview_rules(uri, &[]);
        rules.remote && !rules.remote_previews
    }

    /// Whether the menus offer Quick preview for `entry`
    /// ([`Self::offers_quick_preview`]). In the Recycle Bin and inside a
    /// ZIP opened like a folder, only for a file it shows more of than
    /// its icon, read through a stand-in, a ZIP's member only of a type
    /// Open copies out (ARC-006): not for a folder or a ZIP itself (the
    /// owner's decision, 2026-12-20), nor inside a ZIP on a share while
    /// Settings withholds its previews ([`Self::withholds_preview_at`]).
    pub(super) fn offers_quick_preview_of(&self, entry: &ox_core::entry::Entry) -> bool {
        let place = stand_in_place(&entry.uri);
        if let Some(StandIn::Member(inside)) = &place {
            if self.withholds_preview_at(&inside.archive_uri) {
                return false;
            }
        }
        self.offers_quick_preview() && (place.is_none() || item_has_preview(entry))
    }

    /// Whether the folder's "…" offers Quick preview: as the menus offer
    /// it ([`Self::offers_quick_preview`]), and in the Recycle Bin or a
    /// ZIP not while the one item selected is one it shows no more of
    /// than its icon ([`Self::offers_quick_preview_of`]); grayed for none
    /// or several.
    pub(super) fn more_menu_offers_quick_preview(&self) -> bool {
        let selected = self.folder_pane().model().selection().selection();
        if selected.size() != 1 {
            return self.offers_quick_preview();
        }
        self.folder_pane()
            .model()
            .item(selected.minimum())
            .is_some_and(|item| self.offers_quick_preview_of(item.entry()))
    }

    /// Quick preview's row in the classic menus of the Recycle Bin and a
    /// ZIP's items, `items` the selected ones, judged by the first; it
    /// shows no key, as those menus show none.
    pub(super) fn quick_preview_row_for(&self, items: &[FileItem]) -> Option<MenuEntry> {
        let first = items.first()?;
        self.offers_quick_preview_of(first.entry())
            .then(|| super::context_menu::quick_preview_row(None, items.len() == 1))
    }

    /// The key the menus show beside Quick preview: Space, while Settings'
    /// "Press Space to quick-preview files" makes it open the preview.
    pub(super) fn quick_preview_shortcut(&self) -> Option<NamedKey> {
        self.context()
            .settings_data()
            .preferences
            .space_quick_preview
            .then_some(NamedKey::Space)
    }

    /// Opens the quick preview of the item at `position` in the list.
    /// Whether there was one.
    pub(super) fn open_quick_preview(&self, position: u32) -> bool {
        let Some(item) = self.folder_pane().model().item(position) else {
            return false;
        };
        self.open_quick_preview_of(&item, None)
    }

    /// Opens the quick preview of `item`, wherever it is in the list, or
    /// out of it: the item the Preview or Details pane shows (#40), also
    /// the one under the pointer, a Recent files row or a search result.
    /// When `item` is one of several selected items, ← and → go through
    /// those alone. `invoker`, the pane's Expand button, has the keyboard
    /// again once it closes, unless the user stepped to another item.
    /// Whether it opened.
    pub(super) fn open_quick_preview_of(&self, item: &FileItem, invoker: Option<&gtk::Widget>) -> bool {
        let Some(preview) = self.quick_preview() else {
            return false;
        };
        let model = self.folder_pane().model();
        let uri = item.entry().uri.clone();
        let selected: Vec<String> = model
            .selected_items()
            .iter()
            .map(|selected| selected.entry().uri.clone())
            .collect();
        let steps = (selected.len() > 1)
            .then_some(selected)
            .filter(|steps| steps.contains(&uri));
        let position = model.position_of_uri(&uri);
        let active = self.imp().session.borrow().active_id();
        {
            let mut state = preview.state.borrow_mut();
            state.place = Some((active, self.current_uri()));
            state.step_index = 0;
            state.placed = false;
            state.in_selection = steps.is_some();
            state.invoker = invoker.map(ObjectExt::downgrade);
            state.stepped = false;
        }
        self.reset_typeahead();
        // The items ← and →, ‹ and › and the filmstrip go through.
        let pane = self.folder_pane();
        let preferences = self.context().settings_data().preferences;
        preview.filmstrip.follow(
            Some(model.selection()),
            filmstrip::Scope {
                steps: steps.map(|steps| steps.into_iter().collect()),
                only_previewable: preferences.quick_preview_only_previewable,
                shown: Some(uri.clone()),
            },
            filmstrip::Thumbnails {
                previews: pane.owners().previews(),
                view_icon: match pane.view() {
                    FolderView::Icons(size) => Some(size.pixels()),
                    _ => None,
                },
            },
            model.grouping().map(|_| model.group_titles()),
        );
        preview.filmstrip.describe(&self.quick_filmstrip_description());
        preview.show_only_previewable(preferences.quick_preview_only_previewable);
        // The card plays recordings itself: the pane's auto-play waits.
        self.details_pane().hold_auto_play_for_viewer(true);
        preview.layer.set_shown(true);
        self.show_quick_bars_at_first();
        self.watch_quick_place();
        self.show_quick_preview_item(position, item);
        // The content takes the keyboard, as Peek's does, so the card's
        // keys reach it and no header button is pressed by a second Space.
        self.focus_quick_content();
        true
    }

    /// Puts the keyboard on the content, or else on the card, as Quick
    /// preview opens or shows another file: no border is drawn round it,
    /// which only Tab shows (owner, 2026-12-21).
    fn focus_quick_content(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        preview.body.remove_css_class(TABBED);
        if !preview.body.grab_focus() {
            if let Some(card) = preview.layer.card() {
                card.grab_focus();
            }
        }
    }

    /// Whether the quick preview is shown: the items behind it take no
    /// keys, as behind a dialog.
    pub(super) fn shows_quick_preview(&self) -> bool {
        self.quick_preview()
            .is_some_and(|preview| preview.layer.is_shown())
    }

    /// Lets go of the pane's player shown larger: it goes on in the pane,
    /// at the pane's size again, when the pane still plays it and played
    /// it before the card did; else it pauses.
    fn let_go_of_quick_player(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let (borrowed, started_paused) = {
            let state = preview.state.borrow();
            (
                state.player.clone().filter(|_| state.borrowed),
                state.started_paused,
            )
        };
        let Some(player) = borrowed else {
            return;
        };
        let pane_keeps = self
            .details_pane()
            .player_of(&player.source())
            .is_some_and(|kept| kept == player);
        if (started_paused || !pane_keeps) && player.is_playing() {
            player.pause();
        }
        player.scale_back();
    }

    /// Closes the quick preview, stops what it reads or plays, and gives
    /// keyboard focus back to what opened it: the pane's Expand button, or
    /// the item it showed; once the user stepped to another item, that
    /// item in the list.
    pub(super) fn close_quick_preview(&self) {
        let Some(preview) = self.quick_preview().filter(|preview| preview.layer.is_shown()) else {
            return;
        };
        self.let_go_of_quick_player();
        preview.stop();
        preview.loading.cancel();
        preview.hold.end();
        {
            let mut state = preview.state.borrow_mut();
            state.loading = false;
            state.pending_tools = None;
            state.content = None;
        }
        preview.preload.close();
        preview.left_archives.take();
        details_pane::forget_kept_pages();
        self.unwatch_quick_place();
        self.details_pane().hold_auto_play_for_viewer(false);
        preview.pane.set_visible(false);
        preview.layer.set_shown(false);
        let position = self.quick_preview_position();
        let (invoker, stepped) = {
            let mut state = preview.state.borrow_mut();
            state.item = None;
            state.kind = None;
            state.shows = None;
            state.place = None;
            state.position = None;
            state.forget_picture();
            state.in_selection = false;
            state.member_copy = None;
            (state.invoker.take(), std::mem::take(&mut state.stepped))
        };
        preview.zoom.clear_target();
        preview.zoom.set_subject(None);
        preview.chrome.stop_waiting();
        preview.layer.set_cursor(None);
        self.refresh_quick_chrome();
        while let Some(child) = preview.room.first_child() {
            preview.room.remove(&child);
        }
        preview.controls.show_tools(Tools::None, None);
        preview.filmstrip.follow(
            None,
            filmstrip::Scope::default(),
            filmstrip::Thumbnails::default(),
            None,
        );
        self.show_quick_filmstrip();
        let invoker = invoker
            .and_then(|invoker| invoker.upgrade())
            .filter(|invoker| !stepped && invoker.is_mapped());
        if let Some(invoker) = invoker {
            if invoker.grab_focus() {
                return;
            }
        }
        // The card had the keyboard: it goes back to the list, on the item
        // shown last, and the selection stays as it is.
        let pane = self.folder_pane();
        pane.focus_view();
        if let Some(position) = position.filter(|&position| position < pane.model().n_items()) {
            pane.reveal(position);
        }
    }

    /// Closes the quick preview when the window shows another tab or
    /// folder than the one it was opened in.
    pub(super) fn keep_quick_preview_in_place(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let place = preview.state.borrow().place.clone();
        let Some((tab, folder)) = place else {
            return;
        };
        let active = self.imp().session.borrow().active_id();
        if active != tab || self.current_uri() != folder {
            self.close_quick_preview();
        }
    }

    /// Where the item shown is among the items ← and → go through, from 0,
    /// and how many there are: the filmstrip's items ([`filmstrip::Scope`]),
    /// the whole list or the selected items it was opened on. An item
    /// deleted or renamed since it showed is where it was last, so a step
    /// goes to its neighbours; `None` for an item never among them.
    pub(super) fn quick_preview_place(&self) -> Option<(usize, usize)> {
        let preview = self.quick_preview()?;
        let items = preview.filmstrip.model();
        let count = usize::try_from(items.n_items()).ok()?;
        let mut state = preview.state.borrow_mut();
        let shown = state.item.as_ref()?.entry().uri.clone();
        let is_shown = |index: usize| {
            u32::try_from(index)
                .ok()
                .and_then(|index| items.item(index))
                .and_downcast::<FileItem>()
                .is_some_and(|item| item.entry().uri == shown)
        };
        // Where it was last, else found again: files added or removed
        // before it since it showed have moved it.
        let found = if is_shown(state.step_index) {
            Some(state.step_index)
        } else {
            (0..count).find(|&index| is_shown(index))
        };
        if let Some(index) = found {
            state.step_index = index;
            state.placed = true;
            return Some((index, count));
        }
        // Counted where it was, as a selected item deleted is.
        state.placed.then(|| (state.step_index.min(count), count + 1))
    }

    /// Where the item shown was among the items ← and → go through, when
    /// it is there no longer: deleted or renamed since it showed. The
    /// items from there on were after it.
    fn quick_preview_gone_from(&self) -> Option<usize> {
        let preview = self.quick_preview()?;
        let (index, count) = self.quick_preview_place()?;
        let items = preview.filmstrip.model().n_items();
        (usize::try_from(items).ok()? < count).then_some(index)
    }

    /// Says where the item shown is, "n of m", in the controls and the
    /// card's description, as it is now.
    fn show_quick_place(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let place = self.quick_preview_place();
        preview
            .controls
            .set_position(place.map(|(index, count)| (index + 1, count)));
        // ‹ and › name the items they go to.
        let name_at = |index: Option<usize>| {
            index
                .and_then(|index| self.quick_preview_item_at(index))
                .map(|(_, item)| item.entry().name.clone())
        };
        let (previous, next) = place.map_or((None, None), |(index, count)| {
            (
                name_at(index.checked_sub(1)),
                name_at(Some(index + 1).filter(|next| *next < count)),
            )
        });
        preview
            .controls
            .set_neighbour_names(previous.as_deref(), next.as_deref());
        preview.place_label.set_text(
            &place
                .filter(|(_, count)| *count > 1)
                .map(|(index, count)| place_words(index, count))
                .unwrap_or_default(),
        );
        let mut description = preview.state.borrow().subtitle.clone();
        if let Some((index, count)) = place {
            description = format!("{description}, {}", place_words(index, count));
        }
        preview
            .layer
            .update_property(&[gtk::accessible::Property::Description(&description)]);
        // The filmstrip marks the item shown and brings it to the middle;
        // the filter shows with several files (#42).
        let current = place
            .filter(|(_, count)| usize::try_from(preview.filmstrip.model().n_items()).ok() == Some(*count))
            .and_then(|(index, _)| u32::try_from(index).ok());
        preview
            .filmstrip
            .show_current(current, preview.state.borrow().stepped);
        let several = preview.filmstrip.unfiltered_count() > 1;
        let holds = preview.header_fold.holds.get();
        preview
            .header_fold
            .holds
            .set(header_fold::Holds { several, ..holds });
        preview.fit_header(None);
        self.show_quick_filmstrip();
    }

    /// Where the filmstrip's items are, for screen readers: "Items in
    /// {folder}", "Selected items" or "Search results".
    fn quick_filmstrip_description(&self) -> String {
        let Some(preview) = self.quick_preview() else {
            return String::new();
        };
        if preview.state.borrow().in_selection {
            return gettext("Selected items");
        }
        if self.is_searching() {
            return gettext("Search results");
        }
        let folder = self
            .current_uri()
            .map(|uri| self.imp().locations.borrow().title_for(&uri))
            .unwrap_or_default();
        ox_core::i18n::format_message("Items in {folder}", &[("folder", folder.as_str())])
    }

    /// Has "n of m" follow the files added to and removed from the list
    /// while the card is open, once they settle.
    fn watch_quick_place(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        self.unwatch_quick_place();
        let selection = self.folder_pane().model().selection().clone();
        let window = self.downgrade();
        let handler = selection.connect_items_changed(move |_, _, removed, added| {
            if removed == added {
                return;
            }
            let Some(window) = window.upgrade() else {
                return;
            };
            let Some(preview) = window.quick_preview() else {
                return;
            };
            if preview.state.borrow().place_refresh.is_some() {
                return;
            }
            let later = window.downgrade();
            let source = glib::idle_add_local_once(move || {
                let Some(window) = later.upgrade() else {
                    return;
                };
                if let Some(preview) = window.quick_preview() {
                    preview.state.borrow_mut().place_refresh = None;
                }
                if window.shows_quick_preview() {
                    window.show_quick_place();
                }
            });
            preview.state.borrow_mut().place_refresh = Some(source);
        });
        preview.state.borrow_mut().place_watch = Some((selection, handler));
    }

    /// Stops [`Self::watch_quick_place`].
    fn unwatch_quick_place(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let (watch, refresh) = {
            let mut state = preview.state.borrow_mut();
            (state.place_watch.take(), state.place_refresh.take())
        };
        if let Some((selection, handler)) = watch {
            selection.disconnect(handler);
        }
        if let Some(refresh) = refresh {
            refresh.remove();
        }
    }

    /// The item at `index` among those ← and → go through
    /// ([`Self::quick_preview_place`]), with its list position.
    fn quick_preview_item_at(&self, index: usize) -> Option<(u32, FileItem)> {
        let preview = self.quick_preview()?;
        // Past the item shown, gone from them, they are one fewer.
        let index = match self.quick_preview_gone_from() {
            Some(was) if index > was => index - 1,
            _ => index,
        };
        let item = preview
            .filmstrip
            .model()
            .item(u32::try_from(index).ok()?)
            .and_downcast::<FileItem>()?;
        let position = self.folder_pane().model().position_of_uri(&item.entry().uri)?;
        Some((position, item))
    }

    /// Shows the item at `index` among those ← and → go through: in the
    /// whole list, selecting it there as the list's own arrows do; among
    /// several selected items, keeping the selection as it is. The one
    /// place each step goes through, ← and →, ‹ and ›, and the filmstrip
    /// (#42).
    pub(super) fn show_quick_preview_at(&self, index: usize) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let Some((position, item)) = self.quick_preview_item_at(index) else {
            return;
        };
        self.note_quick_step();
        let in_selection = {
            let mut state = preview.state.borrow_mut();
            preview.preload.note_step(state.step_index, index);
            state.stepped = true;
            state.step_index = index;
            state.in_selection
        };
        // A step from ‹ or › keeps the keyboard there, so a second Enter
        // steps again rather than opening the file.
        let on_bar = self.focused_quick_control();
        let in_strip = preview.filmstrip.has_keyboard(self);
        if in_selection {
            self.folder_pane().scroll_into_view(position);
        } else {
            self.folder_pane().select_and_reveal(position);
        }
        self.show_quick_preview_item(Some(position), &item);
        // Not on a control the other file has not: the page field.
        match on_bar.filter(WidgetExt::is_mapped) {
            Some(control) => {
                // At either end its button is disabled: the other one
                // takes the keyboard.
                if !control.is_sensitive() {
                    self.keep_keyboard_on_quick_controls();
                }
            }
            // A step from the filmstrip keeps the keyboard on its tiles.
            None if in_strip => {}
            None => self.focus_quick_content(),
        }
        // Said to screen readers: "photo.jpg, JPEG image, 3 of 12"; not
        // from the filmstrip, whose list already reads the tile (§7).
        let place = self.quick_preview_place();
        let entry = item.entry();
        let mut words = format!("{}, {}", entry.name, entry.type_label);
        if let Some((index, count)) = place {
            words = format!("{words}, {}", place_words(index, count));
        }
        if !preview.filmstrip.has_keyboard(self) {
            crate::announcement::announce(
                &preview.layer,
                &words,
                gtk::AccessibleAnnouncementPriority::Medium,
            );
        }
        preview.state.borrow_mut().announced = words;
    }

    /// The bar's control with the keyboard, if it has it.
    fn focused_quick_control(&self) -> Option<gtk::Widget> {
        let preview = self.quick_preview()?;
        GtkWindowExt::focus(self).filter(|focus| focus.is_ancestor(preview.controls.widget()))
    }

    /// Puts the keyboard on the step button that can still be pressed, or
    /// on the content when neither can.
    fn keep_keyboard_on_quick_controls(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let (previous, next) = preview.controls.step_buttons();
        let target = [next, previous]
            .into_iter()
            .find(|button| button.is_sensitive() && button.is_visible());
        let took = target.is_some_and(|button| preview.controls.focus_tool(&button));
        if !took {
            self.focus_quick_content();
        }
    }

    /// Shows the item `by` places after the one shown (before, when
    /// negative); at either end nothing changes.
    fn step_quick_preview(&self, by: i32) {
        let Some((index, count)) = self.quick_preview_place() else {
            return;
        };
        let Some(next) = index
            .checked_add_signed(isize::try_from(by).unwrap_or_default())
            .filter(|&next| next < count)
        else {
            return;
        };
        self.show_quick_preview_at(next);
    }

    /// Calls `changed` each time the quick preview shows another item.
    pub(super) fn connect_quick_preview_current(&self, changed: impl Fn(&BrowserWindow) + 'static) {
        if let Some(preview) = self.quick_preview() {
            preview.current_changed.borrow_mut().push(Rc::new(changed));
        }
    }

    /// Opens the item shown, as Enter in the list does, and closes the
    /// quick preview; a file of Home's Recent or Favorites, or one a
    /// Markdown file links to, in no list, as a row of Home opens it. An
    /// item removed since it was shown is not opened, nor whatever took its
    /// place.
    pub(super) fn open_quick_previewed(&self) {
        let position = self.quick_preview_position();
        let unlisted = self.quick_preview().and_then(|preview| {
            let uri = preview.state.borrow().item.as_ref()?.entry().uri.clone();
            let is_linked = preview.linked.borrow().as_ref() == Some(&uri);
            (is_linked || self.home_row_of(&uri).is_some()).then_some(uri)
        });
        self.close_quick_preview();
        if let Some(position) = position {
            self.activate_item(position);
        } else if let Some(uri) = unlisted {
            self.open_item_at(&uri);
        }
    }

    /// Reads the code shown again, in the colors text previews have now
    /// (VIEW-070): its colors are chosen when it is read. Nothing else
    /// shown needs it, as CSS draws the rest.
    pub(super) fn reread_quick_preview_code(&self) {
        let Some(preview) = self.quick_preview().filter(|preview| preview.layer.is_shown()) else {
            return;
        };
        let shown = {
            let state = preview.state.borrow();
            match (&state.kind, &state.item) {
                (Some(Kind::Code(_)), Some(item)) => Some((state.position, item.clone())),
                _ => None,
            }
        };
        if let Some((position, item)) = shown {
            self.show_quick_preview_item(position, &item);
        }
    }

    /// Shows `item`, at `position` in the list if it is there: its header
    /// at once, its contents once it has stayed [`SETTLE`]; a picture the
    /// Preview or Details pane shows, and a recording it plays, at once.
    #[expect(clippy::too_many_lines, reason = "one arm for each kind of file")]
    fn show_quick_preview_item(&self, position: Option<u32>, item: &FileItem) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        // Only files with a preview keep the item shown among the items.
        preview
            .filmstrip
            .set_shown(&item.entry().uri, item_has_preview(item.entry()));
        let item = &read_through_trash(item);
        self.let_go_of_quick_player();
        preview.stop();
        self.preload_after_step(item);
        let entry = item.entry();
        let folder_uri = self.current_uri().unwrap_or_default();
        let rules = self.preview_rules(&folder_uri, std::slice::from_ref(item));
        let target = entry.meta.recent_target.as_deref().unwrap_or(&entry.uri);
        let withheld = !rules.remote_previews && (rules.remote || is_smb_location(target));
        let kind = kind::kind_of(entry, withheld);
        let mut facts = facts_to_read(&kind);
        let file_line = if entry.is_dir {
            entry.type_label.clone()
        } else {
            let size = ox_core::format::size_text(entry.size);
            let line = format!("{} · {size}", entry.type_label);
            facts.push((SIZE, size));
            line
        };
        // Each item starts unzoomed.
        preview.zoom.set_subject(Some(&entry.uri));
        preview.art.set_art(item.art(), HEADER_ICON);
        preview.title.set_text(&entry.name);
        // A trashed file and a ZIP's member are read through a stand-in,
        // which no application should open in their place.
        let holds = preview.header_fold.holds.get();
        preview.header_fold.holds.set(header_fold::Holds {
            open_with: !entry.is_dir && stand_in_place(&entry.uri).is_none(),
            ..holds
        });
        let generation = {
            let mut state = preview.state.borrow_mut();
            state.position = position;
            if state
                .item
                .as_ref()
                .is_none_or(|shown| shown.entry().uri != entry.uri)
            {
                state.placed = false;
            }
            state.item = Some(item.clone());
            state.kind = Some(kind.clone());
            state.file_line = file_line;
            state.length.clear();
            state.detail.clear();
            state.song = None;
            state.facts = facts;
            // A ZIP member's copy goes once another item shows.
            if state
                .member_copy
                .as_ref()
                .is_some_and(|copy| copy.member_uri != entry.uri)
            {
                state.member_copy = None;
            }
            state.generation
        };
        preview.show_subtitle();
        // The dialog is named by the file, and described by its type, size
        // and place among the files ← and → go through.
        // "n of m" and the filmstrip follow through `current_changed`.
        preview
            .layer
            .update_property(&[gtk::accessible::Property::Label(&entry.name)]);
        self.describe_in_quick_strip(item);
        let listeners = preview.current_changed.borrow().clone();
        for changed in &listeners {
            changed(self);
        }
        let step = preview.step_to(&entry.uri);
        if let Some(inside) = member_to_copy(entry) {
            // A ZIP on a share is not read with network previews off, as
            // the files beside it are not (VIEW-058).
            if self.withholds_preview_at(&inside.archive_uri) {
                preview.show_icon(item.art(), Some("No preview available."));
                return;
            }
            if let Step::To(until) = step {
                self.start_quick_loading(item, &Kind::Other, until);
            }
            self.read_quick_member(generation, position, item, inside, !rules.remote_previews);
            return;
        }
        if kind == Kind::Pane {
            self.show_in_preview_pane(item, rules, step);
            return;
        }
        match kind {
            Kind::Folder => preview.show_icon(item.art(), None),
            Kind::Withheld | Kind::Other => preview.show_icon(item.art(), Some("No preview available.")),
            Kind::OnlineOnly => self.show_quick_online_only(generation, position, item),
            Kind::Picture if self.show_kept_quick_picture(generation, item, rules) => {}
            _ => {
                let shown = self.show_from_pane(&kind, item, target);
                let is_listed = kind == Kind::Archive
                    && (shown || self.keeps_archive_list(generation, step, item, !rules.remote_previews));
                if let (false, false, Step::To(until)) = (shown, is_listed, step) {
                    self.start_quick_loading(item, &kind, until);
                }
                if preview.state.borrow().borrowed || is_listed {
                    // The pane's playback or list, shown larger, or the
                    // list still there: nothing to read.
                    return;
                }
                let item = item.clone();
                let local_only = !rules.remote_previews;
                self.once_settled(move |window| {
                    window.read_quick_preview(generation, &item, &kind, local_only);
                });
            }
        }
    }

    /// Starts the loading view of `item`, of `kind`, read into the room
    /// (#77): it takes the place of the content shown `until` the hold
    /// ends ([`QuickPreview::step_to`]), or at once; the bar of the
    /// content stays until then.
    fn start_quick_loading(&self, item: &FileItem, kind: &Kind, until: Option<std::time::Instant>) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let entry = item.entry();
        let tools = match kind {
            Kind::Picture => Tools::Picture,
            Kind::Video => Tools::Video,
            Kind::Audio => Tools::Media,
            Kind::Code(_) => Tools::Text,
            Kind::Table(_) => Tools::Table,
            _ => Tools::None,
        };
        let placement = match kind {
            Kind::Picture => Some(preview_loading::Placement::Picture { margin: 0, own: None }),
            Kind::Video => Some(preview_loading::Placement::Video),
            _ => None,
        };
        {
            let mut state = preview.state.borrow_mut();
            state.loading = true;
            state.pending_tools = Some(tools);
        }
        preview.loading.begin(
            preview_loading::Subject {
                art: item.art(),
                thumbnail: None,
            },
            until,
        );
        if let Some(placement) = placement {
            let modified = entry.modified.and_then(|seconds| u64::try_from(seconds).ok());
            preview.loading.look_up_thumbnail(&entry.uri, modified, placement);
        }
        // A song's page as it will be: its cover or icon, and its title.
        if *kind == Kind::Audio {
            let song = AudioCard::large(item.art(), &entry.name);
            song.show_cover(thumbnail_request(self.folder_pane().owners().previews(), entry));
            preview.loading.show_card(song.widget());
        }
    }

    /// Runs `read` at once after a pause, or once the item shown has
    /// stayed [`SETTLE`] while steps follow one another, so stepping
    /// through a folder reads only the item it stops on
    /// ([`wait_before_reading`]); showing another item first stops it.
    fn once_settled(&self, read: impl FnOnce(&BrowserWindow) + 'static) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let window = self.downgrade();
        let settle = wait_before_reading(&preview.last_step, preview.layer.is_mapped());
        #[cfg(test)]
        let settle = settle + READ_LATER.get();
        let timer = glib::timeout_add_local_once(settle, move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            if let Some(preview) = window.quick_preview() {
                preview.state.borrow_mut().timer = None;
            }
            read(&window);
        });
        preview.state.borrow_mut().timer = Some(timer);
    }

    /// Copies, once `item` has stayed [`SETTLE`], the member of a ZIP
    /// opened like a folder it is, `inside`, to a private read-only copy,
    /// as Open makes one (ARC-006), then shows `item`, at `position`, as
    /// that copy, the item of `generation`; the copy goes once another
    /// item shows ([`MemberCopy`]). Without one, its icon and "No preview
    /// available.": with `local_only` (network previews off) a ZIP on a
    /// network file system, or kept online only, is not read, as no file
    /// there is; a password-protected member is not asked about: Open
    /// asks for its password.
    fn read_quick_member(
        &self,
        generation: u64,
        position: Option<u32>,
        item: &FileItem,
        inside: ox_core::location::ArchiveLocation,
        local_only: bool,
    ) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let cancellation = ox_core::transfer::Cancellation::new();
        preview.state.borrow_mut().cancellable = Some(cancellation.cancellable().clone());
        let item = item.clone();
        self.once_settled(move |window| {
            let window = window.downgrade();
            glib::spawn_future_local(async move {
                // `withholds_preview_at` judged the ZIP by its address and
                // the mounts the app knows; one on a network file system
                // reached through another path, such as `GVfs`'s FUSE
                // export, passes it, so its file system is asked now, as
                // for any file read with network previews off. No test
                // has such a mount.
                let readable = !local_only || readable_path(inside.archive_uri.clone(), true).await.is_ok();
                let copy = if readable {
                    crate::archive_view::archive_browser()
                        .preview_member_in_background(inside.archive_uri, inside.member, cancellation)
                        .await
                        .ok()
                        .map(|copy| MemberCopy {
                            member_uri: item.entry().uri.clone(),
                            copy,
                        })
                } else {
                    None
                };
                // A copy no longer shown goes here.
                let Some(window) = still_showing(&window, generation) else {
                    return;
                };
                let Some(preview) = window.quick_preview() else {
                    return;
                };
                match copy {
                    Some(copy) => {
                        let mut entry = item.entry().clone();
                        entry.meta.recent_target = Some(copy.copy.uri());
                        preview.state.borrow_mut().member_copy = Some(copy);
                        window.show_quick_preview_item(position, &FileItem::new(entry));
                    }
                    None => preview.show_icon(item.art(), Some("No preview available.")),
                }
            });
        });
    }

    /// Shows at once what the Preview or Details pane already has of
    /// `item`, whose file is at `target`: the recording it plays, which
    /// goes on playing larger, or the picture it decoded, until the
    /// larger one is. Whether there was such a thing.
    fn show_from_pane(&self, kind: &Kind, item: &FileItem, target: &str) -> bool {
        let pane = self.details_pane();
        match kind {
            Kind::Video | Kind::Audio => match pane.player_of(target) {
                Some(player) => {
                    self.show_quick_stream(&player, *kind == Kind::Video, item, true);
                    true
                }
                None => false,
            },
            Kind::Picture => {
                let entry = item.entry();
                let seen = pane.picture_of(&entry.uri).or_else(|| pane.picture_of(target));
                if let Some((texture, own_width)) = &seen {
                    self.put_quick_picture(texture, *own_width);
                }
                seen.is_some()
            }
            // Enlarged by the pane's button, in the folder open there.
            Kind::Archive => {
                let state = self.quick_preview().map(|preview| preview.state.borrow());
                let from_pane = state.is_some_and(|state| state.invoker.is_some() && !state.stepped);
                let list = pane.archive_list_of(target).filter(|_| from_pane);
                if let Some(list) = &list {
                    self.show_quick_archive(list.read().clone(), &list.folder());
                }
                list.is_some()
            }
            _ => false,
        }
    }

    /// Shows `item`, at `position` if it is in the list, a file a cloud
    /// client keeps online only, as the item of `generation`: its icon,
    /// "Available when online" and "Download and preview", which downloads
    /// it and shows its preview. Nothing of it is read before (DEV-016).
    fn show_quick_online_only(&self, generation: u64, position: Option<u32>, item: &FileItem) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let window = self.downgrade();
        let start = move || {
            let window = window.upgrade()?;
            let preview = window
                .quick_preview()
                .filter(|preview| preview.is_current(generation))?;
            let cancellable = gio::Cancellable::new();
            preview.state.borrow_mut().cancellable = Some(cancellable.clone());
            Some(cancellable)
        };
        let window = self.downgrade();
        let shown = item.clone();
        // Showing another item stops waiting for it; the client may still
        // finish the download.
        let downloaded = move |ok| {
            let window = still_showing(&window, generation)?;
            if ok {
                window.show_quick_preview_item(position, &shown);
            }
            Some(window)
        };
        let column = crate::online_only::download_page(
            item.art(),
            item.entry().item_uri().to_owned(),
            "quick-preview-note",
            -1,
            start,
            downloaded,
        );
        column.set_hexpand(true);
        column.set_vexpand(true);
        preview.fill_room(&column, Shows::OnlineOnly);
        preview.add_detail(&gettext(crate::online_only::ONLINE_ONLY));
        preview.controls.show_tools(Tools::None, None);
    }

    /// Shows `item`, the item of `generation`, which was not read: a file
    /// kept online only waits for "Download and preview", even when its
    /// row said nothing of it; another says "No preview available.".
    fn show_quick_unread(&self, generation: u64, item: &FileItem, unread: Unread) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let position = preview.state.borrow().position;
        if unread == Unread::OnlineOnly {
            preview.state.borrow_mut().kind = Some(Kind::OnlineOnly);
            self.show_quick_online_only(generation, position, item);
        } else {
            preview.show_icon(item.art(), Some("No preview available."));
        }
    }

    /// What the card's pane shows of `item`, read as `rules` say.
    fn quick_pane_content(
        &self,
        item: &FileItem,
        mut rules: details_pane::PreviewRules,
    ) -> details_pane::PaneContent {
        // The panes' setting is not the card's.
        if let Some(preview) = self.quick_preview() {
            rules.markdown_formatted = preview.controls.formats_markdown();
        }
        let folder_uri = self.current_uri().unwrap_or_default();
        let locations = self.imp().locations.borrow();
        details_pane::pane_content(&PaneFacts {
            selection: std::slice::from_ref(item),
            folder_uri: &folder_uri,
            folder_item_count: 1,
            locations: &locations,
            network: &[],
            known_folders: &[],
            condensed_dates: false,
            preview_rules: rules,
            // The card shows the Preview pane's page, never a thumbnail.
            previews: crate::thumbnails::PreviewPolicy::default(),
        })
    }

    /// Shows `item` in the Preview pane's own page: its text, rich text,
    /// PDF pages or office document, read and limited as the pane reads
    /// them, with the controls of a text or a document.
    fn show_in_preview_pane(&self, item: &FileItem, rules: details_pane::PreviewRules, step: Step) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let content = self.quick_pane_content(item, rules);
        let tools = match content.page {
            details_pane::PreviewPage::Text(_)
            | details_pane::PreviewPage::Markdown(_)
            | details_pane::PreviewPage::RichText(_) => Tools::Text,
            details_pane::PreviewPage::Pdf(_) | details_pane::PreviewPage::Document(..) => Tools::Document,
            _ => Tools::None,
        };
        // The content of the file before stays a moment while this one
        // loads, in the room or the pane (#77); a step back keeps it.
        let until = match step {
            Step::Back => None,
            Step::To(until) => until,
        };
        preview.pane.hold_next_loading_until(NextHold::Until(until));
        preview
            .controls
            .show_markdown(details_pane::is_markdown(&item.entry().name));
        // Two pages and Fit page hold for every document until changed.
        let (two_pages, fit_page) = preview.controls.page_layout();
        preview.pane.set_page_layout(two_pages, fit_page);
        {
            let mut state = preview.state.borrow_mut();
            state.shows = Some(Shows::Pane);
            // A Markdown file too large to format is a text.
            state.plain_text = matches!(
                content.page,
                details_pane::PreviewPage::Text(_) | details_pane::PreviewPage::Markdown(_)
            );
            state.pending_tools = Some(tools);
            state.loading = true;
            state.pane_pages = tools == Tools::Document;
        }
        // Given while hidden, the page is read once the pane shows, with
        // the hold: a pane hidden has let go of its page, so it would show
        // its loading view at once.
        preview.pane.set_content(&content);
        preview.pane.set_visible(true);
        preview.pane.hold_next_loading_until(NextHold::Own);
        if matches!(
            content.page,
            details_pane::PreviewPage::Pdf(_) | details_pane::PreviewPage::Document(..)
        ) && preview.pane.document_page().is_none()
        {
            preview.add_fact(PAGES, UNKNOWN.to_owned());
        }
        let loading = preview.pane.is_loading();
        if !loading || preview.pane.loading_shows() {
            preview.show_pane_body();
        }
        if !loading {
            preview.note_pane_content();
            preview.finish_loading(false);
        } else if preview.pane.loading_shows() {
            self.show_quick_loading_bar();
        }
        if matches!(content.page, details_pane::PreviewPage::OnlineOnly(_)) {
            preview.add_detail(&gettext(crate::online_only::ONLINE_ONLY));
        }
        self.wrap_quick_preview_lines();
        self.show_quick_page();
    }

    /// Counts a plain text's lines in the caption once the pane has read
    /// it, as code's are (V1's Text board).
    fn show_quick_text_caption(&self, text: &str) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let plain = {
            let state = preview.state.borrow();
            state.shows == Some(Shows::Pane) && state.plain_text
        };
        if plain {
            self.show_quick_caption(&code::caption(text));
        }
    }

    /// Shows `caption`, a text's, in the bar.
    fn show_quick_caption(&self, caption: &str) {
        if let Some(preview) = self.quick_preview() {
            preview.controls.set_caption(caption);
            preview.add_detail(code::ENCODING);
        }
    }

    /// Says which of a document's pages is in view: "Page n of m". The
    /// keyboard goes from a page control that hides to the content, and
    /// from one that is disabled to the bar's Tab stop.
    fn show_quick_page(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let on_bar = self.focused_quick_control();
        let page = preview.pane.document_page();
        preview.controls.set_page(page);
        self.keep_quick_keyboard(on_bar, true);
        // The pages are counted as they are drawn.
        if let Some(count) = page.and_then(|(_, count)| u64::try_from(count).ok()) {
            let pages = ox_core::i18n::ngettext("{count} page", "{count} pages", count)
                .replace("{count}", &ox_core::format::group_digits(count));
            if preview.state.borrow().detail != pages {
                preview.add_detail(&pages);
                preview.add_fact(PAGES, ox_core::format::group_digits(count));
            }
        }
    }

    /// Wraps the lines of the text or code shown, or lets them run on, as
    /// "Wrap lines" says: a text wraps and code runs on until the user
    /// chooses; the choice holds for every item and is saved.
    fn wrap_quick_preview_lines(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let (shows, chosen) = {
            let state = preview.state.borrow();
            (state.shows, state.wrap)
        };
        let wrapped = match shows {
            Some(Shows::Code) => chosen.unwrap_or(false),
            Some(Shows::Pane) => chosen.unwrap_or(true),
            _ => return,
        };
        let toggle = preview.controls.wrap();
        if toggle.is_active() != wrapped {
            preview.state.borrow_mut().syncing_wrap = true;
            toggle.set_active(wrapped);
            preview.state.borrow_mut().syncing_wrap = false;
        }
        if shows == Some(Shows::Pane) {
            preview.pane.set_text_wrapped(wrapped);
            return;
        }
        let code = super::widget_tree::descendants::<gtk::TextView>(&preview.room)
            .into_iter()
            .find(|view| view.has_css_class("quick-preview-code"));
        if let Some(code) = code {
            code.set_wrap_mode(if wrapped {
                gtk::WrapMode::WordChar
            } else {
                gtk::WrapMode::None
            });
        }
    }

    /// Reads `item`, of `kind`, off the main thread and shows it if it is
    /// still the item of `generation`.
    #[expect(clippy::too_many_lines, reason = "one arm for each kind of file")]
    fn read_quick_preview(&self, generation: u64, item: &FileItem, kind: &Kind, local_only: bool) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        if !preview.is_current(generation) {
            return;
        }
        let cancellable = gio::Cancellable::new();
        preview.state.borrow_mut().cancellable = Some(cancellable.clone());
        let entry = item.entry().clone();
        let uri = entry
            .meta
            .recent_target
            .clone()
            .unwrap_or_else(|| entry.uri.clone());
        let art = item.art();
        let kind = kind.clone();
        let weak = self.downgrade();
        let item = item.clone();
        // A picture the decoder refuses is asked of the thumbnailer only as
        // the folder views' preview settings allow (online only, network,
        // types), as the views ask theirs.
        let previews = self.folder_pane().owners().previews();
        glib::spawn_future_local(async move {
            let still = |window: &glib::WeakRef<BrowserWindow>| still_showing(window, generation);
            if kind == Kind::Archive {
                let read = read_archive(uri, local_only, &cancellable).await;
                let Some(window) = still(&weak) else {
                    return;
                };
                match read {
                    Ok(read) => window.show_quick_archive(read, ""),
                    Err(Unlisted::OnlineOnly) => {
                        window.show_quick_unread(generation, &item, Unread::OnlineOnly);
                    }
                    Err(Unlisted::Failed(reason)) => {
                        if let Some(preview) = window.quick_preview() {
                            preview.say_no_list(art, reason);
                        }
                    }
                }
                return;
            }
            let path = match readable_path(uri.clone(), local_only).await {
                Ok(path) => path,
                Err(unread) => {
                    if let Some(window) = still(&weak) {
                        window.show_quick_unread(generation, &item, unread);
                    }
                    return;
                }
            };
            let Some(window) = still(&weak) else {
                return;
            };
            let Some(preview) = window.quick_preview() else {
                return;
            };
            // A player fills the body to its edges.
            let margin = if matches!(kind, Kind::Video | Kind::Audio) {
                0
            } else {
                MARGIN
            };
            let (width, height) = preview.room_size(margin);
            let scale = window.scale_factor().max(1);
            match kind {
                Kind::Picture => {
                    let edge = window.quick_picture_edge(preview);
                    preview.preload.note_card_reads(true);
                    let request = PictureRead {
                        path,
                        local_only,
                        art,
                        edge,
                        previews,
                    };
                    read_quick_picture(weak, generation, &entry, request, cancellable).await;
                }
                Kind::Video | Kind::Audio => {
                    window.show_quick_player(
                        &path,
                        &uri,
                        kind == Kind::Video,
                        &item,
                        (width * scale, height * scale),
                    );
                }
                Kind::Code(key) => {
                    // Black on white, as the Preview pane shows code,
                    // while text previews are (VIEW-070).
                    let dark = preview.is_dark() && !window.text_previews_are_paper();
                    let reading = cancellable.clone();
                    let read = gio::spawn_blocking(move || code::read_code(&path, &key, dark, &reading))
                        .await
                        .ok()
                        .flatten();
                    if let Some(window) = still(&weak) {
                        window.show_quick_code(read, art);
                    }
                }
                Kind::Table(delimiter) => {
                    let reading = cancellable.clone();
                    let read = gio::spawn_blocking(move || table::read_table(&path, delimiter, &reading))
                        .await
                        .ok()
                        .flatten();
                    if let Some(window) = still(&weak) {
                        window.show_quick_table(read, art);
                    }
                }
                Kind::Font => {
                    let colour = preview.text_colour();
                    let reading = cancellable.clone();
                    let read = gio::spawn_blocking(move || {
                        font::read_specimen(&path, width, scale, colour, &reading)
                    })
                    .await
                    .ok()
                    .flatten();
                    if let Some(window) = still(&weak) {
                        window.show_quick_font(read, art, scale);
                    }
                }
                Kind::Folder
                | Kind::Withheld
                | Kind::Other
                | Kind::Pane
                | Kind::Archive
                | Kind::OnlineOnly => {}
            }
        });
    }

    /// Shows `texture`, the picture read for the card, of an image
    /// `own_width` pixels wide (0 unknown); `size`, its own as shown,
    /// joins the subtitle. The pane's decode shown meanwhile gives way to
    /// it in place, laid out as before.
    fn show_quick_picture(&self, texture: &gdk::Texture, own_width: i32, size: Option<(i32, i32)>) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        // Only the item's own picture, never the one of the item before
        // still shown while this one loads (#77).
        let meanwhile = preview.shows_own(Shows::Picture);
        if meanwhile {
            preview.content_shown(Shows::Picture);
            let fits = !preview.controls.knows_natural_size();
            preview.zoom.replace_picture(texture, own_width, fits);
        } else {
            self.put_quick_picture(texture, own_width);
        }
        preview.controls.set_natural_size(own_width, size);
        if let Some((width, height)) = size {
            let size = crate::properties::dimensions_text(width, height);
            preview.add_detail(&size);
            preview.add_fact(DIMENSIONS, size);
        }
    }

    /// Shows `texture`, the picture read from `path` to fit `edge` device
    /// pixels, of an image `own_width` pixels wide upright and `size` as
    /// the file has it, and keeps where it was read from for a sharper one
    /// when zoomed.
    fn show_read_quick_picture(
        &self,
        texture: &gdk::Texture,
        own_width: i32,
        size: (i32, i32),
        path: PathBuf,
        local_only: bool,
        edge: i32,
    ) {
        self.show_quick_picture(texture, own_width, Some(size));
        if let Some(preview) = self.quick_preview() {
            preview.state.borrow_mut().picture_source = Some(PictureSource {
                path,
                local_only,
                fitted: edge,
                drawn: edge,
            });
            // Zoomed while the pane's decode showed.
            self.sharpen_quick_picture(preview.zoom.level());
        }
    }

    /// The device pixels the card reads a picture to fit: its room's
    /// longer side.
    fn quick_picture_edge(&self, preview: &QuickPreview) -> i32 {
        let (width, height) = preview.room_size(MARGIN);
        width.max(height) * self.scale_factor().max(1)
    }

    /// Shows the picture of `item` read ahead to fit the room
    /// ([`preload`]), if it is kept, at once: nothing is read then, unless
    /// the file, checked right after, is no longer the one read.
    fn show_kept_quick_picture(
        &self,
        generation: u64,
        item: &FileItem,
        rules: details_pane::PreviewRules,
    ) -> bool {
        let Some(preview) = self.quick_preview() else {
            return false;
        };
        let details_pane::PreviewPage::Picture(file) = self.quick_pane_content(item, rules).page else {
            return false;
        };
        let edge = self.quick_picture_edge(preview);
        let Some(kept) = details_pane::kept_picture(&file, edge) else {
            return false;
        };
        let (path, version) = (kept.path.clone(), kept.version);
        self.show_read_quick_picture(
            &kept.texture,
            kept.own_width,
            kept.size,
            kept.path,
            file.local_only,
            edge,
        );
        self.check_quick_file(
            generation,
            item,
            Kind::Picture,
            file.local_only,
            (path, version),
            move || details_pane::forget_kept(&file),
        );
        true
    }

    /// Checks the file of `item`, of `kind`, the item of `generation`,
    /// whose content was shown from memory, right after, as a document's
    /// kept pages are: a file that is no longer the `path` and version
    /// read, even with its size and time kept, or one that can no longer be
    /// read, is `forget`-ten and read anew, as the card reads it.
    fn check_quick_file(
        &self,
        generation: u64,
        item: &FileItem,
        kind: Kind,
        local_only: bool,
        (path, version): (PathBuf, Option<crate::thumbnails::documents::Version>),
        forget: impl FnOnce() + 'static,
    ) {
        let (weak, item) = (self.downgrade(), item.clone());
        glib::spawn_future_local(async move {
            let now = gio::spawn_blocking(move || details_pane::may_draw(&path, local_only))
                .await
                .ok()
                .flatten();
            if now.is_some() && now == version {
                return;
            }
            forget();
            if let Some(window) = still_showing(&weak, generation) {
                window.read_quick_preview(generation, &item, &kind, local_only);
            }
        });
    }

    /// Puts `texture` in the room, as large as it allows and never larger
    /// than the image, `own_width` pixels wide (0: than the texture), is.
    fn put_quick_picture(&self, texture: &gdk::Texture, own_width: i32) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let picture = quick_picture(texture, own_width);
        preview.fill_room(&picture, Shows::Picture);
        preview
            .zoom
            .show(preview_zoom::Target::picture(&picture), preview_zoom::PICTURES);
        preview.controls.show_tools(Tools::Picture, None);
        preview.controls.set_natural_size(own_width, None);
        // Its level of its own size is known once it is laid out.
        let window = self.downgrade();
        glib::timeout_add_local_once(Duration::from_millis(100), move || {
            if let Some(preview) = window.upgrade().as_ref().and_then(BrowserWindow::quick_preview) {
                preview.controls.refresh_zoom();
            }
        });
    }

    /// Plays the recording at `path`, which the app's file operations know
    /// as `source`, in a player process of its own, within `size` device
    /// pixels; one that fails shows its icon.
    fn show_quick_player(
        &self,
        path: &Path,
        source: &str,
        is_video: bool,
        item: &FileItem,
        size: (i32, i32),
    ) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let kind = if is_video {
            crate::media_player::Kind::Video
        } else {
            crate::media_player::Kind::Audio
        };
        let pixels = |side: i32| u32::try_from(side.max(1)).unwrap_or(1);
        let stream =
            crate::media_player::PlayerStream::new(path, source, kind, pixels(size.0), pixels(size.1));
        if stream.error().is_some() {
            preview.show_icon(item.art(), Some("No preview available."));
            return;
        }
        self.show_quick_stream(&stream, is_video, item, false);
    }

    /// Reads what the recording `item`, of `generation`, says of itself, as
    /// the panes' rows are read: a video's size for the header and the
    /// Details strip, a song's title, artists and album.
    fn read_quick_recording(&self, generation: u64, item: &FileItem, is_video: bool) {
        let entry = item.entry();
        let uri = entry
            .meta
            .recent_target
            .clone()
            .unwrap_or_else(|| entry.uri.clone());
        let size = entry.size;
        let kind = if is_video {
            MediaKind::Video
        } else {
            MediaKind::Audio
        };
        let Some(reader) = self.quick_preview().map(|preview| preview.reader.clone()) else {
            return;
        };
        let weak = self.downgrade();
        glib::spawn_future_local(async move {
            let details = media_details::read_in_reader(&uri, kind, size, &reader).await;
            let Some((details, window)) = details.zip(still_showing(&weak, generation)) else {
                return;
            };
            let Some(preview) = window.quick_preview() else {
                return;
            };
            if let (Some(width), Some(height)) = (details.frame_width, details.frame_height) {
                let size = crate::properties::dimensions_text(width, height);
                preview.add_detail(&size);
                preview.add_fact(FRAME_SIZE, size);
            }
            let song = preview.state.borrow().song.clone();
            if let Some(song) = song {
                song.set_texts(
                    details.title.as_deref(),
                    details.artists.as_deref(),
                    details.album.as_deref(),
                );
            }
        });
    }

    /// Puts the player of `stream` in the room: its video, or `item`'s
    /// song card with its cover, with the bar's controls for it.
    fn put_quick_player(
        &self,
        preview: &QuickPreview,
        stream: &crate::media_player::PlayerStream,
        is_video: bool,
        item: &FileItem,
    ) {
        if is_video {
            let video = self.quick_video(stream);
            preview.fill_room(&video, Shows::Player);
            preview
                .controls
                .show_tools(Tools::Video, Some(stream.upcast_ref::<gtk::MediaStream>()));
        } else {
            let song = AudioCard::large(item.art(), &item.entry().name);
            song.show_cover(thumbnail_request(
                self.folder_pane().owners().previews(),
                item.entry(),
            ));
            preview.fill_room(song.widget(), Shows::Player);
            preview.state.borrow_mut().song = Some(song);
            preview
                .controls
                .show_tools(Tools::Media, Some(stream.upcast_ref::<gtk::MediaStream>()));
        }
    }

    /// Shows `item`, `stream`'s recording: a video in GTK's player, audio
    /// as its cover, title, artists and album. The pane's own player
    /// (`borrowed`) goes on as it was, at the same moment, its frames now
    /// scaled to the room; a player of the card's own starts playing, as a
    /// previewer's does.
    fn show_quick_stream(
        &self,
        stream: &crate::media_player::PlayerStream,
        is_video: bool,
        item: &FileItem,
        borrowed: bool,
    ) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let art = item.art();
        self.put_quick_player(preview, stream, is_video, item);
        let generation = {
            let mut state = preview.state.borrow_mut();
            state.player = Some(stream.clone());
            state.borrowed = borrowed;
            state.generation
        };
        self.read_quick_recording(generation, item, is_video);
        if borrowed {
            preview.fit_player(self.scale_factor().max(1));
            if stream.is_prepared() && stream.duration() > 0 {
                preview.add_length(stream.duration());
            }
        }
        // Paused, the controls show and stay; playing, they may rest.
        let mut handlers = Vec::new();
        let window = self.downgrade();
        handlers.push(stream.connect_playing_notify(move |stream| {
            if let Some(window) = window.upgrade() {
                // Paused, the pointer shows again at once.
                if !stream.is_playing() {
                    window.show_quick_pointer();
                }
                window.refresh_quick_chrome();
            }
        }));
        if is_video {
            let progress = preview.progress.downgrade();
            handlers.push(stream.connect_timestamp_notify(move |_| {
                if let Some(progress) = progress.upgrade().filter(WidgetExt::is_visible) {
                    progress.queue_resize();
                }
            }));
        }
        let window = self.downgrade();
        handlers.push(stream.connect_prepared_notify(move |stream| {
            let Some(window) = window.upgrade() else {
                return;
            };
            let Some(preview) = window
                .quick_preview()
                .filter(|preview| preview.is_current(generation))
            else {
                return;
            };
            let micros = stream.duration();
            if stream.is_prepared() && micros > 0 {
                preview.add_length(micros);
            }
        }));
        let window = self.downgrade();
        let gone = move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            let Some(preview) = window
                .quick_preview()
                .filter(|preview| preview.is_current(generation))
            else {
                return;
            };
            // Let go of as when another item shows.
            preview.stop();
            preview.show_icon(art, Some("No preview available."));
        };
        let on_error = gone.clone();
        handlers.push(stream.connect_error_notify(move |stream| {
            if stream.error().is_some() {
                on_error();
            }
        }));
        // The app is about to change the file: its player stopped.
        handlers.push(stream.connect_local("released", false, move |_| {
            gone();
            None
        }));
        if borrowed {
            handlers.push(self.replay_when_ended(stream, generation));
        }
        // The user asked to see it: it plays, as a previewer's does, also
        // the pane's own player that was paused (#40), until the card lets
        // go of it.
        let started = !stream.is_playing();
        {
            let mut state = preview.state.borrow_mut();
            state.player_handlers = handlers;
            state.started_paused = started && borrowed;
        }
        if started {
            stream.play();
        }
    }

    /// A video's picture on `stream`, fitted to the room, or at its own
    /// size centred (1:1), clipped by the room (`gtk::Picture` and the
    /// bar's own controls, in place of `gtk::Video`, #43). A click plays
    /// or pauses it; a double-click fills the window, or leaves it.
    fn quick_video(&self, stream: &crate::media_player::PlayerStream) -> gtk::ScrolledWindow {
        let picture = gtk::Picture::builder()
            .paintable(stream)
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(true)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .css_classes(["quick-preview-video"])
            .build();
        picture.update_property(&[gtk::accessible::Property::Label(&gettext("Preview"))]);
        // The room clips a video larger than it, with no scroll bars,
        // kept centred.
        let room = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::External)
            .child(&picture)
            .hexpand(true)
            .vexpand(true)
            .css_classes(["quick-preview-video-room"])
            .build();
        for scrolling in [room.hadjustment(), room.vadjustment()] {
            scrolling.connect_changed(|scrolling| {
                let middle = (scrolling.upper() - scrolling.page_size()).max(0.0) / 2.0;
                if (scrolling.value() - middle).abs() > 0.5 {
                    scrolling.set_value(middle);
                }
            });
        }
        // As the pane's preview takes a click (`details_pane/enlarge.rs`):
        // the first click plays or pauses; a second, within the
        // double-click time, plays or pauses back and fills the window.
        let click = gtk::GestureClick::new();
        click.connect_released(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |gesture, presses, _, _| {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                window.play_or_pause_quick_preview();
                if presses == 2 {
                    window.toggle_quick_fill();
                }
            }
        ));
        picture.add_controller(click);
        room
    }

    /// Has the card play the recording of `generation` itself once the
    /// pane ends its player `stream`, which the card shows, as when the
    /// pane reads its file again, rather than keep a still frame.
    fn replay_when_ended(
        &self,
        stream: &crate::media_player::PlayerStream,
        generation: u64,
    ) -> glib::SignalHandlerId {
        let window = self.downgrade();
        let ended = stream.downgrade();
        stream.connect_local("stopped", false, move |_| {
            let (window, ended) = (window.clone(), ended.clone());
            glib::idle_add_local_once(move || {
                if let (Some(window), Some(ended)) = (window.upgrade(), ended.upgrade()) {
                    window.replay_quick_recording(generation, &ended);
                }
            });
            None
        })
    }

    /// Shows the recording of `generation` again, with a player of the
    /// card's own, after the pane ended its player, `ended`, the card
    /// showed: unless another item, or another player, shows by now.
    fn replay_quick_recording(&self, generation: u64, ended: &crate::media_player::PlayerStream) {
        let Some(preview) = self
            .quick_preview()
            .filter(|preview| preview.is_current(generation) && preview.layer.is_shown())
        else {
            return;
        };
        let (item, position) = {
            let state = preview.state.borrow();
            if !state.borrowed || state.player.as_ref() != Some(ended) {
                return;
            }
            (state.item.clone(), state.position)
        };
        if let Some(item) = item {
            self.show_quick_preview_item(position, &item);
        }
    }

    /// Shows coloured code, or the icon when it was no text.
    fn show_quick_code(&self, code: Option<code::Coloured>, art: Art) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let Some(code) = code else {
            preview.show_icon(art, Some("No preview available."));
            return;
        };
        let buffer = gtk::TextBuffer::new(None);
        buffer.set_text(&code.text);
        tag_code(&buffer, &code.runs);
        let view = gtk::TextView::builder()
            .buffer(&buffer)
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk::WrapMode::None)
            .css_classes(["quick-preview-code"])
            .build();
        view.update_property(&[gtk::accessible::Property::Label(&gettext("Preview"))]);
        details_pane::offer_text_menu(
            &view,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || window.focus_quick_content()
            ),
        );
        // Its letters zoom, by a tag over the whole code (VIEW-078).
        let zoom_tag = gtk::TextTag::builder().scale(1.0).build();
        buffer.tag_table().add(&zoom_tag);
        buffer.apply_tag(&zoom_tag, &buffer.start_iter(), &buffer.end_iter());
        let scroller = gtk::ScrolledWindow::builder()
            .child(&view)
            .hexpand(true)
            .vexpand(true)
            .build();
        preview.fill_room(&scroller, Shows::Code);
        preview
            .zoom
            .show(preview_zoom::Target::text(&view, &zoom_tag), preview_zoom::TEXT);
        preview.controls.show_tools(Tools::Text, None);
        preview.controls.set_caption(&code::caption(&code.text));
        preview.add_detail(&format!("{} · {}", code.syntax, code::ENCODING));
        self.wrap_quick_preview_lines();
    }

    /// Shows a table, or the icon when it could not be read.
    fn show_quick_table(&self, read: Option<table::Table>, art: Art) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let Some(read) = read.filter(|read| !read.rows.is_empty()) else {
            preview.show_icon(art, Some("No preview available."));
            return;
        };
        let rows = u64::try_from(read.rows.len()).unwrap_or(u64::MAX);
        let mut detail = ox_core::i18n::ngettext("{count} row", "{count} rows", rows)
            .replace("{count}", &ox_core::format::group_digits(rows));
        if read.truncated {
            detail = ox_core::i18n::format_message("First {rows}", &[("rows", &detail)]);
        }
        // A press on a cell leaves the keyboard with the content, as one on
        // a document's text does.
        let view = table::table_view(
            read,
            preview.controls.table_fits_window(),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || window.focus_quick_content()
            ),
        );
        preview.fill_room(&view, Shows::Table);
        preview.controls.show_tools(Tools::Table, None);
        preview.add_detail(&detail);
    }

    /// Shows a font's specimen, or the icon when it is no font.
    fn show_quick_font(&self, specimen: Option<font::Specimen>, art: Art, scale: i32) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let Some(specimen) = specimen else {
            preview.show_icon(art, Some("No preview available."));
            return;
        };
        let (Ok(width), Ok(height)) = (i32::try_from(specimen.width), i32::try_from(specimen.height)) else {
            return;
        };
        let texture = gdk::MemoryTexture::new(
            width,
            height,
            gdk::MemoryFormat::R8g8b8a8Premultiplied,
            &glib::Bytes::from_owned(specimen.pixels),
            usize::try_from(specimen.width).unwrap_or(0) * 4,
        );
        let picture = gtk::Picture::builder()
            .paintable(&texture)
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(false)
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Start)
            .width_request(width / scale.max(1))
            .height_request(height / scale.max(1))
            .css_classes(["quick-preview-scrolled"])
            .build();
        picture.update_property(&[gtk::accessible::Property::Label(&specimen.name)]);
        let scroller = gtk::ScrolledWindow::builder()
            .child(&picture)
            .hexpand(true)
            .vexpand(true)
            .build();
        preview.fill_room(&scroller, Shows::Font);
        preview.controls.show_tools(Tools::None, None);
        preview.add_detail(&specimen.name);
    }

    /// Shows what an archive holds, from its folder `folder` on (#93).
    fn show_quick_archive(&self, read: ReadArchive, folder: &str) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let (width, _) = preview.room_size(0);
        let list = ArchiveList::new(read, folder, width, false);
        preview.fill_room(&list, Shows::Archive);
        preview.controls.show_tools(Tools::None, None);
    }

    /// Whether `step`, back to the archive `item`, the item of
    /// `generation`, keeps its list, folder and all: the list still shown,
    /// or the one left for the file between, as when that showed at once
    /// (#78). It is read anew if the archive, checked right after, is no
    /// longer the one read; one with no path to check is always.
    fn keeps_archive_list(&self, generation: u64, step: Step, item: &FileItem, local_only: bool) -> bool {
        let Some(preview) = self.quick_preview() else {
            return false;
        };
        let list = if matches!(step, Step::Back) {
            self.quick_archive_list()
        } else {
            let mut left = preview.left_archives.borrow_mut();
            let kept = left.iter().position(|left| left.uri == item.entry().uri);
            kept.map(|kept| left.remove(kept).list)
        };
        let Some((list, (path, version))) = list.and_then(|list| {
            let file = list.read().file.clone()?;
            Some((list, file))
        }) else {
            return false;
        };
        if matches!(step, Step::To(_)) {
            preview.fill_room(&list, Shows::Archive);
            preview.controls.show_tools(Tools::None, None);
        }
        self.check_quick_file(
            generation,
            item,
            Kind::Archive,
            local_only,
            (path, Some(version)),
            || {},
        );
        true
    }

    /// The archive's list the card shows, if it shows one.
    pub(super) fn quick_archive_list(&self) -> Option<ArchiveList> {
        self.quick_preview_shown()
    }

    /// The mouse's Back button goes up a folder of the archive the card
    /// shows, if it shows one.
    pub(super) fn quick_archive_up(&self) {
        if let Some(list) = self.quick_archive_list() {
            list.go_up();
        }
    }

    /// The name of the item the quick preview shows, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_name(&self) -> Option<String> {
        let preview = self.quick_preview()?;
        let state = preview.state.borrow();
        state.item.as_ref().map(|item| item.entry().name.clone())
    }

    /// What the quick preview chose to show, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_kind(&self) -> Option<&'static str> {
        let preview = self.quick_preview()?;
        let state = preview.state.borrow();
        state.kind.as_ref().map(Kind::name)
    }

    /// What the quick preview's body shows now, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_shows(&self) -> Option<Shows> {
        self.quick_preview()?.state.borrow().shows
    }

    /// The words and the button of the quick preview's page of a file
    /// kept online only, while it shows one, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_online_only(&self) -> Option<(String, gtk::Button)> {
        let preview = self.quick_preview()?;
        if preview.state.borrow().shows != Some(Shows::OnlineOnly) {
            return None;
        }
        let column = preview.room.first_child()?;
        let note = super::widget_tree::descendants::<gtk::Label>(&column)
            .into_iter()
            .next()?;
        let button = super::widget_tree::descendants::<gtk::Button>(&column)
            .into_iter()
            .next()?;
        Some((note.text().to_string(), button))
    }

    /// The note under the icon the quick preview shows, such as "No
    /// preview available.", for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_note(&self) -> Option<String> {
        let preview = self.quick_preview()?;
        if preview.state.borrow().shows != Some(Shows::Icon) {
            return None;
        }
        if preview.loading.has_failed() {
            return Some(preview.loading.shows().2);
        }
        super::widget_tree::descendants::<gtk::Label>(&preview.room)
            .into_iter()
            .find(|label| label.has_css_class("quick-preview-note"))
            .map(|label| label.text().to_string())
    }

    /// The private copy the ZIP member shown is read from, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_copy(&self) -> Option<PathBuf> {
        let preview = self.quick_preview()?;
        let state = preview.state.borrow();
        state.member_copy.as_ref().map(|copy| copy.copy.path.clone())
    }

    /// The song's texts in the quick preview and whether its cover shows,
    /// for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_song(&self) -> Option<(Vec<String>, bool)> {
        let preview = self.quick_preview()?;
        let state = preview.state.borrow();
        state.song.as_ref().map(AudioCard::shown)
    }

    /// Fill window's progress line, for tests.
    #[cfg(test)]
    pub(super) fn quick_progress_line(&self) -> Option<gtk::Box> {
        self.quick_preview().map(QuickPreview::progress_line)
    }

    /// The quick preview's subtitle, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_subtitle(&self) -> String {
        self.quick_preview()
            .map(|preview| preview.subtitle.text().to_string())
            .unwrap_or_default()
    }

    /// The Preview pane inside the quick preview, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_pane(&self) -> Option<DetailsPane> {
        self.quick_preview().map(|preview| preview.pane.clone())
    }

    /// Whether the keyboard is in the quick preview's card, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_has_focus(&self) -> bool {
        let Some(card) = self.quick_preview().and_then(|preview| preview.layer.card()) else {
            return false;
        };
        GtkWindowExt::focus(self).is_some_and(|focus| focus == card || focus.is_ancestor(&card))
    }

    /// The quick preview's Close button, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_close_button(&self) -> Option<gtk::Button> {
        self.quick_preview().map(|preview| preview.close.clone())
    }

    /// Lets the controls floating in Fill window rest now, as they do
    /// after a while, if they may, for tests; whether they float and
    /// whether they hid.
    #[cfg(test)]
    pub(super) fn rest_quick_controls_now(&self) -> (bool, bool) {
        let Some(preview) = self.quick_preview() else {
            return (false, false);
        };
        preview.chrome.stop_waiting();
        self.refresh_quick_chrome();
        let bar = preview.controls.widget();
        (
            bar.parent().as_ref() == Some(preview.stage.upcast_ref()),
            bar.has_css_class("idle"),
        )
    }

    /// Fill window's title bar and the pins of the controls and the title
    /// bar, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_chrome(&self) -> Option<(gtk::Box, gtk::ToggleButton, gtk::ToggleButton)> {
        let preview = self.quick_preview()?;
        let (controls_pin, title_pin) = preview.pins();
        Some((preview.header.clone(), controls_pin, title_pin))
    }

    /// Whether Fill window's controls glide, and the pointer's name over
    /// the card (`"none"` hidden), for tests.
    #[cfg(test)]
    pub(super) fn quick_motion_of_test(&self) -> Option<(bool, Option<String>)> {
        let preview = self.quick_preview()?;
        Some((preview.controls_glide(), preview.pointer_name()))
    }

    /// Where Fill window's controls go, for tests.
    #[cfg(test)]
    pub(super) fn quick_controls_place(&self) -> Option<(i32, i32, i32, i32)> {
        self.quick_preview()?.controls_place()
    }

    /// The video's picture, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_video(&self) -> Option<gtk::Picture> {
        let preview = self.quick_preview()?;
        super::widget_tree::descendants::<gtk::Picture>(&preview.room)
            .into_iter()
            .find(|picture| picture.has_css_class("quick-preview-video"))
    }

    /// The zoom of the quick preview's picture and code, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_zoom(&self) -> Option<Zoom> {
        self.quick_preview().map(|preview| preview.zoom.clone())
    }

    /// The longest side the picture shown was first decoded at, the size
    /// of the picture drawn now, and whether a larger decode is under
    /// way, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_sharpening(&self) -> Option<(i32, (i32, i32), bool)> {
        let preview = self.quick_preview()?;
        let state = preview.state.borrow();
        let drawn = preview
            .room
            .first_child()
            .and_downcast::<gtk::Picture>()
            .and_then(|picture| picture.paintable())
            .and_downcast::<ZoomPaintable>()?
            .drawn_size()?;
        Some((
            state.picture_source.as_ref()?.fitted,
            drawn,
            state.sharpening.is_some(),
        ))
    }

    /// The quick preview's room, which reads the zoom gestures, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_room(&self) -> Option<gtk::Widget> {
        self.quick_preview().map(|preview| preview.room.clone().upcast())
    }

    /// The quick preview's layer, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_layer(&self) -> Option<QuickPreviewLayer> {
        self.quick_preview().map(|preview| preview.layer.clone())
    }
    /// How far what the card shows is scrolled down, and how far it goes,
    /// for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_scrolled(&self) -> Option<(f64, f64)> {
        let down = self.quick_preview_scroller()?.vadjustment();
        Some((down.value(), down.upper() - down.page_size()))
    }

    /// Whether the file shown loads, and the room's loading view, for
    /// tests.
    #[cfg(test)]
    pub(super) fn quick_preview_loading(&self) -> Option<(bool, LoadingView)> {
        self.quick_preview()
            .map(|preview| (preview.state.borrow().loading, preview.loading.clone()))
    }

    /// Whether the border round the content is drawn, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_ring(&self) -> bool {
        self.quick_preview().is_some_and(|preview| {
            preview.body.has_css_class(TABBED) && preview.body.is_focus() && self.gets_focus_visible()
        })
    }

    /// The quick preview's header buttons and toggles, for tests: Open,
    /// Open with, Details and Fill window.
    #[cfg(test)]
    pub(super) fn quick_preview_header(
        &self,
    ) -> Option<(gtk::Button, gtk::MenuButton, gtk::ToggleButton, gtk::ToggleButton)> {
        self.quick_preview().map(|preview| {
            (
                preview.open.clone(),
                preview.open_with.clone(),
                preview.details.clone(),
                preview.fill.clone(),
            )
        })
    }

    /// Whether the Details strip shows, and its rows' pane, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_strip(&self) -> Option<(bool, DetailsPane)> {
        self.quick_preview()
            .map(|preview| (preview.strip.reveals_child(), preview.strip_pane.clone()))
    }

    /// The quick preview's body, which takes the keyboard as it opens, for
    /// tests.
    #[cfg(test)]
    pub(super) fn quick_preview_body(&self) -> Option<gtk::Stack> {
        self.quick_preview().map(|preview| preview.body.clone())
    }

    /// The controls under the quick preview, for tests.
    #[cfg(test)]
    pub(super) fn with_quick_preview_controls<T>(
        &self,
        read: impl FnOnce(&PreviewControls) -> T,
    ) -> Option<T> {
        self.quick_preview().map(|preview| read(&preview.controls))
    }

    /// What the filmstrip's list is described as, for tests.
    #[cfg(test)]
    pub(super) fn quick_filmstrip_described(&self) -> String {
        self.quick_filmstrip_description()
    }

    /// The title bar's "Show filmstrip", for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_strip_toggle(&self) -> Option<gtk::ToggleButton> {
        self.quick_preview().map(|preview| preview.strip_toggle.clone())
    }

    /// The title bar's "Show only files with a preview", for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_only_previewable(&self) -> Option<gtk::ToggleButton> {
        self.quick_preview()
            .map(|preview| preview.only_previewable.clone())
    }

    /// The player the quick preview shows, and whether it is the pane's,
    /// for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_player_of_test(&self) -> Option<(crate::media_player::PlayerStream, bool)> {
        let preview = self.quick_preview()?;
        let state = preview.state.borrow();
        state.player.clone().map(|player| (player, state.borrowed))
    }

    /// The picture the quick preview shows, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_texture(&self) -> Option<gdk::Texture> {
        self.quick_preview()?.zoom.shown_texture()
    }

    /// What was last said to screen readers on a step, for tests.
    #[cfg(test)]
    pub(super) fn quick_preview_announced(&self) -> String {
        self.quick_preview()
            .map(|preview| preview.state.borrow().announced.clone())
            .unwrap_or_default()
    }
}

/// A picture as large as the room allows and never larger than the image
/// it is of, `own_width` pixels wide (0: than `texture`).
fn quick_picture(texture: &gdk::Texture, own_width: i32) -> gtk::Picture {
    let picture = gtk::Picture::builder()
        .paintable(&ZoomPaintable::with_own_width(texture, own_width))
        .content_fit(gtk::ContentFit::ScaleDown)
        .can_shrink(true)
        .hexpand(true)
        .vexpand(true)
        .css_classes(["quick-preview-picture"])
        .build();
    picture.update_property(&[gtk::accessible::Property::Label(&gettext("Preview"))]);
    picture
}

/// The rows of the card's "Open with" for `item`: the applications the
/// right-click menu lists, then `None`, "Choose another app".
fn open_with_rows(item: &FileItem) -> Vec<Option<crate::integration::ApplicationChoice>> {
    let entry = item.entry();
    let uri = entry.meta.recent_target.as_deref().unwrap_or(&entry.uri);
    let mut rows: Vec<Option<crate::integration::ApplicationChoice>> = crate::integration::menu_applications(
        uri,
        entry.content_type.as_deref(),
        entry.is_dir,
        MENU_APPLICATIONS,
    )
    .into_iter()
    .map(Some)
    .collect();
    rows.push(None);
    rows
}

/// What "Open with" calls `choice` ([`open_with_rows`]).
fn open_with_label(choice: Option<&crate::integration::ApplicationChoice>) -> String {
    choice.map_or_else(|| gettext("Choose another app"), |app| app.name.clone())
}

/// Puts `choices` ([`open_with_rows`]) in "Open with"'s `list`: a row per
/// application, then, after a divider, "Choose another app".
fn fill_open_with(list: &gtk::ListBox, choices: &[Option<crate::integration::ApplicationChoice>]) {
    list.remove_all();
    for choice in choices {
        let row = super::preview_controls::small_menu_row(&open_with_label(choice.as_ref()));
        if choice.is_none() && choices.len() > 1 {
            row.add_css_class(super::preview_controls::AFTER_DIVIDER);
        }
        list.append(&row);
    }
    list.invalidate_headers();
}

/// How long the Details strip slides in or out, in milliseconds: Fluent's
/// fast duration.
const STRIP_SLIDE: u32 = 167;

/// What the Details strip says of a fact a read finds until it is found.
pub(in crate::window) const UNKNOWN: &str = "–";

/// The facts of an item of `kind` that only reading it finds: each keeps
/// its line with a dash until then, so no line moves as it arrives (#77).
fn facts_to_read(kind: &Kind) -> Vec<(&'static str, String)> {
    let names: &[&'static str] = match kind {
        Kind::Picture => &[DIMENSIONS],
        Kind::Video => &[DIMENSIONS, LENGTH],
        Kind::Audio => &[LENGTH],
        _ => &[],
    };
    names.iter().map(|name| (*name, UNKNOWN.to_owned())).collect()
}

/// "n of m", for the item at `index` (from 0) of `count`.
fn place_words(index: usize, count: usize) -> String {
    ox_core::i18n::format_message(
        "{n} of {m}",
        &[("n", &(index + 1).to_string()), ("m", &count.to_string())],
    )
}

/// How many applications "Open with" lists, as the right-click menu does.
const MENU_APPLICATIONS: usize = 4;

/// Where the file Quick preview reads for an item stands apart from it.
enum StandIn {
    /// A file in the Recycle Bin, read from the file that holds it in a
    /// Trash folder ([`read_through_trash`]).
    Trashed,
    /// A file inside a ZIP opened like a folder, read from a copy
    /// ([`BrowserWindow::read_quick_member`]).
    Member(ox_core::location::ArchiveLocation),
}

/// The stand-in an item at `uri` is read through: in the Recycle Bin or
/// inside a ZIP opened like a folder; `None` anywhere else.
fn stand_in_place(uri: &str) -> Option<StandIn> {
    if let Some(inside) = ox_core::location::ArchiveLocation::from_uri(uri) {
        return Some(StandIn::Member(inside));
    }
    gio::File::for_uri(uri)
        .has_uri_scheme("trash")
        .then_some(StandIn::Trashed)
}

/// The member of a ZIP opened like a folder `entry` is, for a file not
/// read from its copy yet; `None` for anything else, a folder included.
fn member_to_copy(entry: &ox_core::entry::Entry) -> Option<ox_core::location::ArchiveLocation> {
    if entry.is_dir || entry.meta.recent_target.is_some() {
        return None;
    }
    match stand_in_place(&entry.uri) {
        Some(StandIn::Member(inside)) => Some(inside),
        _ => None,
    }
}

/// `item` as Quick preview reads it: a file in the Recycle Bin from the
/// file that holds it in a Trash folder, as its row read it
/// (`EntryMeta::trash_file`), the way a Recent row is read from its
/// target; anything else as it is.
fn read_through_trash(item: &FileItem) -> FileItem {
    let entry = item.entry();
    match &entry.meta.trash_file {
        Some(file) if !entry.is_dir && entry.meta.recent_target.is_none() => {
            let mut entry = entry.clone();
            entry.meta.recent_target = Some(file.clone());
            FileItem::new(entry)
        }
        _ => item.clone(),
    }
}

/// Whether Quick preview shows more of `entry` than its icon: a file of
/// a kind it reads ([`has_preview`]), and inside a ZIP one of the types
/// Open copies out of it (ARC-006). The one rule for the menus that offer
/// it only for such a file: the Recycle Bin's, a ZIP's and Home's.
pub(super) fn item_has_preview(entry: &ox_core::entry::Entry) -> bool {
    has_preview(entry)
        && (!matches!(stand_in_place(&entry.uri), Some(StandIn::Member(_)))
            || ox_core::archive::is_previewable_member(&entry.name))
}

/// The window, while its quick preview still shows the item of
/// `generation`.
fn still_showing(window: &glib::WeakRef<BrowserWindow>, generation: u64) -> Option<BrowserWindow> {
    window.upgrade().filter(|window| {
        window
            .quick_preview()
            .is_some_and(|preview| preview.is_current(generation))
    })
}

/// What [`read_quick_picture`] reads: the picture at `path`, found
/// readable with network previews off (`local_only`) or on, to fit `edge`
/// device pixels, with the icon `art` if it cannot, and the folder views'
/// preview settings for the thumbnailer.
struct PictureRead {
    path: PathBuf,
    local_only: bool,
    art: Art,
    edge: i32,
    previews: crate::thumbnails::PreviewPolicy,
}

/// Decodes the picture `file` to fit `edge` device pixels, within the
/// app's limits for pictures: its texture, how wide the image is upright,
/// and its size upright. Blocks: run it off the main thread.
fn decode_picture(
    file: std::fs::File,
    edge: i32,
    reading: &gio::Cancellable,
) -> Option<(gdk::Texture, i32, (i32, i32))> {
    let decoded = picture_guard::decode_file_to_fit(file, edge, edge, Limits::DISPLAY, Some(reading)).ok()?;
    // The size it is shown with: a photo taken on its side is upright.
    let size = decoded.upright_size();
    Some((gdk::Texture::for_pixbuf(&decoded.pixbuf), size.0, size))
}

/// Decodes the picture at `path`, `entry`'s, to fit `edge` device pixels,
/// within the app's limits for pictures, and shows it if the quick preview
/// still shows the item of `generation`. A type gdk-pixbuf cannot read here
/// (HEIC, AVIF, a camera's raw file) is asked of the desktop's thumbnailer,
/// in its sandbox; with neither, the item's icon `art` shows.
async fn read_quick_picture(
    weak: glib::WeakRef<BrowserWindow>,
    generation: u64,
    entry: &ox_core::entry::Entry,
    request: PictureRead,
    cancellable: gio::Cancellable,
) {
    let PictureRead {
        path,
        local_only,
        art,
        edge,
        previews,
    } = request;
    let reading = cancellable.clone();
    let source = path.clone();
    let decoded = gio::spawn_blocking(move || decode_picture(open_plain_file(&path)?, edge, &reading))
        .await
        .ok()
        .flatten();
    if let Some(window) = still_showing(&weak, generation) {
        if let Some(preview) = window.quick_preview() {
            preview.preload.note_card_reads(false);
        }
    }
    if let Some((texture, own_width, size)) = decoded {
        if let Some(window) = still_showing(&weak, generation) {
            window.show_read_quick_picture(&texture, own_width, size, source, local_only, edge);
        }
        return;
    }
    // No thumbnail job for an item no longer shown.
    if cancellable.is_cancelled() || still_showing(&weak, generation).is_none() {
        return;
    }
    let thumbnail = match thumbnail_request(previews, entry) {
        Some(request) => crate::thumbnails::preview(request).await,
        None => None,
    };
    let Some(window) = still_showing(&weak, generation) else {
        return;
    };
    match (thumbnail, window.quick_preview()) {
        (Some(texture), _) => window.show_quick_picture(&texture, 0, None),
        (None, Some(preview)) => preview.show_icon(art, Some("No preview available.")),
        (None, None) => {}
    }
}

/// What the thumbnailer is asked for `entry`'s picture, which the app
/// cannot decode: as the folder views' preview settings `previews` allow
/// it, never for a file a cloud client keeps online only, a type whose
/// previews are off or, with network previews off, a file on a network.
fn thumbnail_request(
    previews: crate::thumbnails::PreviewPolicy,
    entry: &ox_core::entry::Entry,
) -> Option<crate::thumbnails::PreviewRequest> {
    previews.request(entry, THUMBNAIL_EDGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step after a pause is read at once; steps that follow one
    /// another wait [`SETTLE`], as does one shown where nothing is laid
    /// out yet.
    ///
    /// parity: VIEW-070
    #[test]
    fn only_steps_in_quick_succession_wait_before_reading() {
        let last = std::cell::Cell::new(None);
        assert_eq!(wait_before_reading(&last, true), Duration::ZERO, "the first step");
        assert_eq!(wait_before_reading(&last, true), SETTLE, "a step right after it");
        std::thread::sleep(SETTLE + Duration::from_millis(10));
        assert_eq!(
            wait_before_reading(&last, true),
            Duration::ZERO,
            "a step after a pause"
        );
        std::thread::sleep(SETTLE + Duration::from_millis(10));
        assert_eq!(wait_before_reading(&last, false), SETTLE, "a step not laid out");
    }

    /// A picture the app cannot decode is asked of the thumbnailer only as
    /// the folder views' preview settings allow: never a file a cloud
    /// client keeps online only, which reading would download, nor with
    /// pictures' previews off.
    ///
    /// parity: DEV-016
    #[gtk::test]
    fn the_thumbnailer_is_asked_only_as_the_preview_settings_allow() {
        use ox_core::cloud_files::{Availability, CloudState, Pin};

        let policy = crate::thumbnails::PreviewPolicy {
            shown: true,
            pictures: true,
            videos: true,
            documents: true,
            ..crate::thumbnails::PreviewPolicy::default()
        };
        let mut entry = crate::test_support::file_entry("Harbor.heic");
        entry.content_type = Some("image/heif".to_owned());
        assert!(
            thumbnail_request(policy, &entry).is_some(),
            "a picture that is here"
        );

        let pictures_off = crate::thumbnails::PreviewPolicy {
            pictures: false,
            ..policy
        };
        assert!(
            thumbnail_request(pictures_off, &entry).is_none(),
            "pictures' previews off"
        );

        entry.meta.cloud = Some(CloudState {
            availability: Availability::OnlineOnly,
            pin: Pin::Unspecified,
        });
        assert!(
            thumbnail_request(policy, &entry).is_none(),
            "a file kept online only never reaches the thumbnailer"
        );
    }
}
