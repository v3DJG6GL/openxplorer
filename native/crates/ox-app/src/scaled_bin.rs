// SPDX-License-Identifier: AGPL-3.0-only
//! A box that draws its one child smaller, as a picture of it: the menu
//! in Settings' right-click menu preview card, which a shorter card draws
//! smaller so the whole menu still shows.
//!
//! The child is laid out at its natural size and drawn through a GTK
//! scale transform, so text and lines stay sharp at every scale and the
//! pointer still finds the row under it: GTK maps the pointer through the
//! transform. The box asks for the scaled size. [`scale_of`] tells a
//! popover that opens from inside, such as a submenu, how much smaller to
//! draw itself.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::Cell;

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, gsk};

    /// Private state of [`super::ScaledBin`].
    #[derive(Debug)]
    pub(crate) struct ScaledBin {
        /// How much smaller the child is drawn: 1 at its own size.
        pub(super) scale: Cell<f64>,
    }

    impl Default for ScaledBin {
        fn default() -> Self {
            Self {
                scale: Cell::new(1.0),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ScaledBin {
        const NAME: &'static str = "OxScaledBin";
        type Type = super::ScaledBin;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for ScaledBin {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for ScaledBin {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::ConstantSize
        }

        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let Some(child) = self.obj().first_child() else {
                return (0, 0, -1, -1);
            };
            let (minimum, natural, ..) = child.measure(orientation, -1);
            let scale = self.scale.get();
            (scaled(minimum, scale), scaled(natural, scale), -1, -1)
        }

        fn size_allocate(&self, _width: i32, _height: i32, _baseline: i32) {
            let Some(child) = self.obj().first_child() else {
                return;
            };
            let (_, width, ..) = child.measure(gtk::Orientation::Horizontal, -1);
            let (_, height, ..) = child.measure(gtk::Orientation::Vertical, width);
            #[expect(clippy::cast_possible_truncation, reason = "a scale is near 1")]
            let scale = self.scale.get() as f32;
            let transform = gsk::Transform::new().scale(scale, scale);
            child.allocate(width, height, -1, Some(transform));
        }
    }

    /// `size` drawn at `scale`, rounded up so nothing is cut.
    #[expect(clippy::cast_possible_truncation, reason = "sizes on screen are small")]
    pub(super) fn scaled(size: i32, scale: f64) -> i32 {
        (f64::from(size) * scale).ceil() as i32
    }
}

glib::wrapper! {
    /// A box that draws its one child at a scale.
    pub(crate) struct ScaledBin(ObjectSubclass<imp::ScaledBin>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ScaledBin {
    /// A box that draws `child` at its own size until [`Self::set_scale`].
    pub(crate) fn new(child: &impl IsA<gtk::Widget>) -> Self {
        let bin: Self = glib::Object::new();
        child.set_parent(&bin);
        bin
    }

    /// Draws the child `scale` times its size, 1 at its own size.
    pub(crate) fn set_scale(&self, scale: f64) {
        if (self.imp().scale.replace(scale) - scale).abs() > f64::EPSILON {
            self.queue_resize();
        }
    }

    /// How much smaller the child is drawn.
    pub(crate) fn scale(&self) -> f64 {
        self.imp().scale.get()
    }
}

/// How much smaller `widget` is drawn by the [`ScaledBin`] it is in: 1
/// outside one.
pub(crate) fn scale_of(widget: &impl IsA<gtk::Widget>) -> f64 {
    widget
        .ancestor(ScaledBin::static_type())
        .and_downcast::<ScaledBin>()
        .map_or(1.0, |bin| bin.scale())
}

/// `size` drawn at `scale`, rounded up.
pub(crate) fn scaled(size: i32, scale: f64) -> i32 {
    imp::scaled(size, scale)
}
