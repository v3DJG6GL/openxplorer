// SPDX-License-Identifier: AGPL-3.0-only
//! A row of cards that wraps in a narrow window, whose radio buttons are
//! one group and one Tab stop, as Windows 11 Settings' theme choice is.
//!
//! The cards sit in a `GtkFlowBox`, which wraps them. Its focus handling
//! claims every Tab while a card follows the focused one, even when that
//! card's radio declines the keyboard, as a radio of a group does when
//! another is chosen (`gtk_flow_box_focus` returns true either way,
//! through GTK 4.20): Tab never left the cards. This widget holds the
//! flow box and takes Tab and Shift+Tab itself: from inside the group
//! they leave it, and from outside they land on the chosen radio, else
//! the first. The flow box's own arrow keys move a cursor between cards
//! that cannot take the keyboard, so they did nothing; the arrow keys now
//! move to the previous or next radio and choose it, as in a radio group.
//!
//! The same group drawn as segments ([`RadioCards::segments`]) stands in
//! for a drop-down of two to four short options on a Settings row, as
//! Windows 11's segmented control does: every option shows, one click
//! chooses it, and it offers a drop-down's `selected` property, so a
//! preference binds to either alike (`bindings.rs`). A segment's label
//! never takes a second line. The segments are of equal width where that
//! fits the row, and else each as wide as its label ([`SegmentsLayout`]);
//! where even that is wider than the row, at a large text size, in a
//! longer language or in the narrowest window, the drop-down they stand
//! in for ([`ChoiceButton`]) shows in their place, with the same choice.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};

use super::choice_list::ChoiceButton;

/// The class of the card whose radio is on.
const CHOSEN_CLASS: &str = "chosen";
/// The class of a segment's radio.
const SEGMENT_CLASS: &str = "segment";

#[expect(
    unreachable_pub,
    reason = "the glib::Properties derive always makes the selected property's accessors pub"
)]
mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    #[derive(Debug, Default, glib::Properties)]
    #[properties(wrapper_type = super::RadioCards)]
    pub(crate) struct RadioCards {
        /// The radio buttons of the cards, one group.
        pub(super) radios: RefCell<Vec<gtk::CheckButton>>,
        /// The position of the chosen radio.
        #[property(get, set = Self::choose, explicit_notify)]
        pub(super) selected: Cell<u32>,
        /// The drop-down that shows where the segments do not fit.
        pub(super) drop_down: OnceCell<gtk::MenuButton>,
    }

    impl RadioCards {
        /// Turns the radio at `position` on; its `toggled` announces the
        /// choice only when it changed, so showing the saved value saves
        /// nothing.
        fn choose(&self, position: u32) {
            let radio = self.radios.borrow().get(position as usize).cloned();
            if let Some(radio) = radio {
                radio.set_active(true);
            }
        }

        /// The radio at `position` was turned on.
        pub(super) fn chosen(&self, position: u32) {
            if self.selected.replace(position) != position {
                self.obj().notify_selected();
            }
        }

        /// Gives the chosen radio, else the first, the keyboard; or the
        /// drop-down that shows in their place.
        pub(super) fn focus_chosen(&self) -> bool {
            if let Some(drop_down) = self.drop_down.get().filter(|menu| menu.is_child_visible()) {
                return drop_down.grab_focus();
            }
            let radios = self.radios.borrow();
            let chosen = radios.iter().find(|radio| radio.is_active()).or(radios.first());
            chosen.is_some_and(|radio| radio.is_sensitive() && radio.grab_focus())
        }

        /// Keeps the page where it is scrolled to while GTK moves the
        /// keyboard from the hidden version to the shown one, which it does
        /// in the same frame: a viewport scrolls to what takes the keyboard.
        fn hold_page(&self) {
            let viewport = self.obj().ancestor(gtk::Viewport::static_type());
            let viewport = viewport.and_downcast::<gtk::Viewport>();
            if let Some(viewport) = viewport.filter(gtk::Viewport::is_scroll_to_focus) {
                viewport.set_scroll_to_focus(false);
                glib::idle_add_local_once(move || viewport.set_scroll_to_focus(true));
            }
        }

        /// The cards or segments.
        fn cards(&self) -> gtk::Widget {
            self.obj().first_child().expect("the group holds its cards")
        }

        /// The drop-down, when `width` pixels are too few for the segments,
        /// even each only as wide as its label ([`SegmentsLayout`]).
        fn drop_down_in(&self, width: i32) -> Option<&gtk::MenuButton> {
            self.drop_down.get().filter(|_| {
                let (segments, _, _, _) = self.cards().measure(gtk::Orientation::Horizontal, -1);
                (0..segments).contains(&width)
            })
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RadioCards {
        const NAME: &'static str = "OxRadioCards";
        type Type = super::RadioCards;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_accessible_role(gtk::AccessibleRole::RadioGroup);
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for RadioCards {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for RadioCards {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let cards = self.cards();
            if orientation == gtk::Orientation::Vertical {
                return match self.drop_down_in(for_size) {
                    Some(drop_down) => drop_down.measure(orientation, for_size),
                    None => cards.measure(orientation, for_size),
                };
            }
            let (minimum, natural, _, _) = cards.measure(orientation, for_size);
            let narrowest = self.drop_down.get().map_or(minimum, |drop_down| {
                minimum.min(drop_down.measure(orientation, -1).0)
            });
            (narrowest, natural, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let cards = self.cards();
            let Some(drop_down) = self.drop_down.get() else {
                cards.allocate(width, height, baseline, None);
                return;
            };
            let squeezed = self.drop_down_in(width).is_some();
            let had_keyboard = self.obj().focus_child().is_some();
            let swapped = drop_down.is_child_visible() != squeezed;
            cards.set_child_visible(!squeezed);
            drop_down.set_child_visible(squeezed);
            let shown = if squeezed { drop_down.upcast_ref() } else { &cards };
            shown.allocate(width, height, baseline, None);
            if swapped && had_keyboard {
                self.hold_page();
            }
        }

        fn focus(&self, direction: gtk::DirectionType) -> bool {
            let widget = self.obj();
            match direction {
                gtk::DirectionType::TabForward | gtk::DirectionType::TabBackward => {
                    if widget.focus_child().is_some() {
                        // The group is one stop: Tab leaves it.
                        return false;
                    }
                    self.focus_chosen()
                }
                _ => widget
                    .first_child()
                    .is_some_and(|child| child.child_focus(direction)),
            }
        }

        /// A search that jumps to the row lands on the chosen radio.
        fn grab_focus(&self) -> bool {
            self.focus_chosen()
        }
    }
}

glib::wrapper! {
    /// Cards whose radio buttons are one group and one Tab stop.
    pub(crate) struct RadioCards(ObjectSubclass<imp::RadioCards>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl RadioCards {
    /// Holds `cards`, whose cards show `radios`, one group.
    pub(crate) fn new(cards: &impl IsA<gtk::Widget>, radios: Vec<gtk::CheckButton>) -> Self {
        let widget: Self = glib::Object::new();
        cards.set_parent(&widget);
        for (position, radio) in radios.iter().enumerate() {
            let position = u32::try_from(position).expect("a group has a few radios");
            radio.connect_toggled(glib::clone!(
                #[weak]
                widget,
                move |radio| {
                    if radio.is_active() {
                        widget.imp().chosen(position);
                    }
                }
            ));
        }
        widget.imp().radios.replace(radios);
        widget.choose_with_arrow_keys();
        widget
    }

    /// Joined segments of the options `labels`, the first chosen: a
    /// drop-down's few options all in view (Windows 11's segmented
    /// control). The chosen one is raised and carries an accent pill.
    /// Narrower than the segments, it is a drop-down of the same options.
    pub(crate) fn segments(labels: &[String]) -> Self {
        let row = gtk::Box::builder()
            .valign(gtk::Align::Center)
            .css_classes(["segments"])
            .build();
        row.set_layout_manager(Some(glib::Object::new::<SegmentsLayout>()));
        let mut radios: Vec<gtk::CheckButton> = Vec::new();
        for label in labels {
            let radio = segment(label, radios.first());
            row.append(&radio);
            radios.push(radio);
        }
        if let Some(first) = radios.first() {
            first.set_active(true);
        }
        let segments = Self::new(&row, radios);
        let ChoiceButton { button, choices } = ChoiceButton::new(labels);
        button.set_halign(gtk::Align::Start);
        button.set_child_visible(false);
        button.add_css_class("for-segments");
        button.set_parent(&segments);
        segments
            .bind_property("selected", &choices, "selected")
            .bidirectional()
            .build();
        let _ = segments.imp().drop_down.set(button);
        segments
    }

    /// The drop-down that takes the segments' place where they do not fit;
    /// cards have none.
    pub(crate) fn drop_down(&self) -> Option<&gtk::MenuButton> {
        self.imp().drop_down.get()
    }

    /// The chosen segment's label, for tests.
    #[cfg(test)]
    pub(crate) fn chosen_label(&self) -> String {
        let options = self.options();
        options.get(self.selected() as usize).cloned().unwrap_or_default()
    }

    /// Every segment's label, left to right, for tests.
    #[cfg(test)]
    pub(crate) fn options(&self) -> Vec<String> {
        let radios = self.imp().radios.borrow();
        radios.iter().map(segment_text).collect()
    }

    /// Chooses the segment labelled `label` as a click on it does, for
    /// tests.
    ///
    /// # Panics
    ///
    /// When no segment is labelled `label`.
    #[cfg(test)]
    pub(crate) fn choose_labelled(&self, label: &str) {
        let radio = self.segment_labelled(label);
        radio.activate();
    }

    /// The radio of the segment labelled `label`, for tests.
    ///
    /// # Panics
    ///
    /// When no segment is labelled `label`.
    #[cfg(test)]
    pub(crate) fn segment_labelled(&self, label: &str) -> gtk::CheckButton {
        let position = self.options().iter().position(|option| option == label);
        let radios = self.imp().radios.borrow();
        let radio = position.and_then(|position| radios.get(position));
        radio
            .cloned()
            .unwrap_or_else(|| panic!("the segments offer {label:?}"))
    }

    /// Left and Up choose the previous radio, Right and Down the next,
    /// wrapping round, and move the keyboard to it.
    fn choose_with_arrow_keys(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = widget)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| {
                // Caps Lock and Num Lock make no other key: only the
                // shortcut modifiers do, as GTK's own accelerators count
                // them.
                if modifiers.intersects(gtk::accelerator_get_default_mod_mask()) {
                    return glib::Propagation::Proceed;
                }
                let step: isize = match key {
                    gdk::Key::Left | gdk::Key::KP_Left | gdk::Key::Up | gdk::Key::KP_Up => -1,
                    gdk::Key::Right | gdk::Key::KP_Right | gdk::Key::Down | gdk::Key::KP_Down => 1,
                    _ => return glib::Propagation::Proceed,
                };
                if widget.step_choice(step) {
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
        ));
        self.add_controller(keys);
    }

    /// Chooses the radio `step` places from the chosen one, wrapping round
    /// and passing over disabled ones; false when no radio has the
    /// keyboard. It steps from the chosen radio, not the focused one, as a
    /// redraw can choose another radio while the keyboard stays put.
    fn step_choice(&self, step: isize) -> bool {
        let radios = self.imp().radios.borrow().clone();
        let Some(focused) = radios.iter().position(WidgetExt::has_focus) else {
            return false;
        };
        let current = radios
            .iter()
            .position(CheckButtonExt::is_active)
            .unwrap_or(focused);
        let count = radios.len().cast_signed();
        let mut index = current.cast_signed();
        for _ in 1..count {
            index = (index + step).rem_euclid(count);
            let radio = &radios[index.cast_unsigned()];
            if radio.is_sensitive() && radio.is_visible() {
                radio.grab_focus();
                radio.activate();
                break;
            }
        }
        true
    }
}

/// Makes `card` a card of `radio`: a click on `target`, the card or a part
/// of it, chooses it, and the chosen card is outlined.
pub(super) fn choose_by_card(
    card: &impl IsA<gtk::Widget>,
    target: &impl IsA<gtk::Widget>,
    radio: &gtk::CheckButton,
) {
    let card = card.upcast_ref::<gtk::Widget>();
    let click = gtk::GestureClick::new();
    click.connect_released(glib::clone!(
        #[weak]
        radio,
        move |_, _, _, _| {
            radio.activate();
        }
    ));
    target.add_controller(click);
    radio.connect_active_notify(glib::clone!(
        #[weak]
        card,
        move |radio| {
            if radio.is_active() {
                card.add_css_class(CHOSEN_CLASS);
            } else {
                card.remove_css_class(CHOSEN_CLASS);
            }
        }
    ));
}

/// The pixels between two segments.
const SEGMENT_GAP: i32 = 1;

/// The shown children of `widget`, the segments.
fn shown_children(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut shown = Vec::new();
    let mut child = widget.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if widget.should_layout() {
            shown.push(widget);
        }
    }
    shown
}

/// The width each of `segments` needs for its label.
fn label_widths(segments: &[gtk::Widget]) -> Vec<i32> {
    let widths = segments.iter();
    widths
        .map(|segment| segment.measure(gtk::Orientation::Horizontal, -1).1)
        .collect()
}

/// The gaps between `count` segments.
fn gaps(count: i32) -> i32 {
    SEGMENT_GAP * (count - 1).max(0)
}

/// The narrowest `widths` fit in side by side, each as wide as its own
/// label, and their width all as wide as the widest, gaps included.
fn own_and_equal(widths: &[i32]) -> (i32, i32) {
    let count = i32::try_from(widths.len()).unwrap_or(0);
    let widest = widths.iter().copied().max().unwrap_or(0);
    (
        widths.iter().sum::<i32>() + gaps(count),
        widest * count + gaps(count),
    )
}

/// The widths of segments whose labels need `labels` in `width` pixels:
/// all equal where that fits, else each its label's own; the room left
/// is shared alike, its last pixels to the first segments.
fn segment_widths(labels: &[i32], width: i32) -> Vec<i32> {
    let (own, equal) = own_and_equal(labels);
    let count = i32::try_from(labels.len()).unwrap_or(0).max(1);
    let equal_fits = width >= equal;
    let used = if equal_fits { gaps(count) } else { own };
    let spare = (width - used).max(0);
    let shares = (0..count).map(|index| spare / count + i32::from(index < spare % count));
    let bases = labels.iter().map(|label| if equal_fits { 0 } else { *label });
    bases.zip(shares).map(|(base, share)| base + share).collect()
}

mod layout {
    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::{label_widths, own_and_equal, segment_widths, shown_children, SEGMENT_GAP};

    /// Private state of [`super::SegmentsLayout`]: none.
    #[derive(Debug, Default)]
    pub(crate) struct SegmentsLayout;

    #[glib::object_subclass]
    impl ObjectSubclass for SegmentsLayout {
        const NAME: &'static str = "OxSegmentsLayout";
        type Type = super::SegmentsLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for SegmentsLayout {}

    impl LayoutManagerImpl for SegmentsLayout {
        fn request_mode(&self, _widget: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::ConstantSize
        }

        /// Horizontally, the segments each as wide as its label at least,
        /// and all as wide as the widest naturally.
        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            _for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let segments = shown_children(widget);
            if orientation == gtk::Orientation::Horizontal {
                let (own, equal) = own_and_equal(&label_widths(&segments));
                return (own, equal, -1, -1);
            }
            let heights = segments.iter().map(|segment| segment.measure(orientation, -1));
            heights.fold((0, 0, -1, -1), |(minimum, natural, _, _), (low, high, _, _)| {
                (minimum.max(low), natural.max(high), -1, -1)
            })
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            let segments = shown_children(widget);
            let widths = segment_widths(&label_widths(&segments), width);
            let rtl = widget.direction() == gtk::TextDirection::Rtl;
            let mut left = 0;
            for (segment, segment_width) in segments.iter().zip(widths) {
                let x = if rtl { width - left - segment_width } else { left };
                segment.size_allocate(&gtk::Allocation::new(x, 0, segment_width, height), baseline);
                left += segment_width + SEGMENT_GAP;
            }
        }
    }
}

glib::wrapper! {
    /// Lays segments out side by side, all as wide as the widest wherever
    /// that fits, as Windows 11's segmented control draws them. Where it
    /// does not, as in the narrowest window, each is as wide as its own
    /// label needs, so the row keeps its segments rather than show their
    /// drop-down: that is the segments' minimum width, and equal widths
    /// their natural one.
    pub(crate) struct SegmentsLayout(ObjectSubclass<layout::SegmentsLayout>)
        @extends gtk::LayoutManager;
}

/// One segment: a radio of the group of `first`, showing `label` on one
/// line in its middle, with the accent pill over its bottom edge, which
/// only the chosen segment's style shows. Screen readers hear it as a
/// radio named `label`.
fn segment(label: &str, first: Option<&gtk::CheckButton>) -> gtk::CheckButton {
    // The chosen segment's label is semibold, which is wider: an unseen
    // semibold label holds that room in every segment, so choosing another
    // one never changes the segments' width, nor what fits in the row.
    let room = gtk::Label::builder()
        .label(label)
        .opacity(0.0)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .css_classes(["segment-room"])
        .build();
    // Not wrapped nor justified: Pango centres such a line at a fraction of
    // a pixel, and GTK then cuts the edge of its last letter.
    let text = gtk::Label::new(Some(label));
    let pill = gtk::Box::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::End)
        .can_target(false)
        .css_classes(["segment-pill"])
        .build();
    let content = gtk::Overlay::builder().child(&room).hexpand(true).build();
    content.add_overlay(&text);
    content.add_overlay(&pill);
    let radio = gtk::CheckButton::builder()
        .child(&content)
        .accessible_role(gtk::AccessibleRole::Radio)
        .css_classes([SEGMENT_CLASS])
        .build();
    radio.update_property(&[gtk::accessible::Property::Label(label)]);
    radio.set_group(first);
    radio
}

/// What the segment or radio button `radio` shows, for tests.
#[cfg(test)]
fn segment_text(radio: &gtk::CheckButton) -> String {
    let first = radio.child().and_then(|content| content.first_child());
    let label = first.and_downcast::<gtk::Label>().map(|label| label.text());
    label
        .or_else(|| radio.label())
        .map(Into::into)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::segment_widths;

    /// Equal widths wherever they fit, the room shared out to the last
    /// pixel; else each label's own width and an equal share of the rest.
    ///
    /// parity: SET-019
    #[test]
    fn segments_are_equal_where_that_fits_and_their_labels_width_else() {
        // Labels of 40, 60 and 100 pixels: 302 equal, 202 each its own.
        let labels = [40, 60, 100];
        assert_eq!(segment_widths(&labels, 302), [100, 100, 100]);
        assert_eq!(segment_widths(&labels, 312), [104, 103, 103]);
        assert_eq!(segment_widths(&labels, 301), [73, 93, 133]);
        assert_eq!(segment_widths(&labels, 202), [40, 60, 100]);
        assert_eq!(segment_widths(&[50, 50], 101), [50, 50]);
        assert_eq!(segment_widths(&[], 100), Vec::<i32>::new());
    }
}
