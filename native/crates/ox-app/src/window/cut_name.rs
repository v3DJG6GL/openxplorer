// SPDX-License-Identifier: AGPL-3.0-only
//! A file's name on one line, cut in its middle where it is too long, so
//! that its beginning and its type stay readable: Quick preview's title.
//! It is cut here rather than by a label: Pango leaves what is left of the
//! line as a gap after an ellipsis in the middle.

use gtk::glib;
use gtk::pango;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::RefCell;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    /// Private state of [`super::CutName`].
    #[derive(Debug, Default)]
    pub(crate) struct CutName {
        /// The whole name.
        pub(super) name: RefCell<String>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for CutName {
        const NAME: &'static str = "OxCutName";
        type Type = super::CutName;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("label");
            klass.set_accessible_role(gtk::AccessibleRole::Label);
        }
    }

    impl ObjectImpl for CutName {}

    impl WidgetImpl for CutName {
        /// As wide as the whole name, and at least as a label cut in its
        /// middle: three characters and the ellipsis.
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let layout = self.obj().create_pango_layout(Some(&self.name.borrow()));
            let (width, height) = layout.pixel_size();
            if orientation == gtk::Orientation::Vertical {
                return (height, height, -1, -1);
            }
            layout.set_text("…");
            let character = self
                .obj()
                .pango_context()
                .metrics(None, None)
                .approximate_char_width();
            let least = layout.pixel_size().0 + 3 * character / gtk::pango::SCALE;
            (least.min(width), width, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let name = self.obj();
            let layout = name.fitted_layout();
            let top = (name.height() - layout.pixel_size().1) / 2;
            #[expect(clippy::cast_precision_loss, reason = "a line's place, in pixels")]
            snapshot.translate(&gtk::graphene::Point::new(0.0, top as f32));
            snapshot.append_layout(&layout, &name.color());
        }
    }
}

glib::wrapper! {
    /// A file's name on one line, cut in its middle where it is too long.
    pub(crate) struct CutName(ObjectSubclass<imp::CutName>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl CutName {
    pub(crate) fn new(css_class: &str) -> Self {
        let name: Self = glib::Object::new();
        name.add_css_class(css_class);
        name
    }

    /// Shows `name`, which screen readers read whole.
    pub(crate) fn set_text(&self, name: &str) {
        self.imp().name.replace(name.to_owned());
        self.update_property(&[gtk::accessible::Property::Label(name)]);
        self.queue_resize();
    }

    /// The name as it is drawn at the width it has.
    fn fitted_layout(&self) -> pango::Layout {
        let name = self.imp().name.borrow();
        let layout = self.create_pango_layout(None);
        layout.set_wrap(pango::WrapMode::WordChar);
        layout.set_width(self.width().max(1) * pango::SCALE);
        let cut = cut_in_the_middle(&layout, &name, 1);
        layout.set_text(cut.as_deref().unwrap_or(&name));
        layout
    }

    /// The name as it is drawn, and how much of its width that leaves
    /// free, for tests.
    #[cfg(test)]
    pub(crate) fn drawn(&self) -> (String, i32) {
        let layout = self.fitted_layout();
        (layout.text().into(), self.width() - layout.pixel_size().0)
    }
}

/// `name` with as little as possible of its middle replaced by "…", so it
/// takes at most `lines` lines of `layout`, two thirds of what is left
/// from its beginning and one from its end, its type; `None` when it fits
/// whole. It is cut only where the text cursor can stand, never inside a
/// character, such as between a letter and its vowel sign.
fn cut_in_the_middle(layout: &pango::Layout, name: &str, lines: i32) -> Option<String> {
    layout.set_text(name);
    if layout.line_count() <= lines {
        return None;
    }
    let text = gtk::TextBuffer::builder().text(name).build();
    let mut starts: Vec<usize> = (0..)
        .zip(name.char_indices())
        .filter(|(at, _)| text.iter_at_offset(*at).is_cursor_position())
        .map(|(_, (byte, _))| byte)
        .collect();
    starts.push(name.len());
    let characters = starts.len() - 1;
    let keeping = |kept: usize| {
        let end = kept / 3;
        let (head, tail) = (starts[kept - end], starts[characters - end]);
        format!("{}…{}", name[..head].trim_end(), name[tail..].trim_start())
    };
    let (mut fits, mut too_many) = (0, characters);
    while too_many - fits > 1 {
        let kept = usize::midpoint(fits, too_many);
        layout.set_text(&keeping(kept));
        if layout.line_count() <= lines {
            fits = kept;
        } else {
            too_many = kept;
        }
    }
    Some(keeping(fits))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name too long for its line loses its middle and leaves no gap: at
    /// most the room of the next characters is free, at the line's end.
    ///
    /// parity: PROP-012
    #[gtk::test]
    fn a_long_name_is_cut_in_its_middle_without_a_gap() {
        const NAME: &str = "Harbour at dusk.jpg";
        let name = CutName::new("quick-preview-title");
        name.set_text(NAME);
        let (least, whole, ..) = name.measure(gtk::Orientation::Horizontal, -1);
        assert!(least < whole / 2, "it gives way: {least} of {whole}");
        name.allocate(whole, 20, -1, None);
        assert_eq!(name.drawn().0, NAME, "whole where it fits");
        for width in whole / 2..whole {
            name.allocate(width, 20, -1, None);
            let (drawn, free) = name.drawn();
            let (head, tail) = drawn.split_once('…').expect("an ellipsis");
            assert!(NAME.starts_with(head) && NAME.ends_with(tail), "{drawn}");
            assert!(!head.ends_with(' ') && !tail.starts_with(' '), "{drawn}");
            assert!(
                (0..=whole / 6).contains(&free),
                "{drawn} leaves {free} of {width}"
            );
        }
    }
}
