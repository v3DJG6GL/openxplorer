// SPDX-License-Identifier: AGPL-3.0-only
//! The dots of an item's colour tags ([`ox_core::tags`]): one 8 px circle
//! per colour, drawn by the skin's `.tag-dot` rule, never in code, by the
//! item's name and in the item menu's Tags.

use gtk::glib;
use gtk::prelude::*;
use ox_core::tags::{ColourTags, TagColour};

/// The CSS class of the box that holds an item's dots.
pub(crate) const TAG_DOTS_CLASS: &str = "tag-dots";

/// The CSS class of dots that overlap by half, as on an icon with a Git
/// badge.
pub(crate) const STACKED_DOTS_CLASS: &str = "stacked";

mod imp {
    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    /// A box that draws its first child last, so where its dots overlap
    /// each lies under the one before it.
    #[derive(Debug, Default)]
    pub(crate) struct TagDots;

    #[glib::object_subclass]
    impl ObjectSubclass for TagDots {
        const NAME: &'static str = "OxTagDots";
        type Type = super::TagDots;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for TagDots {}

    impl WidgetImpl for TagDots {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let mut dot = widget.last_child();
            while let Some(shown) = dot {
                widget.snapshot_child(&shown, snapshot);
                dot = shown.prev_sibling();
            }
        }
    }

    impl BoxImpl for TagDots {}
}

glib::wrapper! {
    /// The dots of one item.
    pub(crate) struct TagDots(ObjectSubclass<imp::TagDots>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

/// One colour's dot.
pub(crate) fn tag_dot(colour: TagColour) -> gtk::Box {
    let dot = gtk::Box::builder()
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Center)
        .css_classes(["tag-dot", tag_class(colour)])
        .build();
    dot.set_accessible_role(gtk::AccessibleRole::Presentation);
    dot
}

/// The class that gives a dot its colour, such as `tag-red`.
fn tag_class(colour: TagColour) -> &'static str {
    match colour {
        TagColour::Red => "tag-red",
        TagColour::Orange => "tag-orange",
        TagColour::Yellow => "tag-yellow",
        TagColour::Green => "tag-green",
        TagColour::Blue => "tag-blue",
        TagColour::Purple => "tag-purple",
        TagColour::Gray => "tag-gray",
    }
}

/// An empty, hidden box for an item's dots.
pub(crate) fn tag_dots_box() -> gtk::Box {
    let dots: TagDots = glib::Object::builder()
        .property("spacing", 2)
        .property("valign", gtk::Align::Center)
        .property("visible", false)
        .build();
    dots.add_css_class(TAG_DOTS_CLASS);
    dots.upcast()
}

/// Shows `colours` in `dots`, a box from [`tag_dots_box`], hidden while
/// there are none or colour tags are off. Its tooltip and accessible
/// name list the colours by name.
pub(crate) fn show_tag_dots(dots: &gtk::Box, colours: Option<ColourTags>) {
    let colours = colours.filter(|_| ox_core::tags::enabled()).unwrap_or_default();
    let shown: Vec<TagColour> = dots
        .observe_children()
        .into_iter()
        .filter_map(Result::ok)
        .filter_map(|child| child.downcast::<gtk::Widget>().ok())
        .filter_map(|child| {
            TagColour::ALL
                .into_iter()
                .find(|colour| child.has_css_class(tag_class(*colour)))
        })
        .collect();
    if shown == colours.iter().collect::<Vec<_>>() {
        dots.set_visible(!colours.is_empty());
        return;
    }
    while let Some(child) = dots.first_child() {
        dots.remove(&child);
    }
    for colour in colours.iter() {
        dots.append(&tag_dot(colour));
    }
    let names = colours.labels();
    dots.set_tooltip_text((!names.is_empty()).then_some(names.as_str()));
    dots.update_property(&[gtk::accessible::Property::Label(&names)]);
    dots.set_visible(!colours.is_empty());
}

/// The choices of Search options' Tag, in the menu and the search filter
/// bar: Any tag, then the colours.
pub(crate) fn tag_option_labels() -> Vec<&'static str> {
    std::iter::once(ox_core::i18n::gettext_static("Any tag"))
        .chain(TagColour::ALL.map(TagColour::label))
        .collect()
}
