// SPDX-License-Identifier: AGPL-3.0-only
//! The words of Fill window's title bar: the line with the file's name and
//! "n of m", and under it the header's second line, which never makes the
//! bar higher. Where large text leaves no room under the name it goes
//! after it, and where less than [`FACTS_LEAST`] characters of it would
//! show, it does not.

use gtk::glib;
use gtk::prelude::*;

/// The fewest characters the second line shows: a type and a size, "PDF
/// Document · 2.6 KB".
const FACTS_LEAST: i32 = 24;

mod imp {
    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{graphene, gsk};

    /// Private state of [`super::TitleLines`]: none.
    #[derive(Debug, Default)]
    pub(crate) struct TitleLines;

    #[glib::object_subclass]
    impl ObjectSubclass for TitleLines {
        const NAME: &'static str = "OxQuickTitleLines";
        type Type = super::TitleLines;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for TitleLines {}

    /// The name's line and the one under it.
    fn lines(words: &gtk::Widget) -> Option<(gtk::Widget, gtk::Widget)> {
        let name = words.first_child()?;
        let facts = name.next_sibling()?;
        Some((name, facts))
    }

    impl LayoutManagerImpl for TitleLines {
        fn request_mode(&self, _words: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::ConstantSize
        }

        /// The name's line: only what it leaves is the second line's.
        fn measure(
            &self,
            words: &gtk::Widget,
            orientation: gtk::Orientation,
            _for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let (least, natural, _, _) =
                lines(words).map_or((0, 0, -1, -1), |(name, _)| name.measure(orientation, -1));
            (least, natural, -1, -1)
        }

        fn allocate(&self, words: &gtk::Widget, width: i32, height: i32, _baseline: i32) {
            let Some((name, facts)) = lines(words) else {
                return;
            };
            let size = |line: &gtk::Widget, orientation| line.measure(orientation, -1);
            let (name_height, facts_height) = (
                size(&name, gtk::Orientation::Vertical).1,
                size(&facts, gtk::Orientation::Vertical).1,
            );
            let under = name_height + facts_height <= height;
            let beside = size(&name, gtk::Orientation::Horizontal).1 + super::super::NAME_SPACING;
            let room = if under { width } else { width - beside };
            let shown = facts.should_layout() && room >= size(&facts, gtk::Orientation::Horizontal).0;
            facts.set_child_visible(shown);
            let place = |line: &gtk::Widget, x: i32, y: i32, width: i32, height: i32| {
                #[expect(clippy::cast_precision_loss, reason = "a line's place, in pixels")]
                let at = graphene::Point::new(x as f32, y as f32);
                line.allocate(width, height, -1, Some(gsk::Transform::new().translate(&at)));
            };
            if shown && under {
                let top = (height - name_height - facts_height) / 2;
                place(&name, 0, top, width, name_height);
                place(&facts, 0, top + name_height, width, facts_height);
                return;
            }
            let name_width = if shown { width - room } else { width };
            let rtl = words.direction() == gtk::TextDirection::Rtl;
            place(
                &name,
                if rtl { width - name_width } else { 0 },
                (height - name_height) / 2,
                name_width,
                name_height,
            );
            if shown {
                place(
                    &facts,
                    if rtl { 0 } else { name_width },
                    (height - facts_height) / 2,
                    room,
                    facts_height,
                );
            }
        }
    }
}

glib::wrapper! {
    /// Lays out the words of Fill window's title bar.
    pub(crate) struct TitleLines(ObjectSubclass<imp::TitleLines>)
        @extends gtk::LayoutManager;
}

/// Lays `facts`, the header's second line, and the name's line before it
/// out as Fill window's title bar has them, or as the card has.
pub(super) fn float(facts: &gtk::Label, floats: bool) {
    let Some(words) = facts.parent() else {
        return;
    };
    if floats {
        facts.set_width_chars(FACTS_LEAST);
        words.set_valign(gtk::Align::Fill);
        words.set_layout_manager(Some(glib::Object::new::<TitleLines>()));
    } else {
        facts.set_width_chars(-1);
        facts.set_child_visible(true);
        words.set_valign(gtk::Align::Center);
        words.set_layout_manager(Some(gtk::BoxLayout::new(gtk::Orientation::Vertical)));
    }
}
