// SPDX-License-Identifier: AGPL-3.0-only
//! A choice shown as segments where the row has room for them, and as a
//! drop-down where not.
//!
//! Two to four short options are segments ([`RadioCards::segments`]). In a
//! page too narrow for every label on one line, with a long language or
//! large text, the same choice is a drop-down. Both are bound to the preference, and only one shows.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::radio_cards::RadioCards;

mod imp {
    use std::cell::OnceCell;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::RadioCards;

    /// Private state of [`super::FittingChoice`].
    #[derive(Debug, Default)]
    pub(crate) struct FittingChoice {
        /// The segments and the drop-down.
        pub(super) controls: OnceCell<(RadioCards, gtk::MenuButton)>,
    }

    impl FittingChoice {
        fn controls(&self) -> &(RadioCards, gtk::MenuButton) {
            self.controls.get().expect("FittingChoice::new sets the controls")
        }

        /// The control that shows in `width` pixels: the segments while
        /// every label fits on its line.
        fn shown_in(&self, width: i32) -> &gtk::Widget {
            let (segments, button) = self.controls();
            let (_, whole, ..) = segments.measure(gtk::Orientation::Horizontal, -1);
            if width < 0 || width >= whole {
                segments.upcast_ref()
            } else {
                button.upcast_ref()
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for FittingChoice {
        const NAME: &'static str = "OxFittingChoice";
        type Type = super::FittingChoice;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for FittingChoice {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for FittingChoice {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Vertical {
                let (minimum, natural, ..) = self.shown_in(for_size).measure(orientation, for_size);
                return (minimum, natural, -1, -1);
            }
            let (segments, button) = self.controls();
            let (_, whole, ..) = segments.measure(orientation, -1);
            let (least, ..) = button.measure(orientation, -1);
            (least.min(whole), whole, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let (segments, button) = self.controls();
            let shown = self.shown_in(width).clone();
            for control in [segments.upcast_ref::<gtk::Widget>(), button.upcast_ref()] {
                control.set_child_visible(*control == shown);
            }
            shown.allocate(width, height, baseline, None);
        }
    }
}

glib::wrapper! {
    /// Segments, or a drop-down where they have no room.
    pub(crate) struct FittingChoice(ObjectSubclass<imp::FittingChoice>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl FittingChoice {
    /// The choice as `segments`, or as the drop-down `button`.
    pub(super) fn new(segments: RadioCards, button: gtk::MenuButton) -> Self {
        let choice: Self = glib::Object::new();
        segments.set_parent(&choice);
        button.set_parent(&choice);
        choice.add_css_class("fitting-choice");
        choice
            .imp()
            .controls
            .set((segments, button))
            .expect("a new choice has no controls yet");
        choice.set_valign(gtk::Align::Center);
        choice
    }

    /// The segments and the drop-down.
    pub(super) fn controls(&self) -> (RadioCards, gtk::MenuButton) {
        self.imp().controls.get().expect("set by new").clone()
    }
}
