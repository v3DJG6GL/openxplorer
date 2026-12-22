// SPDX-License-Identifier: AGPL-3.0-only
//! Walking, measuring and emptying a widget's children, and switching a
//! widget's style classes.
//!
//! GTK 4 links a widget's children as a chain (`first_child`, then
//! `next_sibling`), and `GtkBox` has no call that removes them all. The
//! window's frame redraws its crumbs, tabs, caption buttons and landing
//! pages by replacing their children, and its layouts measure the children
//! they place, so these helpers keep that walk in one place. The web app
//! does the same with `innerHTML = ''` and `children` in
//! `v2.0.0:desktop/ui/app.js`.

use gtk::glib;
use gtk::prelude::*;

/// The children of `widget`, first to last.
pub(crate) fn children(widget: &impl IsA<gtk::Widget>) -> impl Iterator<Item = gtk::Widget> {
    std::iter::successors(widget.first_child(), WidgetExt::next_sibling)
}

/// Every descendant of `widget` of type `T`, in tree order.
pub(crate) fn descendants<T: IsA<gtk::Widget>>(widget: &impl IsA<gtk::Widget>) -> Vec<T> {
    let mut found = Vec::new();
    for child in children(widget) {
        let below = descendants::<T>(&child);
        if let Ok(matching) = child.downcast::<T>() {
            found.push(matching);
        }
        found.extend(below);
    }
    found
}

/// The children of `widget` that a layout should place: the visible ones.
pub(super) fn laid_out_children(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    children(widget).filter(WidgetExt::should_layout).collect()
}

/// The widest of the minimum widths of `widgets`, or `None` for none: the
/// width a layout cannot squeeze any of them below.
pub(super) fn widest_minimum_width(widgets: &[gtk::Widget]) -> Option<i32> {
    let minimum_width = |widget: &gtk::Widget| widget.measure(gtk::Orientation::Horizontal, -1).0;
    widgets.iter().map(minimum_width).max()
}

/// Removes every child of `container`.
pub(super) fn remove_children(container: &impl IsA<gtk::Box>) {
    let container = container.upcast_ref::<gtk::Box>();
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

/// Shows a floating bar, or lets it fade (its `idle` class); faded, it
/// takes no clicks. Quick preview's Fill window bars and the panes' pill.
pub(super) fn show_bar(widget: &impl IsA<gtk::Widget>, shown: bool) {
    let widget = widget.as_ref();
    toggle_class(widget, "idle", !shown);
    widget.set_can_target(shown);
}

/// Shows the scroll bar `bar` only while there is more than its adjustment
/// has room for: always then, not only under the pointer as a scroller's
/// own overlay bar would.
pub(crate) fn show_while_it_overflows(bar: &gtk::Scrollbar) {
    let adjustment = bar.adjustment();
    // Shown or hidden after the layout that changed the room, as a
    // widget may not change what it shows while it is laid out.
    let bar = bar.downgrade();
    // A view that is not on screen, such as the pane of a tab in
    // the background, has no room to measure and keeps its bar as
    // it was.
    let follow = move |adjustment: &gtk::Adjustment| {
        if adjustment.page_size() <= 0.0 {
            return;
        }
        let overflows = adjustment.upper() > adjustment.page_size() + 0.5;
        let bar = bar.clone();
        glib::idle_add_local_once(move || {
            let Some(bar) = bar.upgrade() else { return };
            let on_screen = bar.parent().is_some_and(|view| view.is_mapped());
            if on_screen && bar.is_visible() != overflows {
                bar.set_visible(overflows);
            }
        });
    };
    adjustment.connect_changed(follow.clone());
    adjustment.connect_notify_local(Some("page-size"), move |adjustment, _| follow(adjustment));
}

/// Adds `class` to `widget` when `on`, and removes it otherwise.
pub(crate) fn toggle_class(widget: &impl IsA<gtk::Widget>, class: &str, on: bool) {
    if on {
        widget.add_css_class(class);
    } else {
        widget.remove_css_class(class);
    }
}
