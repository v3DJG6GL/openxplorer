// SPDX-License-Identifier: AGPL-3.0-only
//! Places the right-click menu's preview on its page: a column of a fixed
//! width beside the settings where they keep enough room, else a card
//! above them that stays at the top while they scroll.
//!
//! The page decides by the width it is really given, so the settings are
//! never squeezed whatever else the window shows, and the preview is in
//! one place only. The card sits over the page's scroller, at the place an
//! empty box of its height keeps free among the settings, until that place
//! scrolls away; then it stays at the top, as CSS `position: sticky`. Open,
//! it is as tall as its content, the whole menu showing; dragging its lower
//! edge, or a low window, draws the menu smaller
//! ([`super::preview_card_size`]).

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};

use super::menu_preview::MenuPreview;
use crate::window::scrolled_value;

/// The preview column's width.
pub(super) const COLUMN_WIDTH: i32 = 400;

/// The least width the settings keep beside the column, which a command's
/// name and its three places side by side take: with less, the preview is
/// the card above them.
const LEAST_SETTINGS_WIDTH: i32 = 600;

/// The class of the page while the preview is a column beside it.
const COLUMNS_CLASS: &str = "two-columns";

/// Room kept between the card and a setting the keyboard moves to.
const FOCUS_MARGIN: f32 = 8.0;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::{gsk, MenuPreview, COLUMN_WIDTH, LEAST_SETTINGS_WIDTH};

    /// The parts of the page, set once it is made.
    #[derive(Debug)]
    pub(super) struct Parts {
        /// The settings, which scroll.
        pub(super) scroller: gtk::ScrolledWindow,
        /// The preview, in the column or the card.
        pub(super) preview: MenuPreview,
        /// The empty box among the settings the card sits over.
        pub(super) place: gtk::Box,
    }

    /// Private state of [`super::PreviewHost`].
    #[derive(Debug, Default)]
    pub(crate) struct PreviewHost {
        pub(super) parts: OnceCell<Parts>,
        /// Whether the preview is the column.
        pub(super) in_columns: Cell<bool>,
        /// Whether a change of the layout waits for the allocation to end.
        change_waits: Cell<bool>,
        /// Where the card's lower edge is, 0 while the preview is the
        /// column.
        pub(super) card_bottom: Cell<i32>,
        /// Hears the keyboard move, in the window the page is in, which
        /// it does not keep.
        focus_handler: RefCell<Option<(glib::WeakRef<gtk::Window>, glib::SignalHandlerId)>>,
    }

    impl PreviewHost {
        pub(super) fn parts(&self) -> &Parts {
            self.parts.get().expect("PreviewHost::new sets the parts")
        }

        /// The page's own children: the settings, the column, the card.
        fn children(&self) -> [gtk::Widget; 3] {
            let parts = self.parts();
            [
                parts.scroller.clone().upcast(),
                parts.preview.column.clone().upcast(),
                parts.preview.card.clone().upcast(),
            ]
        }

        /// Lays the page out again after this allocation: changing the
        /// layout during one would start it again.
        fn change_later(&self) {
            if self.change_waits.replace(true) {
                return;
            }
            glib::idle_add_local_once(glib::clone!(
                #[weak(rename_to = host)]
                self.obj(),
                move || {
                    host.imp().change_waits.set(false);
                    host.fit(host.width());
                }
            ));
        }

        /// The card's height, `card_width` wide in a page `height` tall,
        /// and the menu's scale in it.
        fn card_fit(&self, card_width: i32, height: i32) -> (f64, i32) {
            self.parts().preview.card_fit(card_width, height)
        }

        /// Puts the card over its place among the settings, or at the top
        /// once that has scrolled away.
        fn allocate_card(&self, width: i32, height: i32) {
            let parts = self.parts();
            let bounds = parts.place.compute_bounds(&*self.obj());
            #[expect(clippy::cast_possible_truncation, reason = "a page is a few thousand pixels")]
            let (x, y, card_width) = bounds.map_or((0, 0, width), |bounds| {
                (
                    bounds.x().round() as i32,
                    bounds.y().round() as i32,
                    bounds.width().round() as i32,
                )
            });
            let (least_width, ..) = parts.preview.card.measure(gtk::Orientation::Horizontal, -1);
            let card_width = card_width.max(least_width);
            let (scale, card_height) = self.card_fit(card_width, height);
            #[expect(clippy::float_cmp, reason = "the scale set is the very value")]
            if scale != parts.preview.menu_scale() {
                self.change_later();
            }
            let y = y.max(0);
            self.card_bottom.set(y + card_height);
            parts
                .preview
                .card
                .allocate(card_width, card_height, -1, Some(at(x, y)));
            if parts.place.height_request() != card_height {
                self.change_later();
            }
        }
    }

    /// Whether a page `width` wide leaves the settings enough room beside
    /// the column.
    fn has_room_for_columns(width: i32) -> bool {
        width - COLUMN_WIDTH >= LEAST_SETTINGS_WIDTH
    }

    /// A child's place at `x`, `y`.
    #[expect(clippy::cast_precision_loss, reason = "a page is a few thousand pixels")]
    fn at(x: i32, y: i32) -> gsk::Transform {
        gsk::Transform::new().translate(&gtk::graphene::Point::new(x as f32, y as f32))
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PreviewHost {
        const NAME: &'static str = "OxPreviewHost";
        type Type = super::PreviewHost;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for PreviewHost {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for PreviewHost {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::ConstantSize
        }

        /// What the settings ask for: the preview goes where there is
        /// room, and never sets how small the window can be.
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            self.parts().scroller.measure(orientation, for_size)
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            let parts = self.parts();
            let in_columns = self.in_columns.get();
            if has_room_for_columns(width) != in_columns {
                self.change_later();
            }
            if in_columns && width > COLUMN_WIDTH {
                let settings = width - COLUMN_WIDTH;
                let is_rtl = self.obj().direction() == gtk::TextDirection::Rtl;
                let (settings_x, column_x) = if is_rtl { (COLUMN_WIDTH, 0) } else { (0, settings) };
                parts
                    .scroller
                    .allocate(settings, height, -1, Some(at(settings_x, 0)));
                parts
                    .preview
                    .column
                    .allocate(COLUMN_WIDTH, height, -1, Some(at(column_x, 0)));
                self.card_bottom.set(0);
            } else {
                parts.scroller.allocate(width, height, -1, None);
                self.allocate_card(width, height);
            }
        }

        /// The page is about to show: laid out for the width it will get,
        /// so it does not change once on screen.
        fn map(&self) {
            let width = self.obj().parent().map_or(0, |parent| parent.width());
            if width > 0 {
                self.obj().fit(width);
            }
            self.parent_map();
        }

        fn root(&self) {
            self.parent_root();
            let Some(root) = self.obj().root().and_downcast::<gtk::Window>() else {
                return;
            };
            let id = root.connect_focus_widget_notify(glib::clone!(
                #[weak(rename_to = host)]
                self.obj(),
                move |_| host.uncover_focus_later()
            ));
            self.focus_handler.replace(Some((root.downgrade(), id)));
        }

        fn unroot(&self) {
            if let Some((root, id)) = self.focus_handler.take() {
                if let Some(root) = root.upgrade() {
                    root.disconnect(id);
                }
            }
            self.parent_unroot();
        }
    }

    impl super::PreviewHost {
        /// Lays the page out for `width`: the preview moves into the column
        /// or the card, and the card's place among the settings takes its
        /// height.
        pub(super) fn fit(&self, width: i32) {
            let imp = self.imp();
            let parts = imp.parts();
            let in_columns = has_room_for_columns(width);
            imp.in_columns.set(in_columns);
            parts.preview.show_in_column(in_columns);
            if in_columns {
                parts.preview.set_menu_scale(1.0);
            }
            let [_, column, card] = imp.children();
            column.set_visible(in_columns);
            card.set_visible(!in_columns);
            parts.place.set_visible(!in_columns);
            if in_columns {
                self.add_css_class(super::COLUMNS_CLASS);
            } else {
                self.remove_css_class(super::COLUMNS_CLASS);
                let place_width = parts.place.width();
                if place_width > 0 {
                    let (scale, card_height) = imp.card_fit(place_width, self.height());
                    parts.preview.set_menu_scale(scale);
                    parts.place.set_height_request(card_height);
                }
            }
        }
    }
}

/// Scrolls the settings in `scroller` for a wheel over the card, which
/// lies over them, unless the open card's `contents` under the pointer
/// still scroll that way.
fn wheel_for_the_settings(
    scroller: &gtk::ScrolledWindow,
    contents: &gtk::ScrolledWindow,
) -> gtk::EventControllerScroll {
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    // Before the contents, which keep every wheel to themselves.
    wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
    let settings = scroller.vadjustment();
    let inside = contents.vadjustment();
    wheel.connect_scroll(glib::clone!(
        #[weak]
        contents,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |wheel, _, _| {
            let scroll = wheel
                .current_event()
                .and_then(|event| event.downcast::<gdk::ScrollEvent>().ok());
            let Some(scroll) = scroll else {
                return glib::Propagation::Proceed;
            };
            let is_over_contents =
                contents.is_mapped() && contents.state_flags().contains(gtk::StateFlags::PRELIGHT);
            // Shift and the wheel scroll a wide menu sideways.
            let is_sideways = wheel
                .current_event_state()
                .contains(gdk::ModifierType::SHIFT_MASK);
            #[expect(clippy::float_cmp, reason = "an end keeps the very value")]
            let scrolls_inside = scrolled_value(&inside, &scroll) != inside.value();
            if is_over_contents && (is_sideways || scrolls_inside) {
                return glib::Propagation::Proceed;
            }
            settings.set_value(scrolled_value(&settings, &scroll));
            glib::Propagation::Stop
        }
    ));
    wheel
}

glib::wrapper! {
    /// A page with the right-click menu's preview.
    pub(crate) struct PreviewHost(ObjectSubclass<imp::PreviewHost>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl PreviewHost {
    /// The page of the settings in `scroller` with `preview` beside or
    /// above them, over the empty box `place` among them.
    pub(super) fn new(scroller: &gtk::ScrolledWindow, preview: MenuPreview, place: &gtk::Box) -> Self {
        let host: Self = glib::Object::new();
        host.add_css_class("preview-host");
        // The scroller first: the settings page scrolls it.
        scroller.set_parent(&host);
        preview.column.set_parent(&host);
        preview.card.set_parent(&host);
        scroller.vadjustment().connect_value_changed(glib::clone!(
            #[weak]
            host,
            move |_| host.queue_allocate()
        ));
        preview
            .card
            .add_controller(wheel_for_the_settings(scroller, &preview.contents));
        host.imp()
            .parts
            .set(imp::Parts {
                scroller: scroller.clone(),
                preview,
                place: place.clone(),
            })
            .expect("a new page has no parts yet");
        host.fit(0);
        host
    }

    /// The height the card covers at the top while the settings scroll.
    pub(super) fn covered_height(&self) -> i32 {
        let imp = self.imp();
        if imp.in_columns.get() {
            0
        } else {
            imp.parts().preview.card.height()
        }
    }

    /// Scrolls a setting the keyboard moved to out from under the card,
    /// once GTK has scrolled it into view.
    fn uncover_focus_later(&self) {
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = host)]
            self,
            move || host.uncover_focus()
        ));
    }

    fn uncover_focus(&self) {
        let imp = self.imp();
        let scroller = &imp.parts().scroller;
        let focus = self.root().and_then(|root| root.focus());
        let Some(focus) = focus.filter(|focus| focus.is_ancestor(scroller)) else {
            return;
        };
        let Some(top) = focus.compute_point(self, &graphene::Point::zero()) else {
            return;
        };
        #[expect(clippy::cast_precision_loss, reason = "a page is a few thousand pixels")]
        let covered = imp.card_bottom.get() as f32 + FOCUS_MARGIN - top.y();
        if imp.card_bottom.get() > 0 && covered > 0.0 {
            let adjustment = scroller.vadjustment();
            adjustment.set_value(adjustment.value() - f64::from(covered));
        }
    }

    /// The preview.
    #[cfg(test)]
    pub(super) fn preview(&self) -> &MenuPreview {
        &self.imp().parts().preview
    }

    /// Whether the preview is the column.
    #[cfg(test)]
    pub(super) fn is_in_columns(&self) -> bool {
        self.imp().in_columns.get()
    }
}
