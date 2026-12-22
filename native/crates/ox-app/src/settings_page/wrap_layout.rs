// SPDX-License-Identifier: AGPL-3.0-only
//! A row's controls that move onto further lines when they do not fit on
//! one, as CSS `flex-wrap` lays a toolbar out.
//!
//! A row such as "Open `OpenXplorer` to" holds a field and two buttons
//! side by side. At a large text size in a narrow window the three are
//! wider than the page, which would then scroll sideways; here the
//! buttons go under the field instead. Where there is room they stay on
//! one line as before, a field taking the space the buttons leave.
//!
//! Other parts of a page flow the same way, each as its [`Flow`] says: a
//! whole row whose wide control goes under its text, cards side by side,
//! and a title that wraps beside its ⓘ.
//!
//! A row whose control is segments lays out its title and them the same
//! way: beside each other while the whole title fits, else the segments
//! under it. Such a row still puts them under the title in a narrow
//! window through its orientation, which the layout has as `GtkBox`'s own
//! layout does: vertical, every control has a line of its own.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

/// How a widget's children flow.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Flow {
    /// The gap between two children on a line, and between two lines, in
    /// pixels.
    pub(super) gap: i32,
    /// The width a child that expands asks for before it takes what the
    /// others leave, as CSS `flex-basis`; without one, its natural width.
    pub(super) basis: Option<i32>,
    /// Whether every child stays on one line, each narrowed instead,
    /// while their least widths fit. In less room the children after the
    /// last that expands go onto a second line under it, as a Windows 11
    /// Settings card puts its control under its text in a narrow window.
    pub(super) one_line: bool,
}

impl Default for Flow {
    /// A row's controls, at the controls box's own spacing.
    fn default() -> Self {
        Self {
            gap: 8,
            basis: None,
            one_line: false,
        }
    }
}

/// One control's widths and whether it takes room left on its line.
#[derive(Debug, Clone)]
struct Control {
    widget: gtk::Widget,
    minimum: i32,
    natural: i32,
    expands: bool,
}

/// The visible children of `slot`, measured, each that expands asking for
/// `basis` where there is one.
fn controls_of(slot: &gtk::Widget, basis: Option<i32>) -> Vec<Control> {
    let mut controls = Vec::new();
    let mut child = slot.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if !widget.should_layout() {
            continue;
        }
        let (minimum, natural, _, _) = widget.measure(gtk::Orientation::Horizontal, -1);
        let expands = widget.compute_expand(gtk::Orientation::Horizontal);
        let natural = match basis {
            Some(basis) if expands => basis.max(minimum),
            _ => natural,
        };
        controls.push(Control {
            widget,
            minimum,
            natural,
            expands,
        });
    }
    controls
}

/// `controls` broken into lines `width` pixels wide: each line takes the
/// next controls while their natural widths fit, and at least one.
fn lines(controls: &[Control], width: i32, flow: Flow) -> Vec<&[Control]> {
    if flow.one_line {
        let (first, second) = one_line_parts(controls);
        if second.is_empty() || least_width(controls, flow.gap) <= width {
            return vec![controls];
        }
        return vec![first, second];
    }
    let mut lines = Vec::new();
    let mut start = 0;
    let mut used = 0;
    for (index, control) in controls.iter().enumerate() {
        let needed = if index == start {
            control.natural
        } else {
            used + flow.gap + control.natural
        };
        if index > start && needed > width {
            lines.push(&controls[start..index]);
            start = index;
            used = control.natural;
        } else {
            used = needed;
        }
    }
    if start < controls.len() {
        lines.push(&controls[start..]);
    }
    lines
}

/// A `one_line` flow's two lines where its children do not fit on one:
/// up to the last child that expands, and the rest; the second is empty
/// where nothing follows that child or none expands.
fn one_line_parts(controls: &[Control]) -> (&[Control], &[Control]) {
    let split = controls
        .iter()
        .rposition(|control| control.expands)
        .map_or(controls.len(), |last| last + 1);
    controls.split_at(split)
}

/// The least width `controls` take side by side, `gap` pixels apart.
fn least_width(controls: &[Control], gap: i32) -> i32 {
    let gaps = gap * i32::try_from(controls.len().saturating_sub(1)).unwrap_or(0);
    controls.iter().map(|control| control.minimum).sum::<i32>() + gaps
}

/// The widths `line`'s controls get on a line `width` pixels wide: their
/// natural widths, the room left shared among those that expand, or, on
/// a line too narrow, each narrowed towards its minimum alike.
fn widths(line: &[Control], width: i32, gap: i32) -> Vec<i32> {
    let gaps = gap * i32::try_from(line.len().saturating_sub(1)).unwrap_or(0);
    let natural: i32 = line.iter().map(|control| control.natural).sum();
    let room = width - gaps;
    if natural > room {
        let minimum: i32 = line.iter().map(|control| control.minimum).sum();
        let spare = (room - minimum).max(0);
        let shrinkable = (natural - minimum).max(1);
        return line
            .iter()
            .map(|control| {
                let give =
                    i64::from(control.natural - control.minimum) * i64::from(spare) / i64::from(shrinkable);
                control.minimum + i32::try_from(give).unwrap_or(0)
            })
            .collect();
    }
    let expanding = i32::try_from(line.iter().filter(|control| control.expands).count()).unwrap_or(0);
    let extra = room - natural;
    let mut handed = 0;
    let mut seen = 0;
    line.iter()
        .map(|control| {
            if !control.expands || expanding == 0 {
                return control.natural;
            }
            seen += 1;
            // The last expanding control takes what rounding left.
            let share = if seen == expanding {
                extra - handed
            } else {
                extra / expanding
            };
            handed += share;
            control.natural + share
        })
        .collect()
}

/// The height of `line` with its controls `widths` wide.
fn line_height(line: &[Control], widths: &[i32]) -> i32 {
    line.iter()
        .zip(widths)
        .map(|(control, width)| control.widget.measure(gtk::Orientation::Vertical, *width).1)
        .max()
        .unwrap_or(0)
}

mod imp {
    use std::cell::Cell;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::{controls_of, least_width, line_height, lines, one_line_parts, widths, Control, Flow};

    /// Private state of [`super::WrapLayout`].
    #[derive(Debug, glib::Properties)]
    #[properties(wrapper_type = super::WrapLayout)]
    pub(crate) struct WrapLayout {
        /// How the children flow, set as the layout is made.
        pub(super) flow: Cell<Flow>,
        /// Horizontal, a line takes the controls that fit; vertical, one.
        #[property(get, set = Self::turn, override_interface = gtk::Orientable)]
        orientation: Cell<gtk::Orientation>,
    }

    impl Default for WrapLayout {
        fn default() -> Self {
            Self {
                flow: Cell::default(),
                orientation: Cell::new(gtk::Orientation::Horizontal),
            }
        }
    }

    impl WrapLayout {
        fn turn(&self, orientation: gtk::Orientation) {
            self.orientation.set(orientation);
            self.obj().layout_changed();
        }

        /// `controls` broken into lines `width` pixels wide.
        fn lines<'a>(&self, controls: &'a [Control], width: i32) -> Vec<&'a [Control]> {
            match self.orientation.get() {
                gtk::Orientation::Vertical => controls.chunks(1).collect(),
                _ => lines(controls, width, self.flow.get()),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for WrapLayout {
        const NAME: &'static str = "OxSettingsWrapLayout";
        type Type = super::WrapLayout;
        type ParentType = gtk::LayoutManager;
        type Interfaces = (gtk::Orientable,);
    }

    #[glib::derived_properties]
    impl ObjectImpl for WrapLayout {}

    impl OrientableImpl for WrapLayout {}

    impl LayoutManagerImpl for WrapLayout {
        fn request_mode(&self, _widget: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(
            &self,
            slot: &gtk::Widget,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let flow = self.flow.get();
            let controls = controls_of(slot, flow.basis);
            if controls.is_empty() {
                return (0, 0, -1, -1);
            }
            let gaps = flow.gap * i32::try_from(controls.len() - 1).unwrap_or(0);
            let one_line: i32 = controls.iter().map(|control| control.natural).sum::<i32>() + gaps;
            if orientation == gtk::Orientation::Horizontal {
                let least = if flow.one_line {
                    let (first, second) = one_line_parts(&controls);
                    least_width(first, flow.gap).max(least_width(second, flow.gap))
                } else {
                    controls.iter().map(|control| control.minimum).max().unwrap_or(0)
                };
                return (least, one_line, -1, -1);
            }
            let width = if for_size < 0 { one_line } else { for_size };
            let broken = self.lines(&controls, width);
            let count = i32::try_from(broken.len()).unwrap_or(1);
            let height: i32 = broken
                .iter()
                .map(|line| line_height(line, &widths(line, width, flow.gap)))
                .sum::<i32>()
                + flow.gap * (count - 1);
            (height, height, -1, -1)
        }

        fn allocate(&self, slot: &gtk::Widget, width: i32, height: i32, _baseline: i32) {
            let flow = self.flow.get();
            let controls = controls_of(slot, flow.basis);
            let mut top = 0;
            let broken = self.lines(&controls, width);
            // A single line has the height to itself, so its controls stand
            // in the middle of a row taller than they are.
            let room = if broken.len() == 1 { height } else { 0 };
            for line in broken {
                let line_widths = widths(line, width, flow.gap);
                let height = line_height(line, &line_widths).max(room);
                let mut left = 0;
                for (control, control_width) in line.iter().zip(&line_widths) {
                    let x = if slot.direction() == gtk::TextDirection::Rtl {
                        width - left - control_width
                    } else {
                        left
                    };
                    #[expect(clippy::cast_precision_loss, reason = "a row is a few thousand pixels wide")]
                    let place = gtk::gsk::Transform::new()
                        .translate(&gtk::graphene::Point::new(x as f32, top as f32));
                    control.widget.allocate(*control_width, height, -1, Some(place));
                    left += control_width + flow.gap;
                }
                top += height + flow.gap;
            }
        }
    }
}

glib::wrapper! {
    /// Lays a row's controls out on as many lines as the row's width
    /// needs.
    pub(crate) struct WrapLayout(ObjectSubclass<imp::WrapLayout>)
        @extends gtk::LayoutManager,
        @implements gtk::Orientable;
}

/// Lets `slot`'s children move onto further lines when they do not fit
/// on one ([`WrapLayout`]).
pub(super) fn wrap_children_of(slot: &impl IsA<gtk::Widget>) {
    flow_children_of(slot, Flow::default());
}

/// Lays `parent`'s children out as `flow` says.
pub(super) fn flow_children_of(parent: &impl IsA<gtk::Widget>, flow: Flow) {
    let layout: WrapLayout = glib::Object::new();
    layout.imp().flow.set(flow);
    parent.set_layout_manager(Some(layout));
}
