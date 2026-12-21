// SPDX-License-Identifier: AGPL-3.0-only
//! A picture decoded in the display's own pixels, measured in the
//! widget's: a texture of `width` × `height` pixels on a display at scale
//! 2 says it is `width / 2` × `height / 2` large, so a `gtk::Picture` that
//! never enlarges it (`ContentFit::ScaleDown`) draws one picture pixel to
//! one screen pixel, sharp, rather than to two. A texture measures itself
//! in its pixels, which GTK draws at as many logical pixels, enlarged and
//! soft on such a display. The scale is the surface's own, fractional at
//! 125 % or 150 % ([`device_scale`]), not the widget's whole scale factor.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::{Cell, RefCell};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib};

    #[derive(Default)]
    pub(crate) struct DeviceTexture {
        pub(super) texture: RefCell<Option<gdk::Texture>>,
        pub(super) scale: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DeviceTexture {
        const NAME: &'static str = "OxDeviceTexture";
        type Type = super::DeviceTexture;
        type ParentType = glib::Object;
        type Interfaces = (gdk::Paintable,);
    }

    impl ObjectImpl for DeviceTexture {}

    impl PaintableImpl for DeviceTexture {
        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            if let Some(texture) = self.texture.borrow().as_ref() {
                let (width, height) = super::drawn_size(self.exact_size(), (width, height));
                texture.snapshot(snapshot, width, height);
            }
        }

        fn flags(&self) -> gdk::PaintableFlags {
            gdk::PaintableFlags::STATIC_SIZE | gdk::PaintableFlags::STATIC_CONTENTS
        }

        fn intrinsic_width(&self) -> i32 {
            super::whole_pixels(self.exact_size().0)
        }

        fn intrinsic_height(&self) -> i32 {
            super::whole_pixels(self.exact_size().1)
        }

        fn intrinsic_aspect_ratio(&self) -> f64 {
            let (width, height) = self.exact_size();
            if height > 0.0 {
                width / height
            } else {
                0.0
            }
        }
    }

    impl DeviceTexture {
        /// The texture's size in the widget's pixels, unrounded.
        pub(super) fn exact_size(&self) -> (f64, f64) {
            let scale = self.scale.get();
            let scale = if scale > 0.0 { scale } else { 1.0 };
            self.texture.borrow().as_ref().map_or((0.0, 0.0), |texture| {
                (
                    f64::from(texture.width()) / scale,
                    f64::from(texture.height()) / scale,
                )
            })
        }
    }
}

glib::wrapper! {
    /// A texture in the display's pixels, measured in the widget's.
    pub(crate) struct DeviceTexture(ObjectSubclass<imp::DeviceTexture>)
        @implements gdk::Paintable;
}

impl DeviceTexture {
    /// `texture`, decoded for a display at `scale` ([`device_scale`]), as
    /// large as its pixels are there.
    pub(crate) fn new(texture: &gdk::Texture, scale: f64) -> Self {
        let paintable: Self = glib::Object::new();
        paintable.imp().texture.replace(Some(texture.clone()));
        paintable.imp().scale.set(if scale > 0.0 { scale } else { 1.0 });
        paintable
    }
}

/// The scale `widget` is drawn at: its surface's, fractional at 125 % or
/// 150 % (GTK 4.12's `gdk_surface_get_scale`), else its whole scale
/// factor before it is shown.
pub(crate) fn device_scale(widget: &impl IsA<gtk::Widget>) -> f64 {
    widget
        .native()
        .and_then(|native| native.surface())
        .map(|surface| surface.scale())
        .filter(|scale| *scale > 0.0)
        .unwrap_or_else(|| f64::from(widget.scale_factor().max(1)))
}

/// Whether `widget` is drawn at another scale ([`device_scale`]) than
/// `read`, the one its picture was read for.
pub(crate) fn scale_changed(widget: &impl IsA<gtk::Widget>, read: f64) -> bool {
    (read - device_scale(widget)).abs() >= f64::EPSILON
}

/// Calls `changed` with `widget` whenever the scale of the surface it is
/// drawn on changes, fractional ones included (125 % to 150 %, which
/// leave its whole scale factor at 2), and once it is realized on a
/// surface, whose scale may differ from the one it was measured at before.
/// The surface is watched only while `widget` is realized, and holds no
/// reference to it.
pub(crate) fn connect_scale_changed<W: IsA<gtk::Widget>>(widget: &W, changed: impl Fn(&W) + 'static) {
    type Watched = Rc<RefCell<Option<(gdk::Surface, glib::SignalHandlerId)>>>;
    let changed = Rc::new(changed);
    let watched: Watched = Rc::default();
    let watch = {
        let watched = Rc::clone(&watched);
        move |widget: &W| {
            if let Some((surface, handler)) = watched.take() {
                surface.disconnect(handler);
            }
            if let Some(surface) = widget.native().and_then(|native| native.surface()) {
                let weak = widget.downgrade();
                let changed = Rc::clone(&changed);
                let handler = surface.connect_scale_notify(move |_| {
                    if let Some(widget) = weak.upgrade() {
                        changed(&widget);
                    }
                });
                watched.replace(Some((surface, handler)));
            }
            changed(widget);
        }
    };
    if widget.is_realized() {
        watch(widget);
    }
    widget.connect_realize(watch);
    widget.connect_unrealize(move |_| {
        if let Some((surface, handler)) = watched.take() {
            surface.disconnect(handler);
        }
    });
}

/// `logical` widget pixels at `scale`, in the display's pixels, rounded
/// up.
pub(crate) fn device_pixels(logical: i32, scale: f64) -> i32 {
    whole_pixels(f64::from(logical) * scale)
}

/// `size` rounded up to whole pixels, at least one.
fn whole_pixels(size: f64) -> i32 {
    #[expect(clippy::cast_possible_truncation, reason = "picture sizes are small")]
    let whole = size.ceil().min(f64::from(i32::MAX)) as i32;
    whole.max(1)
}

/// The size a texture `exact` large in the widget's pixels is drawn at
/// when GTK asks for `asked`: its exact size when GTK asks for that size
/// rounded up to whole pixels, so one picture pixel covers one screen
/// pixel, else what it asks (smaller, to fit).
fn drawn_size(exact: (f64, f64), asked: (f64, f64)) -> (f64, f64) {
    let near = |exact: f64, asked: f64| asked >= exact && asked - exact < 1.0;
    if near(exact.0, asked.0) && near(exact.1, asked.1) {
        exact
    } else {
        asked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture(width: i32, height: i32) -> gdk::Texture {
        let stride = usize::try_from(width).expect("a width") * 4;
        let bytes = glib::Bytes::from_owned(vec![0_u8; stride * usize::try_from(height).expect("a height")]);
        gdk::MemoryTexture::new(width, height, gdk::MemoryFormat::R8g8b8a8, &bytes, stride).upcast()
    }

    #[test]
    fn a_texture_measures_its_pixels_divided_by_the_scale() {
        let at_one = DeviceTexture::new(&texture(64, 32), 1.0);
        assert_eq!((at_one.intrinsic_width(), at_one.intrinsic_height()), (64, 32));
        let at_two = DeviceTexture::new(&texture(64, 32), 2.0);
        assert_eq!((at_two.intrinsic_width(), at_two.intrinsic_height()), (32, 16));
        assert!((at_two.intrinsic_aspect_ratio() - 2.0).abs() < f64::EPSILON);
        // An odd size is measured rounded up and drawn at its exact size.
        let odd = DeviceTexture::new(&texture(41, 31), 2.0);
        assert_eq!((odd.intrinsic_width(), odd.intrinsic_height()), (21, 16));
        assert_eq!(drawn_size(odd.imp().exact_size(), (21.0, 16.0)), (20.5, 15.5));
        assert_eq!(
            drawn_size(odd.imp().exact_size(), (10.0, 7.5)),
            (10.0, 7.5),
            "shrunk to fit"
        );
        // At 125 %.
        let fractional = DeviceTexture::new(&texture(64, 32), 1.25);
        assert_eq!(
            (fractional.intrinsic_width(), fractional.intrinsic_height()),
            (52, 26)
        );
        assert_eq!(device_pixels(300, 1.25), 375);
        assert_eq!(device_pixels(301, 1.25), 377);
    }
}
