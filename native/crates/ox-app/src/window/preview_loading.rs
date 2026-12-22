// SPDX-License-Identifier: AGPL-3.0-only
//! What a preview shows while its file loads (#77), in Quick preview's card
//! and Fill window, the Preview pane and the Details pane alike: never the
//! file before, greyed out, under the new file's name.
//!
//! The page of the file before stays for at most [`HOLD`] after the first
//! step away from it ([`Hold`]): a page ready by then simply replaces it.
//! Then the new file shows: the thumbnail the views already keep of it
//! ([`crate::thumbnails::kept_preview_of`]), enlarged to where its page
//! will be ([`Placement`]), or else its type icon at 96 px, exactly where
//! "No preview available." has it. A ring follows at [`RING_AFTER`], on a
//! flyout tile over a thumbnail or under the icon; "Loading preview…" at
//! [`WORDS_AFTER`], with "The first time takes a little longer." while an
//! office document is really converted ([`LoadingView::converts`]); "This
//! is taking longer than usual." at [`LONG_AFTER`]; the loading gives up
//! at [`GIVE_UP`]. The moments after [`HOLD`] count from each step, so a
//! held arrow key never shows a ring. A page ready at any moment replaces
//! all of it at once ([`LoadingView::done`]); a failure puts "No preview
//! available." in the ring's place under the icon, which does not move
//! ([`LoadingView::fail`]).
//!
//! One timer runs at a time, and nothing is drawn once the page is there:
//! the ring is taken out, not hidden, and the thumbnail let go. The words
//! are read to screen readers as they appear, and "Preview loaded" once
//! the page is there after them. With motion reduced the ring stands
//! still and has its words from the start. A small room moves the icon,
//! ring and words up from the start and drops what does not fit
//! ([`ICON_LOW`] and below), so nothing moves later.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};

use crate::i18n::message_id;
use crate::icons::Art;
use crate::progress_ring::ProgressRing;

use super::details_pane::PageRoom;
use super::picture_board;
use super::quick_preview::reduces_motion;

/// How long the page of the file before stays once another file is
/// asked for, if the new page is not ready by then: long enough for the
/// 90 ms rest before a read and a quick read after it.
pub(in crate::window) const HOLD: Duration = Duration::from_millis(150);
/// When the ring shows, counted from the step to the file.
pub(in crate::window) const RING_AFTER: Duration = Duration::from_millis(500);
/// When "Loading preview…" shows under the ring.
pub(in crate::window) const WORDS_AFTER: Duration = Duration::from_secs(2);
/// When "This is taking longer than usual." shows.
pub(in crate::window) const LONG_AFTER: Duration = Duration::from_secs(10);
/// When the loading gives up, whatever is still being read.
pub(in crate::window) const GIVE_UP: Duration = Duration::from_secs(30);

/// The moments after the view shows, in order.
const MOMENTS: [Duration; 4] = [RING_AFTER, WORDS_AFTER, LONG_AFTER, GIVE_UP];

pub(in crate::window) const LOADING: &str = message_id("Loading preview…");
pub(in crate::window) const FIRST_TIME: &str = message_id("The first time takes a little longer.");
pub(in crate::window) const LONGER: &str = message_id("This is taking longer than usual.");
pub(in crate::window) const TOO_LONG: &str = message_id("Loading took too long.");
/// Said to screen readers as the words show, and once the page is there.
const SPOKEN_LOADING: &str = message_id("Loading preview");
const LOADED: &str = message_id("Preview loaded");
const NO_PREVIEW: &str = message_id("No preview available.");

/// The type icon's size, as over "No preview available.".
const ICON: i32 = 96;
/// The type icon's size in a room lower than [`ICON_LOW`].
const SMALL_ICON: i32 = 48;
/// The ring's diameter.
const RING: i32 = 32;
/// The tile's edge round the ring, as a filmstrip tile's.
const TILE: i32 = 56;
/// Between the icon, the ring and the words.
const GAP: i32 = 12;
/// The height of one line of the first words, 14/20.
const LINE: i32 = 20;
/// The tile's padding round the ring and its words: 12 16 14, the words 8
/// under the ring.
const TILE_SIDE: i32 = 16;
const TILE_UNDER_RING: i32 = 8;
const TILE_BOTTOM: i32 = 14;
/// What the icon, the ring and two lines of words take, kept free under
/// the icon from the start so nothing moves when they come: a ring, two
/// gaps, a first line, 2 px and a second line of 16.
const UNDER_ICON: i32 = GAP + RING + GAP + LINE + 2 + 16;
/// Rooms lower than this put the icon, ring and words 12 px from the
/// bottom rather than where "No preview available." has the icon.
const ROOM_LOW: i32 = 276;
/// Rooms lower than this have the small icon.
pub(in crate::window) const ICON_LOW: i32 = 230;
/// Rooms lower than this have no words (they are still read).
const WORDS_LOW: i32 = 166;
/// Rooms lower than this have the ring in the icon's place.
const RING_LOW: i32 = 116;
/// Rooms lower than this have no words on a tile.
const TILE_WORDS_LOW: i32 = 176;

/// Where a thumbnail is drawn: where the page, the picture or the video
/// will be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::window) enum Placement {
    /// A document's first page, at the pages' fit, in `room`: as wide as
    /// the room less its sides, or as tall as the room with `fit_page`;
    /// the first of two side by side with `two_pages`.
    Page {
        room: PageRoom,
        two_pages: bool,
        fit_page: bool,
    },
    /// A picture, fitted inside `margin` and never larger than `own`, its
    /// own size, if known.
    Picture { margin: i32, own: Option<(i32, i32)> },
    /// A video, or a picture across the Details pane: fitted to the
    /// room's edges, whatever its own size.
    Video,
}

impl Placement {
    /// A picture drawn at its `own` size, if known; anything else as it is.
    fn owning(self, own: Option<(i32, i32)>) -> Self {
        match self {
            Self::Picture { margin, own: before } => Self::Picture {
                margin,
                own: own.or(before),
            },
            other => other,
        }
    }
}

/// The file loading: its icon, and its kept thumbnail and where to draw
/// it, if it has one.
#[derive(Debug, Clone)]
pub(in crate::window) struct Subject {
    pub(in crate::window) art: Art,
    pub(in crate::window) thumbnail: Option<(gdk::Texture, Placement)>,
}

/// When the page of the file before gives way: [`HOLD`] after the first
/// step away from it, not moved by the steps after, so arrowing through
/// files shows each file's own thumbnail or icon from then on.
#[derive(Debug, Default)]
pub(in crate::window) struct Hold(Cell<Option<Instant>>);

impl Hold {
    /// When the content shown gives way to the next file's loading view:
    /// never while it is not the page of another file (`shows_before`
    /// false), which the view replaces at once.
    pub(in crate::window) fn until(&self, shows_before: bool) -> Option<Instant> {
        if !shows_before {
            self.0.set(None);
            return None;
        }
        let until = self.0.get().unwrap_or_else(|| Instant::now() + HOLD);
        self.0.set(Some(until));
        Some(until)
    }

    /// The page of the file before is gone, or a page arrived.
    pub(in crate::window) fn end(&self) {
        self.0.set(None);
    }

    /// Whether the page of the file before is being held.
    pub(in crate::window) fn holds(&self) -> bool {
        self.0.get().is_some()
    }
}

/// Who says how long the Preview pane's next loading view waits for the
/// content of the file before.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::window) enum NextHold {
    /// The pane, by the page it shows.
    #[default]
    Own,
    /// Quick preview, which shows that content in its room: until then,
    /// or not at all for `None`.
    Until(Option<Instant>),
}

/// What the view shows besides the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Second {
    #[default]
    None,
    FirstTime,
    Longer,
    TooLong,
}

/// The loading under way.
#[derive(Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts of one loading, read and set one at a time"
)]
struct State {
    /// The file loading.
    subject: Option<Subject>,
    /// When it was asked for, from which the moments count.
    started: Option<Instant>,
    /// When the view takes the place of the page before, if it has not.
    until: Option<Instant>,
    /// The view is in the page's place.
    shown: bool,
    /// How many of [`MOMENTS`] have passed.
    reached: usize,
    /// "Loading preview…" shows.
    words: bool,
    second: Second,
    /// An office document is really being converted.
    converts: bool,
    /// "Loading preview" was read to screen readers.
    announced: bool,
    /// "No preview available." shows.
    failed: bool,
}

type Listener = std::rc::Rc<dyn Fn()>;

/// The thumbnail looked up for a loading ([`LoadingView::look_up_thumbnail`]).
#[derive(Debug, Clone)]
struct Wanted {
    /// Which loading it is for.
    loading: u64,
    uri: String,
    modified: u64,
    placement: Placement,
}

/// The width and height of the first and the second line of words.
type Words = ((i32, i32), (i32, i32));

mod imp {
    use std::cell::RefCell;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::{Listener, State};
    use crate::icons::ArtImage;
    use crate::progress_ring::ProgressRing;

    /// Private state of [`super::LoadingView`].
    #[derive(Default)]
    pub(crate) struct LoadingView {
        /// The white page and its 1 px edge under a page's thumbnail.
        pub(super) page: RefCell<Option<gtk::Box>>,
        /// The thumbnail, made only while one shows.
        pub(super) picture: RefCell<Option<gtk::Picture>>,
        /// The page shown in the icon's place, as a song's cover and title.
        pub(super) card: RefCell<Option<gtk::Widget>>,
        pub(super) icon: RefCell<Option<ArtImage>>,
        /// The flyout tile round the ring over a thumbnail.
        pub(super) tile: RefCell<Option<gtk::Box>>,
        /// The ring, made when it shows and taken out with it.
        pub(super) ring: RefCell<Option<ProgressRing>>,
        pub(super) first: RefCell<Option<gtk::Label>>,
        pub(super) second: RefCell<Option<gtk::Label>>,
        pub(super) state: RefCell<State>,
        /// "No preview available." of the file before, still drawn while
        /// the loading begun since waits for its moment: the file's
        /// content, held as a page is.
        pub(super) held_failure: RefCell<Option<State>>,
        /// How many loadings began, which tells a thumbnail looked up for
        /// one from those after it.
        pub(super) loadings: std::cell::Cell<u64>,
        /// The thumbnail looked up for the loading under way, read again
        /// when the app writes it into the shared cache.
        pub(super) wanted: RefCell<Option<super::Wanted>>,
        /// It listens for the thumbnails the app writes.
        pub(super) listens: std::cell::Cell<bool>,
        pub(super) thumbnail_drawn: RefCell<Vec<Listener>>,
        /// How often the shared cache answered, for tests.
        #[cfg(test)]
        pub(super) cache_answers: std::cell::Cell<u32>,
        /// A picture's thumbnail lies on the checkerboard where it is
        /// transparent, as the picture then will.
        pub(super) board: std::cell::Cell<bool>,
        /// The next moment's timer: one at a time.
        pub(super) timer: RefCell<Option<glib::SourceId>>,
        /// What is marked busy while the file loads.
        pub(super) busy: RefCell<Option<glib::WeakRef<gtk::Widget>>>,
        /// Told when the view takes the page's place, and when it gives up.
        pub(super) shown: RefCell<Vec<Listener>>,
        pub(super) gave_up: RefCell<Vec<Listener>>,
        /// Told when the page is there, or the file has none.
        pub(super) finished: RefCell<Vec<Listener>>,
    }

    impl std::fmt::Debug for LoadingView {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter
                .debug_struct("LoadingView")
                .field("state", &self.state)
                .finish_non_exhaustive()
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LoadingView {
        const NAME: &'static str = "OxPreviewLoading";
        type Type = super::LoadingView;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("preview-loading");
        }
    }

    impl ObjectImpl for LoadingView {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.set_hexpand(true);
            obj.set_vexpand(true);
            obj.set_overflow(gtk::Overflow::Hidden);
            obj.add_css_class("preview-loading");
            let page = gtk::Box::builder()
                .css_classes(["preview-page"])
                .visible(false)
                .build();
            let icon = ArtImage::default();
            icon.set_visible(false);
            let tile = gtk::Box::builder()
                .css_classes(["preview-loading-tile"])
                .visible(false)
                .build();
            let label = |class: &str| {
                gtk::Label::builder()
                    .wrap(true)
                    .wrap_mode(gtk::pango::WrapMode::WordChar)
                    .justify(gtk::Justification::Center)
                    .visible(false)
                    .css_classes([class])
                    .build()
            };
            let first = label("preview-loading-first");
            let second = label("preview-loading-second");
            for child in [
                page.upcast_ref::<gtk::Widget>(),
                icon.upcast_ref(),
                tile.upcast_ref(),
                first.upcast_ref(),
                second.upcast_ref(),
            ] {
                child.set_parent(&*obj);
            }
            self.page.replace(Some(page));
            self.icon.replace(Some(icon));
            self.tile.replace(Some(tile));
            self.first.replace(Some(first));
            self.second.replace(Some(second));
        }

        fn dispose(&self) {
            if let Some(timer) = self.timer.take() {
                timer.remove();
            }
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for LoadingView {
        fn measure(&self, _orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            self.obj().lay_out(width, height);
        }
    }
}

glib::wrapper! {
    /// The loading view: the new file's thumbnail or icon, a ring and
    /// words, in the place its page will take.
    pub(crate) struct LoadingView(ObjectSubclass<imp::LoadingView>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for LoadingView {
    fn default() -> Self {
        glib::Object::new()
    }
}

/// `child`, of the view, measured and given `rect`.
fn place(child: &impl IsA<gtk::Widget>, x: i32, y: i32, width: i32, height: i32) {
    let _ = child.measure(gtk::Orientation::Horizontal, -1);
    child.size_allocate(&gtk::Allocation::new(x, y, width.max(0), height.max(0)), -1);
}

/// The size `label` takes no wider than `widest`.
fn label_size(label: &gtk::Label, widest: i32) -> (i32, i32) {
    if !label.is_visible() || label.text().is_empty() {
        return (0, 0);
    }
    let (_, natural, _, _) = label.measure(gtk::Orientation::Horizontal, -1);
    let width = natural.min(widest.max(1));
    let (_, height, _, _) = label.measure(gtk::Orientation::Vertical, width);
    (width, height)
}

/// Where a thumbnail `aspect` wide to 1 high is drawn in a room `width`
/// by `height`, as `placement` says: x, y, width, height.
#[expect(
    clippy::cast_possible_truncation,
    reason = "sizes on the screen, far inside i32's range"
)]
pub(in crate::window) fn thumbnail_place(
    placement: Placement,
    aspect: f64,
    width: i32,
    height: i32,
) -> (i32, i32, i32, i32) {
    let aspect = if aspect > 0.0 { aspect } else { 1.0 };
    let fit = |room_width: f64, room_height: f64, own: Option<(i32, i32)>| {
        let mut scale = (room_width / aspect).min(room_height);
        if let Some((own_width, own_height)) = own.filter(|(w, h)| *w > 0 && *h > 0) {
            scale = scale
                .min(f64::from(own_height))
                .min(f64::from(own_width) / aspect);
        }
        (scale * aspect, scale)
    };
    match placement {
        Placement::Page {
            room,
            two_pages,
            fit_page,
        } => {
            let columns = if two_pages { 2 } else { 1 };
            let across = f64::from((width - 2 * room.side).max(1));
            let gaps = f64::from(room.gap * (columns - 1));
            let mut pages = across;
            if fit_page {
                let tall = f64::from((height - room.top - room.bottom).max(1));
                pages = pages.min(tall * aspect * f64::from(columns) + gaps);
            }
            let page = ((pages - gaps) / f64::from(columns)).max(1.0);
            let x = f64::from(width).mul_add(0.5, -pages / 2.0);
            (
                x.round() as i32,
                room.top.max(room.covered),
                page.round() as i32,
                (page / aspect).round() as i32,
            )
        }
        Placement::Picture { margin, own } => {
            let (w, h) = fit(
                f64::from((width - 2 * margin).max(1)),
                f64::from((height - 2 * margin).max(1)),
                own,
            );
            (
                ((f64::from(width) - w) / 2.0).round() as i32,
                ((f64::from(height) - h) / 2.0).round() as i32,
                w.round() as i32,
                h.round() as i32,
            )
        }
        Placement::Video => {
            let (w, h) = fit(f64::from(width.max(1)), f64::from(height.max(1)), None);
            (
                ((f64::from(width) - w) / 2.0).round() as i32,
                ((f64::from(height) - h) / 2.0).round() as i32,
                w.round() as i32,
                h.round() as i32,
            )
        }
    }
}

/// Where the type icon, `size` px, goes in a room `height` high, at the
/// top of its column with the ring and words under it.
pub(in crate::window) fn icon_top(height: i32, size: i32, words: bool) -> i32 {
    if height >= ROOM_LOW {
        // Where "No preview available." has it: icon, 12, one 20 px line,
        // centred together.
        return (height - (size + GAP + LINE)) / 2;
    }
    let under = if words { UNDER_ICON } else { GAP + RING };
    (height - GAP - size - under).max(GAP)
}

/// The icon's size in a room `height` high.
fn icon_size(height: i32) -> i32 {
    if height < ICON_LOW {
        SMALL_ICON
    } else {
        ICON
    }
}

impl LoadingView {
    /// Marks `widget` busy while the file loads, once the view shows.
    pub(in crate::window) fn set_busy_target(&self, widget: &impl IsA<gtk::Widget>) {
        self.imp().busy.replace(Some(widget.as_ref().downgrade()));
    }

    /// Tells `shown` each time the view takes the place of the page
    /// before, or of nothing.
    pub(in crate::window) fn connect_shown(&self, shown: impl Fn() + 'static) {
        self.imp().shown.borrow_mut().push(std::rc::Rc::new(shown));
    }

    /// Tells `gave_up` once a file has loaded for [`GIVE_UP`]; the owner
    /// stops reading it and calls [`Self::fail`].
    pub(in crate::window) fn connect_gave_up(&self, gave_up: impl Fn() + 'static) {
        self.imp().gave_up.borrow_mut().push(std::rc::Rc::new(gave_up));
    }

    /// Tells `finished` once the page is there ([`Self::done`]) or the
    /// view says the file has none ([`Self::fail`]).
    pub(in crate::window) fn connect_finished(&self, finished: impl Fn() + 'static) {
        self.imp().finished.borrow_mut().push(std::rc::Rc::new(finished));
    }

    /// Tells the listeners of `listeners`.
    fn tell(listeners: &RefCell<Vec<Listener>>) {
        let listeners = listeners.borrow().clone();
        for listener in &listeners {
            listener();
        }
    }

    /// Starts loading `subject`, asked for now: the view takes the page's
    /// place at `until`, or at once without.
    pub(in crate::window) fn begin(&self, subject: Subject, until: Option<Instant>) {
        let imp = self.imp();
        self.stop_timer();
        imp.loadings.set(imp.loadings.get() + 1);
        imp.wanted.replace(None);
        self.take_card_out();
        let now = Instant::now();
        let until = until.filter(|until| *until > now);
        let (shown, held) = {
            let mut state = imp.state.borrow_mut();
            // "No preview available." is the file's content: it stays for
            // the hold, as a page does; a loading view shown goes on.
            let failure = state.shown && state.failed && until.is_some();
            let shown = state.shown && !failure;
            let before = std::mem::replace(
                &mut *state,
                State {
                    subject: Some(subject),
                    started: Some(now),
                    until,
                    shown,
                    ..State::default()
                },
            );
            (state.shown, failure.then_some(before))
        };
        if let Some(before) = held {
            imp.held_failure.replace(Some(before));
            self.schedule();
            return;
        }
        imp.held_failure.replace(None);
        self.take_ring_out();
        self.show_words();
        if shown || imp.state.borrow().until.is_none() {
            self.show_now();
        } else {
            self.schedule();
        }
    }

    /// Keeps "No preview available." of the file shown as its content: a
    /// loading begun since, still waiting, is dropped. True when it shows.
    pub(in crate::window) fn keep_failure(&self) -> bool {
        let imp = self.imp();
        if let Some(before) = imp.held_failure.take() {
            self.stop_timer();
            imp.loadings.set(imp.loadings.get() + 1);
            imp.wanted.replace(None);
            *imp.state.borrow_mut() = before;
            self.queue_allocate();
            return true;
        }
        let state = imp.state.borrow();
        state.shown && state.failed
    }

    /// Whether the view shows a file loading: shown, and not saying the
    /// file has no preview.
    pub(in crate::window) fn shows_loading(&self) -> bool {
        let state = self.imp().state.borrow();
        state.shown && !state.failed
    }

    /// Looks up the thumbnail of `uri` as of `modified` for the loading
    /// just begun, to draw it at `placement` in the icon's place: the one
    /// a view keeps in memory ([`crate::thumbnails::kept_preview_of`]) at
    /// once, else the shared cache's, read off the main thread
    /// ([`crate::thumbnails::cached_preview_of`]) now and again whenever
    /// the app writes one of the file. One read in time is drawn: before
    /// the page, and before the ring shows under the icon, which would
    /// move onto a tile over the thumbnail.
    pub(in crate::window) fn look_up_thumbnail(
        &self,
        uri: &str,
        modified: Option<u64>,
        placement: Placement,
    ) {
        let imp = self.imp();
        let loading = imp.loadings.get();
        if let Some((texture, own)) = crate::thumbnails::kept_preview_of(uri, modified) {
            self.take_thumbnail(loading, texture, placement.owning(own));
            return;
        }
        let Some(modified) = modified.filter(|_| imp.state.borrow().subject.is_some()) else {
            return;
        };
        imp.wanted.replace(Some(Wanted {
            loading,
            uri: uri.to_owned(),
            modified,
            placement,
        }));
        self.listen_for_thumbnails();
        self.read_cached_thumbnail();
    }

    /// Puts the checkerboard behind the pictures' thumbnails that something
    /// shows through, as Quick preview puts it behind the pictures.
    pub(in crate::window) fn put_pictures_on_board(&self) {
        self.imp().board.set(true);
    }

    /// Tells `drawn` each time a thumbnail takes the icon's place.
    pub(in crate::window) fn connect_thumbnail_drawn(&self, drawn: impl Fn() + 'static) {
        self.imp()
            .thumbnail_drawn
            .borrow_mut()
            .push(std::rc::Rc::new(drawn));
    }

    /// Reads the shared cache's thumbnail wanted, if any.
    fn read_cached_thumbnail(&self) {
        let Some(wanted) = self.imp().wanted.borrow().clone() else {
            return;
        };
        let view = self.downgrade();
        glib::spawn_future_local(async move {
            let found = crate::thumbnails::cached_preview_of(wanted.uri.clone(), wanted.modified).await;
            let Some(view) = view.upgrade() else {
                return;
            };
            #[cfg(test)]
            view.imp().cache_answers.set(view.imp().cache_answers.get() + 1);
            if let Some((texture, own)) = found {
                view.take_thumbnail(wanted.loading, texture, wanted.placement.owning(own));
            }
        });
    }

    /// Reads the thumbnail wanted again once the app writes one of its
    /// file into the shared cache.
    fn listen_for_thumbnails(&self) {
        if self.imp().listens.replace(true) {
            return;
        }
        let view = self.downgrade();
        crate::thumbnails::written::connect(move |uri| {
            let Some(view) = view.upgrade() else {
                return false;
            };
            let wants = view
                .imp()
                .wanted
                .borrow()
                .as_ref()
                .is_some_and(|wanted| wanted.uri == uri);
            if wants {
                view.read_cached_thumbnail();
            }
            true
        });
    }

    /// Draws `texture` in the icon's place, if `loading` is still the one
    /// under way, without a thumbnail, its page or its ring; after those
    /// nothing more is wanted.
    fn take_thumbnail(&self, loading: u64, texture: gdk::Texture, placement: Placement) {
        let imp = self.imp();
        let shown = {
            let mut state = imp.state.borrow_mut();
            let in_time = imp.loadings.get() == loading
                && state.started.is_some()
                && !state.failed
                && state.reached == 0;
            if !in_time {
                imp.wanted.replace(None);
                return;
            }
            let Some(subject) = state
                .subject
                .as_mut()
                .filter(|subject| subject.thumbnail.is_none())
            else {
                return;
            };
            subject.thumbnail = Some((texture, placement));
            state.shown
        };
        imp.wanted.replace(None);
        if shown {
            self.show_subject();
        }
        Self::tell(&imp.thumbnail_drawn);
    }

    /// A real conversion runs for the file loading, which takes longer the
    /// first time: said with the words.
    pub(in crate::window) fn converts(&self) {
        let imp = self.imp();
        let words = {
            let mut state = imp.state.borrow_mut();
            if state.started.is_none() || state.converts {
                return;
            }
            state.converts = true;
            state.words && state.second == Second::None
        };
        if words {
            imp.state.borrow_mut().second = Second::FirstTime;
            self.show_words();
            self.say(&ox_core::i18n::gettext(FIRST_TIME));
        }
    }

    /// The page is there: everything goes at once, and "Preview loaded" is
    /// read if the words were.
    pub(in crate::window) fn done(&self) {
        let (loading, announced) = {
            let state = self.imp().state.borrow();
            (state.started.is_some() && !state.failed, state.announced)
        };
        self.clear();
        if announced {
            self.say(&ox_core::i18n::gettext(LOADED));
        }
        if loading {
            Self::tell(&self.imp().finished);
        }
    }

    /// Stops the loading with nothing said: the page before is still
    /// there, or the preview closes.
    pub(in crate::window) fn cancel(&self) {
        self.clear();
    }

    /// The file has no preview: "No preview available." in the ring's
    /// place under the icon, which stays where it was, and with
    /// `timed_out` "Loading took too long." under it. False when the
    /// view had not shown yet: the owner says it as it always did.
    pub(in crate::window) fn fail(&self, timed_out: bool) -> bool {
        let imp = self.imp();
        if !self.is_shown() || imp.state.borrow().failed {
            return false;
        }
        self.stop_timer();
        self.take_ring_out();
        {
            let mut state = imp.state.borrow_mut();
            state.failed = true;
            state.words = false;
            state.second = if timed_out { Second::TooLong } else { Second::None };
            if let Some(subject) = &mut state.subject {
                subject.thumbnail = None;
            }
        }
        self.show_subject();
        self.show_words();
        self.set_busy(false);
        self.say(&ox_core::i18n::gettext(NO_PREVIEW));
        Self::tell(&imp.finished);
        true
    }

    /// Whether a file is loading, or failed, in the view.
    pub(in crate::window) fn is_loading(&self) -> bool {
        self.imp().state.borrow().started.is_some()
    }

    /// Whether the view has taken the page's place.
    pub(in crate::window) fn is_shown(&self) -> bool {
        self.imp().state.borrow().shown
    }

    /// Whether it draws a thumbnail.
    pub(in crate::window) fn shows_thumbnail(&self) -> bool {
        self.imp()
            .state
            .borrow()
            .subject
            .as_ref()
            .is_some_and(|subject| subject.thumbnail.is_some())
    }

    /// The size of the thumbnail drawn, if any.
    pub(in crate::window) fn thumbnail_size(&self) -> Option<(i32, i32)> {
        let state = self.imp().state.borrow();
        let (texture, _) = state.subject.as_ref()?.thumbnail.as_ref()?;
        Some((texture.width(), texture.height()))
    }

    /// Whether it shows "No preview available.".
    pub(in crate::window) fn has_failed(&self) -> bool {
        self.imp().state.borrow().failed
    }

    /// What the view shows, for tests: the thumbnail, the ring, the first
    /// words and the second.
    #[cfg(test)]
    pub(in crate::window) fn shows(&self) -> (bool, bool, String, String) {
        let imp = self.imp();
        let text = |label: &RefCell<Option<gtk::Label>>| {
            label
                .borrow()
                .as_ref()
                .filter(|label| label.is_visible())
                .map(|label| label.text().to_string())
                .unwrap_or_default()
        };
        (
            imp.picture.borrow().as_ref().is_some_and(WidgetExt::is_visible),
            imp.ring.borrow().is_some(),
            text(&imp.first),
            text(&imp.second),
        )
    }

    /// Where the icon is, for tests.
    #[cfg(test)]
    pub(in crate::window) fn icon_bounds(&self) -> Option<gtk::graphene::Rect> {
        let icon = self.imp().icon.borrow().clone()?;
        icon.is_visible().then(|| icon.compute_bounds(self)).flatten()
    }

    /// How often the shared cache answered a look-up, for tests.
    #[cfg(test)]
    pub(in crate::window) fn cache_answers(&self) -> u32 {
        self.imp().cache_answers.get()
    }

    /// Whether it shows a page in the icon's place, for tests.
    #[cfg(test)]
    pub(in crate::window) fn shows_card(&self) -> bool {
        self.imp()
            .card
            .borrow()
            .as_ref()
            .is_some_and(WidgetExt::is_visible)
    }

    /// The icon shown, for tests.
    #[cfg(test)]
    pub(in crate::window) fn icon_art(&self) -> Option<Art> {
        let icon = self.imp().icon.borrow().clone()?;
        icon.is_visible().then(|| icon.art()).flatten()
    }

    /// When the loading began, from which the moments count, and when the
    /// view takes the page's place if it has not, by the view's own clock,
    /// for tests.
    #[cfg(test)]
    pub(in crate::window) fn moments(&self) -> (Option<Instant>, Option<Instant>) {
        let state = self.imp().state.borrow();
        (state.started, state.until)
    }

    /// Whether a timer is waiting for the next moment, for tests.
    #[cfg(test)]
    pub(in crate::window) fn waits(&self) -> bool {
        self.imp().timer.borrow().is_some()
    }

    fn stop_timer(&self) {
        if let Some(timer) = self.imp().timer.take() {
            timer.remove();
        }
    }

    /// Everything off: nothing is drawn, nothing waits.
    fn clear(&self) {
        let imp = self.imp();
        self.stop_timer();
        self.take_ring_out();
        *imp.state.borrow_mut() = State::default();
        imp.held_failure.replace(None);
        imp.wanted.replace(None);
        self.take_card_out();
        if let Some(picture) = imp.picture.take() {
            picture.unparent();
        }
        for widget in [&imp.page, &imp.tile] {
            if let Some(widget) = widget.borrow().as_ref() {
                widget.set_visible(false);
            }
        }
        if let Some(icon) = imp.icon.borrow().as_ref() {
            icon.set_visible(false);
        }
        self.show_words();
        self.set_busy(false);
    }

    fn set_busy(&self, busy: bool) {
        let target = self.imp().busy.borrow().as_ref().and_then(glib::WeakRef::upgrade);
        if let Some(target) = target {
            target.update_state(&[gtk::accessible::State::Busy(busy)]);
        }
    }

    /// Reads `words` to screen readers.
    fn say(&self, words: &str) {
        crate::announcement::announce(self, words, gtk::AccessibleAnnouncementPriority::Medium);
    }

    /// The view takes the page's place.
    fn show_now(&self) {
        let imp = self.imp();
        if imp.held_failure.take().is_some() {
            self.show_words();
        }
        {
            let mut state = imp.state.borrow_mut();
            state.until = None;
            state.shown = true;
        }
        self.show_subject();
        self.set_busy(true);
        Self::tell(&imp.shown);
        // Moments already passed while the page before was held.
        self.advance();
    }

    /// Shows the subject's thumbnail where its page will be, or its icon.
    fn show_subject(&self) {
        let imp = self.imp();
        let state = imp.state.borrow();
        let Some(subject) = &state.subject else {
            return;
        };
        let thumbnail = subject.thumbnail.as_ref();
        if let Some(picture) = imp.picture.take() {
            picture.unparent();
        }
        // Made only while it shows a thumbnail, so the view holds no
        // picture of its own otherwise.
        if let Some((texture, placement)) = thumbnail {
            let board = imp.board.get()
                && matches!(placement, Placement::Picture { .. })
                && picture_board::shows_through(texture);
            let picture = gtk::Picture::builder()
                .paintable(&TrimmedThumbnail::new(texture, edge_trim(*placement), board))
                .content_fit(gtk::ContentFit::Fill)
                .can_shrink(true)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build();
            picture.insert_after(self, imp.page.borrow().as_ref());
            imp.picture.replace(Some(picture));
        }
        if let Some(page) = imp.page.borrow().as_ref() {
            page.set_visible(matches!(thumbnail, Some((_, Placement::Page { .. }))));
        }
        if let Some(icon) = imp.icon.borrow().as_ref() {
            icon.set_visible(thumbnail.is_none() && imp.card.borrow().is_none());
        }
        drop(state);
        self.queue_allocate();
    }

    /// Shows `card` in the icon's place for the loading just begun, the
    /// ring and the words under it: a song's page as it will be, its cover
    /// or icon and its title (#77).
    pub(in crate::window) fn show_card(&self, card: &impl IsA<gtk::Widget>) {
        let imp = self.imp();
        self.take_card_out();
        card.as_ref().set_parent(self);
        imp.card.replace(Some(card.as_ref().clone()));
        if let Some(icon) = imp.icon.borrow().as_ref() {
            icon.set_visible(false);
        }
        self.queue_allocate();
    }

    fn take_card_out(&self) {
        if let Some(card) = self.imp().card.take() {
            card.unparent();
        }
    }

    /// Waits for the next moment.
    fn schedule(&self) {
        let imp = self.imp();
        let due = {
            let state = imp.state.borrow();
            let Some(started) = state.started.filter(|_| !state.failed) else {
                return;
            };
            match state.until {
                Some(until) => until,
                None => match MOMENTS.get(state.reached) {
                    Some(after) => started + *after,
                    None => return,
                },
            }
        };
        let wait = due.saturating_duration_since(Instant::now());
        let view = self.downgrade();
        let timer = glib::timeout_add_local_once(wait, move || {
            let Some(view) = view.upgrade() else {
                return;
            };
            view.imp().timer.replace(None);
            if view.imp().state.borrow().until.is_some() {
                view.show_now();
            } else {
                view.advance();
            }
        });
        imp.timer.replace(Some(timer));
    }

    /// Shows what the moments passed bring, then waits for the next.
    fn advance(&self) {
        let imp = self.imp();
        let still = reduces_motion(self);
        let mut said = Vec::new();
        let mut gave_up = false;
        {
            let mut state = imp.state.borrow_mut();
            let Some(started) = state.started.filter(|_| state.shown && !state.failed) else {
                return;
            };
            let elapsed = started.elapsed();
            while MOMENTS.get(state.reached).is_some_and(|after| elapsed >= *after) {
                match state.reached {
                    0 => {
                        // Standing still, the ring has its words at once.
                        if still {
                            state.words = true;
                            state.announced = true;
                            said.push(ox_core::i18n::gettext(SPOKEN_LOADING));
                        }
                    }
                    1 => {
                        if state.converts {
                            state.second = Second::FirstTime;
                        }
                        if !state.announced {
                            state.words = true;
                            state.announced = true;
                            said.push(ox_core::i18n::gettext(SPOKEN_LOADING));
                        }
                        if state.converts {
                            said.push(ox_core::i18n::gettext(FIRST_TIME));
                        }
                    }
                    2 => {
                        state.second = Second::Longer;
                        said.push(ox_core::i18n::gettext(LONGER));
                    }
                    _ => gave_up = true,
                }
                state.reached += 1;
            }
        }
        if imp.state.borrow().reached >= 1 && imp.ring.borrow().is_none() {
            self.put_ring_in(still);
        }
        self.show_words();
        if !said.is_empty() {
            self.say(&said.join(" "));
        }
        if gave_up {
            Self::tell(&imp.gave_up);
            return;
        }
        if imp.timer.borrow().is_none() {
            self.schedule();
        }
    }
}

/// A ring on its flyout tile, as the loading view has it over a
/// thumbnail, for the topmost page in view of a document still to be
/// drawn (#76); it fades in as the view's does, and stands still with
/// the desktop's animations off (`still`, [`ProgressRing`]).
pub(in crate::window) fn ring_tile(still: bool) -> gtk::Widget {
    let ring = ProgressRing::new(RING);
    ring.set_still(still);
    ring.set_halign(gtk::Align::Center);
    ring.set_valign(gtk::Align::Center);
    ring.set_hexpand(true);
    let tile = gtk::Box::builder()
        .css_classes(["preview-loading-tile"])
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .width_request(TILE)
        .height_request(TILE)
        .can_target(false)
        .build();
    tile.append(&ring);
    let tile: gtk::Widget = tile.upcast();
    fade_in(std::slice::from_ref(&tile), still);
    tile
}

/// Fades `widgets` in from nothing, on the next frame, or shows them at
/// once with motion reduced (`still`).
fn fade_in(widgets: &[gtk::Widget], still: bool) {
    for widget in widgets {
        widget.remove_css_class("in");
        widget.add_css_class("preview-loading-fade");
    }
    if still {
        for widget in widgets {
            widget.add_css_class("in");
        }
    } else {
        // On the next frame, so the fade runs from nothing.
        let fading: Vec<glib::WeakRef<gtk::Widget>> = widgets.iter().map(ObjectExt::downgrade).collect();
        glib::idle_add_local_once(move || {
            for widget in fading.iter().filter_map(glib::WeakRef::upgrade) {
                widget.add_css_class("in");
            }
        });
    }
}

impl LoadingView {
    /// Puts the ring in, fading in unless motion is reduced (`still`).
    fn put_ring_in(&self, still: bool) {
        let imp = self.imp();
        let ring = ProgressRing::new(RING);
        ring.set_still(still);
        let over_thumbnail = self.shows_thumbnail();
        let tile = imp.tile.borrow().clone();
        // Over the picture, the tile; under the icon, after the icon.
        let after = if over_thumbnail {
            tile.clone().map(Cast::upcast::<gtk::Widget>)
        } else {
            imp.icon.borrow().clone().map(Cast::upcast)
        };
        ring.insert_after(self, after.as_ref());
        let fading: Vec<gtk::Widget> = if over_thumbnail {
            tile.iter()
                .map(|tile| tile.clone().upcast())
                .chain([ring.clone().upcast()])
                .collect()
        } else {
            vec![ring.clone().upcast()]
        };
        if let Some(tile) = tile.filter(|_| over_thumbnail) {
            tile.set_visible(true);
        }
        imp.ring.replace(Some(ring));
        fade_in(&fading, still);
        self.queue_allocate();
    }

    /// Takes the ring out, and the tile away.
    fn take_ring_out(&self) {
        let imp = self.imp();
        if let Some(ring) = imp.ring.take() {
            ring.unparent();
        }
        if let Some(tile) = imp.tile.borrow().as_ref() {
            tile.set_visible(false);
            tile.remove_css_class("in");
        }
    }

    /// Says the words of the moment, or none.
    fn show_words(&self) {
        let imp = self.imp();
        let state = imp.state.borrow();
        let first = if state.failed {
            ox_core::i18n::gettext(NO_PREVIEW)
        } else if state.words {
            ox_core::i18n::gettext(LOADING)
        } else {
            String::new()
        };
        let second = match state.second {
            Second::None => String::new(),
            Second::FirstTime => ox_core::i18n::gettext(FIRST_TIME),
            Second::Longer => ox_core::i18n::gettext(LONGER),
            Second::TooLong => ox_core::i18n::gettext(TOO_LONG),
        };
        let second = if state.words || state.failed {
            second
        } else {
            String::new()
        };
        drop(state);
        for (label, text) in [(&imp.first, first), (&imp.second, second)] {
            if let Some(label) = label.borrow().as_ref() {
                label.set_text(&text);
                label.set_visible(!text.is_empty());
            }
        }
        self.queue_allocate();
    }

    /// The sizes of the two lines of words no wider than `widest`, or
    /// none where they do not `fit`, hidden then: a label given no room
    /// would still draw past its edges.
    fn words_fit(&self, fit: bool, widest: i32) -> Words {
        let imp = self.imp();
        let size = |label: &RefCell<Option<gtk::Label>>| {
            let label = label.borrow();
            let Some(label) = label.as_ref() else {
                return (0, 0);
            };
            label.set_child_visible(fit);
            if fit {
                label_size(label, widest)
            } else {
                (0, 0)
            }
        };
        (size(&imp.first), size(&imp.second))
    }

    /// Places the two lines of words, `sizes`, centred in a room `width`
    /// wide from `top` down, the second 2 px under the first.
    fn place_words(&self, width: i32, top: i32, (first, second): Words) {
        let imp = self.imp();
        if let Some(label) = imp.first.borrow().as_ref() {
            place(label, (width - first.0) / 2, top, first.0, first.1);
        }
        let under = top + first.1 + if first.1 > 0 { 2 } else { 0 };
        if let Some(label) = imp.second.borrow().as_ref() {
            place(label, (width - second.0) / 2, under, second.0, second.1);
        }
    }

    /// Lays the view out in a room `width` by `height`.
    fn lay_out(&self, width: i32, height: i32) {
        let imp = self.imp();
        // What is drawn: the failure held, else the loading.
        let held = imp.held_failure.borrow();
        let state = imp.state.borrow();
        let drawn = held.as_ref().unwrap_or(&state);
        let (thumbnail, failed, art) = (
            drawn
                .subject
                .as_ref()
                .and_then(|subject| subject.thumbnail.clone()),
            drawn.failed,
            drawn.subject.as_ref().map(|subject| subject.art),
        );
        drop((state, held));
        let ring = imp.ring.borrow().clone();
        let words_on = |low: i32, widest: i32| self.words_fit(height >= low, widest);
        let place_words = |top: i32, sizes: Words| self.place_words(width, top, sizes);
        if let Some((texture, placement)) = thumbnail {
            let aspect = f64::from(texture.width()) / f64::from(texture.height().max(1));
            let (x, y, w, h) = thumbnail_place(placement, aspect, width, height);
            if let Some(page) = imp.page.borrow().as_ref() {
                place(page, x, y, w, h);
            }
            let inset = i32::from(matches!(placement, Placement::Page { .. }));
            if let Some(picture) = imp.picture.borrow().as_ref() {
                place(picture, x + inset, y + inset, w - 2 * inset, h - 2 * inset);
            }
            let words = words_on(TILE_WORDS_LOW, width - 72);
            let words_width = words.0 .0.max(words.1 .0);
            let words_height = words.0 .1 + words.1 .1 + if words.1 .1 > 0 { 2 } else { 0 };
            let (tile_width, tile_height) = if words_height > 0 {
                (
                    (words_width + 2 * TILE_SIDE).max(TILE),
                    GAP + RING + TILE_UNDER_RING + words_height + TILE_BOTTOM,
                )
            } else {
                (TILE, TILE)
            };
            // The ring in the middle of the room, the tile growing down.
            let ring_top = (height - RING) / 2;
            if let Some(tile) = imp.tile.borrow().as_ref() {
                place(
                    tile,
                    (width - tile_width) / 2,
                    ring_top - GAP,
                    tile_width,
                    tile_height,
                );
            }
            if let Some(ring) = &ring {
                place(ring, (width - RING) / 2, ring_top, RING, RING);
            }
            place_words(ring_top + RING + TILE_UNDER_RING, words);
            return;
        }
        let words = words_on(WORDS_LOW, width - 48);
        if let Some(card) = imp.card.borrow().as_ref() {
            // The card, the ring and the words, centred together.
            let (_, natural, _, _) = card.measure(gtk::Orientation::Vertical, width);
            let card_height = natural.min(height);
            let words_height = words.0 .1 + words.1 .1;
            let below = if ring.is_some() || failed { GAP + RING } else { 0 };
            let top = ((height - card_height - below - GAP - words_height) / 2).max(0);
            place(card, 0, top, width, card_height);
            let ring_top = top + card_height + GAP;
            if let Some(ring) = &ring {
                place(ring, (width - RING) / 2, ring_top, RING, RING);
            }
            place_words(if failed { ring_top } else { ring_top + RING + GAP }, words);
            return;
        }
        let size = icon_size(height);
        let top = icon_top(height, size, height >= WORDS_LOW);
        // In a very low room the ring takes the icon's place.
        let ring_in_icon = height < RING_LOW && ring.is_some();
        if let Some(icon) = imp.icon.borrow().as_ref() {
            if let Some(art) = art {
                icon.set_art(art, size);
            }
            icon.set_child_visible(!ring_in_icon);
            place(icon, (width - size) / 2, top, size, size);
        }
        let ring_top = if ring_in_icon {
            top + (size - RING) / 2
        } else {
            top + size + GAP
        };
        if let Some(ring) = &ring {
            place(ring, (width - RING) / 2, ring_top, RING, RING);
        }
        // "No preview available." takes the ring's place.
        let words_top = if failed {
            top + size + GAP
        } else {
            ring_top + RING + GAP
        };
        place_words(words_top, words);
    }
}

/// How much of a thumbnail's edge is left out, in its own pixels: a page's
/// thumbnail drops the gray line the app frames it with
/// (`thumbnails::thumbnailers::documents`), and the half pixel bilinear
/// enlarging blends with it, as the page's own 1 px edge draws it; a
/// picture or a video drops half a pixel, so its edge colours run out to
/// the clip and nothing from beyond the picture blends in.
fn edge_trim(placement: Placement) -> f64 {
    match placement {
        Placement::Page { .. } => 1.5,
        Placement::Picture { .. } | Placement::Video => 0.5,
    }
}

glib::wrapper! {
    /// A thumbnail drawn enlarged with its edge trimmed ([`edge_trim`]),
    /// a little larger than its place and clipped to it: its colours reach
    /// a sharp edge, never a gray band blended from its frame or what lies
    /// around it.
    pub(crate) struct TrimmedThumbnail(ObjectSubclass<trimmed::TrimmedThumbnail>)
        @implements gdk::Paintable;
}

impl TrimmedThumbnail {
    fn new(texture: &gdk::Texture, trim: f64, board: bool) -> Self {
        let paintable: Self = glib::Object::new();
        paintable.imp().board.set(board);
        paintable.imp().texture.replace(Some(texture.clone()));
        paintable.imp().trim.set(trim);
        paintable
    }
}

/// Where `texture`, `trim` of its pixels left out at each edge, is drawn so
/// the rest fills `width` × `height`: the rectangle it is drawn in, before
/// the clip to that size.
fn trimmed_bounds(texture: (i32, i32), trim: f64, width: f64, height: f64) -> (f64, f64, f64, f64) {
    let (own_width, own_height) = (f64::from(texture.0), f64::from(texture.1));
    let (kept_width, kept_height) = (own_width - 2.0 * trim, own_height - 2.0 * trim);
    if kept_width < 1.0 || kept_height < 1.0 {
        return (0.0, 0.0, width, height);
    }
    let (x_scale, y_scale) = (width / kept_width, height / kept_height);
    (
        -trim * x_scale,
        -trim * y_scale,
        own_width * x_scale,
        own_height * y_scale,
    )
}

mod trimmed {
    use std::cell::{Cell, RefCell};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, graphene};

    /// Private state of [`super::TrimmedThumbnail`].
    #[derive(Debug, Default)]
    pub(crate) struct TrimmedThumbnail {
        pub(super) texture: RefCell<Option<gdk::Texture>>,
        /// Its own pixels left out at each edge.
        pub(super) trim: Cell<f64>,
        /// The checkerboard lies behind it ([`super::picture_board`]).
        pub(super) board: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TrimmedThumbnail {
        const NAME: &'static str = "OxTrimmedThumbnail";
        type Type = super::TrimmedThumbnail;
        type Interfaces = (gdk::Paintable,);
    }

    impl ObjectImpl for TrimmedThumbnail {}

    impl PaintableImpl for TrimmedThumbnail {
        fn intrinsic_width(&self) -> i32 {
            self.texture.borrow().as_ref().map_or(0, gdk::Texture::width)
        }

        fn intrinsic_height(&self) -> i32 {
            self.texture.borrow().as_ref().map_or(0, gdk::Texture::height)
        }

        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            let Some(texture) = self.texture.borrow().clone() else {
                return;
            };
            let Some(snapshot) = snapshot.downcast_ref::<gtk::Snapshot>() else {
                texture.snapshot(snapshot, width, height);
                return;
            };
            let (x, y, w, h) = super::trimmed_bounds(
                (texture.width(), texture.height()),
                self.trim.get(),
                width,
                height,
            );
            #[expect(clippy::cast_possible_truncation, reason = "sizes on the screen")]
            let (clip, bounds) = (
                graphene::Rect::new(0.0, 0.0, width as f32, height as f32),
                graphene::Rect::new(x as f32, y as f32, w as f32, h as f32),
            );
            if self.board.get() {
                super::picture_board::draw(snapshot, &clip);
            }
            snapshot.push_clip(&clip);
            snapshot.append_scaled_texture(&texture, gtk::gsk::ScalingFilter::Linear, &bounds);
            snapshot.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: PageRoom = PageRoom {
        top: 12,
        bottom: 12,
        side: 12,
        gap: 12,
        covered: 0,
    };

    /// A thumbnail is drawn past its place by its trimmed edge, scaled
    /// with it, so the rest fills the place exactly: a page's frame and
    /// the half pixel blended with it fall outside the clip.
    #[test]
    fn a_thumbnail_s_trimmed_edge_falls_outside_its_place() {
        let (x, y, w, h) = trimmed_bounds((103, 203), 1.5, 500.0, 1000.0);
        assert!((x + 7.5).abs() < 1e-9 && (y + 7.5).abs() < 1e-9, "{x} {y}");
        assert!(
            (x + w - 507.5).abs() < 1e-9 && (y + h - 1007.5).abs() < 1e-9,
            "{w} {h}"
        );
        // A picture loses half a pixel; one too small to trim is drawn whole.
        assert_eq!(
            trimmed_bounds((10, 10), 0.5, 90.0, 90.0),
            (-5.0, -5.0, 100.0, 100.0)
        );
        assert_eq!(trimmed_bounds((2, 2), 1.5, 90.0, 90.0), (0.0, 0.0, 90.0, 90.0));
    }

    /// A page's thumbnail lies where the first page will: as wide as the
    /// room less its sides at Fit width, from the top; as tall as the
    /// room at Fit page, in the middle; the first of two side by side.
    #[test]
    fn a_page_thumbnail_lies_where_the_page_will() {
        let page = |two_pages, fit_page| Placement::Page {
            room: ROOM,
            two_pages,
            fit_page,
        };
        let a4 = 1.0 / 2_f64.sqrt();
        assert_eq!(
            thumbnail_place(page(false, false), a4, 424, 600),
            (12, 12, 400, 566)
        );
        let (x, y, w, h) = thumbnail_place(page(false, true), a4, 1000, 600);
        assert_eq!((y, h), (12, 576), "as tall as the room");
        assert_eq!(x, (1000 - w) / 2, "in the middle");
        let (x, _, w, _) = thumbnail_place(page(true, false), a4, 436, 600);
        assert_eq!((x, w), (12, 200), "the first of two");
    }

    /// A picture is fitted, never larger than its own size; a video fills
    /// the room to its edges.
    #[test]
    fn a_picture_is_never_drawn_larger_than_it_is() {
        let picture = |own| Placement::Picture { margin: 12, own };
        assert_eq!(thumbnail_place(picture(None), 2.0, 424, 424), (12, 112, 400, 200));
        assert_eq!(
            thumbnail_place(picture(Some((100, 50))), 2.0, 424, 424),
            (162, 187, 100, 50)
        );
        assert_eq!(
            thumbnail_place(Placement::Video, 2.0, 400, 400),
            (0, 100, 400, 200)
        );
    }

    /// The icon sits where "No preview available." has it; a low room has
    /// it 12 px from the bottom with room for the ring and words under
    /// it, never closer than 12 px to the top.
    #[test]
    fn the_icon_sits_where_no_preview_has_it() {
        assert_eq!(icon_top(600, ICON, true), (600 - 128) / 2);
        assert_eq!(icon_top(260, ICON, true), 260 - 12 - 96 - UNDER_ICON);
        assert_eq!(icon_top(200, SMALL_ICON, true), 200 - 12 - 48 - UNDER_ICON);
        assert_eq!(icon_top(120, SMALL_ICON, false), 120 - 12 - 48 - 44);
        assert_eq!(
            icon_top(100, SMALL_ICON, false),
            12,
            "never closer than 12 px to the top"
        );
        assert_eq!(icon_size(229), SMALL_ICON);
        assert_eq!(icon_size(230), ICON);
    }

    /// The page before is held 150 ms from the first step away from it,
    /// however often the user steps on; nothing is held when the page
    /// shown is no other file's.
    #[test]
    fn the_page_before_is_held_from_the_first_step_only() {
        let hold = Hold::default();
        let first = hold.until(true).expect("held");
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(hold.until(true), Some(first), "not moved by the next step");
        assert!(hold.holds());
        assert_eq!(hold.until(false), None);
        assert!(!hold.holds());
        hold.until(true);
        hold.end();
        assert!(!hold.holds());
    }
}
