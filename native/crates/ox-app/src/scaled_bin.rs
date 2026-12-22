// SPDX-License-Identifier: AGPL-3.0-only
//! A box that draws its one child smaller, as a picture of it: the menu
//! in Settings' right-click menu preview card, which a shorter card draws
//! smaller so the whole menu still shows.
//!
//! The child is laid out at its natural size and placed through a GTK
//! scale transform, so the pointer still finds the row under it: GTK maps
//! the pointer through the transform. Smaller than its own size, it is
//! drawn as a picture made at its own size in the display's pixels and
//! then made smaller, as text drawn through a fractional scale loses the
//! top row of its capitals. The box asks for the scaled size. [`scale_of`] tells a
//! popover that opens from inside, such as a submenu, how much smaller to
//! draw itself.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::{Cell, RefCell};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, gsk};

    /// Private state of [`super::ScaledBin`].
    #[derive(Debug)]
    pub(crate) struct ScaledBin {
        /// How much smaller the child is drawn: 1 at its own size.
        pub(super) scale: Cell<f64>,
        /// The surface whose scale the picture follows while the box is
        /// shown, and its handler.
        watched: RefCell<Option<(gdk::Surface, glib::SignalHandlerId)>>,
    }

    impl Default for ScaledBin {
        fn default() -> Self {
            Self {
                scale: Cell::new(1.0),
                watched: RefCell::default(),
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
        /// Draws the picture again when the display's scale changes, a
        /// fractional one included (125 % to 150 % leaves the whole scale
        /// factor at 2), so it stays sharp.
        fn map(&self) {
            self.parent_map();
            let bin = self.obj();
            if let Some(surface) = bin.native().and_then(|native| native.surface()) {
                let weak = bin.downgrade();
                let handler = surface.connect_scale_notify(move |_| {
                    if let Some(bin) = weak.upgrade() {
                        bin.queue_draw();
                    }
                });
                if let Some((old, handler)) = self.watched.replace(Some((surface, handler))) {
                    old.disconnect(handler);
                }
            }
        }

        fn unmap(&self) {
            if let Some((surface, handler)) = self.watched.take() {
                surface.disconnect(handler);
            }
            self.parent_unmap();
        }

        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::ConstantSize
        }

        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let Some(child) = self.obj().first_child() else {
                return (0, 0, -1, -1);
            };
            let (minimum, natural, ..) = child.measure(orientation, -1);
            let scale = self.scale.get();
            (
                super::scaled(minimum, scale),
                super::scaled(natural, scale),
                -1,
                -1,
            )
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

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let bin = self.obj();
            let Some(child) = bin.first_child() else {
                return;
            };
            let scale = self.scale.get();
            match (scale < 1.0).then(|| picture_of(&bin, &child, scale)).flatten() {
                Some((texture, shown)) => {
                    snapshot.append_scaled_texture(&texture, gsk::ScalingFilter::Trilinear, &shown);
                }
                None => bin.snapshot_child(&child, snapshot),
            }
        }
    }

    /// `child`, drawn at `scale`, as a picture made at its own size in the
    /// display's pixels, and where to draw that picture, its shadow
    /// included. GTK clips a text's glyphs to the box its letters take at
    /// their own size, and a letter drawn through a fractional scale can
    /// stand a pixel above that box and lose its top row; drawn whole and
    /// then made smaller, none does.
    fn picture_of(
        bin: &super::ScaledBin,
        child: &gtk::Widget,
        scale: f64,
    ) -> Option<(gdk::Texture, gtk::graphene::Rect)> {
        let native = bin.native()?;
        let device = native.surface()?.scale();
        // The child's own transform draws it at `scale`; this one undoes
        // that, so the child is drawn at its own size.
        #[expect(clippy::cast_possible_truncation, reason = "scales are small")]
        let undone = (device / scale) as f32;
        let drawn = gtk::Snapshot::new();
        drawn.scale(undone, undone);
        bin.snapshot_child(child, &drawn);
        let node = drawn.to_node()?;
        let bounds = node.bounds();
        let texture = native.renderer()?.render_texture(&node, Some(&bounds));
        #[expect(clippy::cast_possible_truncation, reason = "scales are small")]
        let back = (scale / device) as f32;
        let shown = gtk::graphene::Rect::new(
            bounds.x() * back,
            bounds.y() * back,
            bounds.width() * back,
            bounds.height() * back,
        );
        Some((texture, shown))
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

/// `size` drawn at `scale`, rounded up so nothing is cut.
#[expect(clippy::cast_possible_truncation, reason = "sizes on screen are small")]
pub(crate) fn scaled(size: i32, scale: f64) -> i32 {
    (f64::from(size) * scale).ceil() as i32
}
