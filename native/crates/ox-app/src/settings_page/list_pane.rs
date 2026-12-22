// SPDX-License-Identifier: AGPL-3.0-only
//! The category list in a narrow window: hidden behind a button, and over
//! the page while it is open.
//!
//! Where the list and a page no longer fit side by side, a line at the top
//! has the list's button and the settings search, as Windows 11's Settings
//! app hides its list, and the page takes the whole width. The window says
//! when (`fit_settings_list` in `src/window/breakpoints.rs`). The list and
//! the search box are the wide window's own, moved into the pane and the
//! line, so what is typed, chosen and focused stays as the window is
//! resized.
//!
//! The open list lies over the page and dims nothing. Its button, a click
//! on a category or beside the list, Escape and Alt+Left close it and leave
//! the keyboard on the button; Enter on a category goes into its page, and
//! the list closes as soon as the keyboard is elsewhere, in the search for
//! one, or the window has room for it again.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};

use super::category_row::CategoryRow;
use super::navigation::typed_text;
use super::wrap_layout::{wrap_children_of, GAP};
use super::SettingsPage;
use crate::icons::{self, Icon};

/// The glyph of the list's button.
const LIST_GLYPH: i32 = 16;

/// The open list's width at 100% text; it grows with the text.
const PANE_WIDTH: f64 = 320.0;

/// The least width of the page beside the open list, to click on.
const PAGE_BESIDE: i32 = 48;

/// The class of the page while its list is hidden behind the button
/// (`resources/skin/settings.css`).
const LIST_HIDDEN_CLASS: &str = "list-hidden";

impl SettingsPage {
    /// Connects the list's button, its pane and the page under it.
    pub(super) fn connect_list_pane(&self) {
        let imp = self.imp();
        icons::set_icon(&imp.list_glyph, Icon::Navigation16, LIST_GLYPH);
        self.show_list_state();
        imp.list_button.connect_clicked(glib::clone!(
            #[weak(rename_to = page)]
            self,
            move |_| {
                if !page.leave_list() {
                    page.open_list();
                }
            }
        ));
        imp.overlay.connect_get_child_position(glib::clone!(
            #[weak(rename_to = page)]
            self,
            #[upgrade_or]
            None,
            move |overlay, _| Some(page.list_pane_place(overlay))
        ));
        // A click on a category, once the list has chosen it.
        let choose = gtk::GestureClick::new();
        choose.connect_released(glib::clone!(
            #[weak(rename_to = page)]
            self,
            move |gesture, _, x, y| {
                let clicked = gesture
                    .widget()
                    .and_then(|pane| pane.pick(x, y, gtk::PickFlags::DEFAULT));
                if clicked.is_some_and(|widget| widget.ancestor(CategoryRow::static_type()).is_some())
                    && page.leave_list()
                {
                    page.imp()
                        .category_clicked
                        .set(Some(gesture.current_event_time()));
                }
            }
        ));
        imp.list_pane.add_controller(choose);
        // A click beside the open list only closes it, and the second of a
        // double click on a category, which comes when the list no longer
        // covers the page, does nothing.
        let beside = gtk::GestureClick::builder()
            .button(0)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        beside.connect_pressed(glib::clone!(
            #[weak(rename_to = page)]
            self,
            move |gesture, _, _, _| {
                let state = if page.leave_list() || page.ends_double_click(gesture.current_event_time()) {
                    gtk::EventSequenceState::Claimed
                } else {
                    gtk::EventSequenceState::Denied
                };
                gesture.set_state(state);
            }
        ));
        imp.pages.add_controller(beside);
        let focus = gtk::EventControllerFocus::new();
        focus.connect_leave(glib::clone!(
            #[weak(rename_to = page)]
            self,
            move |_| {
                page.close_list();
            }
        ));
        imp.list_pane.add_controller(focus);
    }

    /// Whether the list is hidden behind its button.
    pub(crate) fn hides_list(&self) -> bool {
        self.imp().line.get_visible()
    }

    /// Hides the list behind its button, or shows it beside the page
    /// again. The keyboard stays where it was: in the search with its
    /// cursor and selection, or on the list or its button.
    pub(crate) fn hide_list(&self, hide: bool) {
        if self.hides_list() == hide {
            return;
        }
        let imp = self.imp();
        let entry = &*imp.search_entry;
        let navigation = &*imp.navigation;
        let has_focus = |widget: &gtk::Widget| widget.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN);
        let in_search = has_focus(entry.upcast_ref());
        let on_list = has_focus(navigation.upcast_ref()) || has_focus(imp.list_button.upcast_ref());
        let typed = typed_text(entry).map(|text| (text.position(), text.selection_bounds(), text));
        self.close_list();
        if hide {
            navigation.remove(entry);
            imp.line.append(entry);
            imp.columns.remove(navigation);
            imp.list_pane.set_child(Some(navigation));
            self.add_css_class(LIST_HIDDEN_CLASS);
        } else {
            imp.line.remove(entry);
            navigation.insert_child_after(entry, Some(&*imp.subtitle));
            imp.list_pane.set_child(gtk::Widget::NONE);
            imp.columns.prepend(navigation);
            self.remove_css_class(LIST_HIDDEN_CLASS);
        }
        imp.line.set_visible(hide);
        entry.set_hexpand(hide);
        imp.heading.set_visible(!hide);
        imp.subtitle.set_visible(!hide);
        imp.back_label.set_wrap(hide);
        if let Some((cursor, selected, text)) = typed.filter(|_| in_search) {
            text.grab_focus_without_selecting();
            // The end the selection was drawn from, then the cursor's.
            let from = selected.map_or(cursor, |(start, end)| if cursor == start { end } else { start });
            text.select_region(from, cursor);
        } else if on_list {
            self.focus_chosen_category();
        }
    }

    /// Calls `follow` with `widget` and whether the list is hidden, now and
    /// each time that changes, for a part of a page that is laid out
    /// differently in so narrow a window.
    pub(super) fn follow_hidden_list<W: IsA<gtk::Widget>>(
        &self,
        widget: &W,
        follow: impl Fn(&W, bool) + 'static,
    ) {
        follow(widget, self.hides_list());
        let widget = widget.upcast_ref::<gtk::Widget>();
        // Ends with the widget: some rows are built anew often.
        self.imp().line.connect_closure(
            "notify::visible",
            false,
            glib::closure_local!(
                #[watch]
                widget,
                move |line: gtk::Box, _: glib::ParamSpec| {
                    if let Some(widget) = widget.downcast_ref() {
                        follow(widget, line.get_visible());
                    }
                }
            ),
        );
    }

    /// Lets `row`'s children, `spacing` pixels apart, take more than one
    /// line while the list is hidden.
    pub(super) fn wrap_beside_hidden_list(&self, row: &gtk::Box, spacing: i32) {
        self.follow_hidden_list(row, move |row, hidden| {
            if hidden {
                wrap_children_of(row, GAP);
            } else {
                row.set_layout_manager(Some(gtk::BoxLayout::builder().spacing(spacing).build()));
            }
        });
    }

    /// Opens the hidden list over the page, on the category shown.
    fn open_list(&self) {
        self.imp().list_pane.set_visible(true);
        self.show_list_state();
        if let Some(row) = self.category_list_row(self.view().category()) {
            row.grab_focus();
        }
    }

    /// Closes the open list and leaves the keyboard on its button. False
    /// when it was not open.
    pub(crate) fn leave_list(&self) -> bool {
        let is_open = self.imp().list_pane.get_visible();
        if is_open {
            self.imp().list_button.grab_focus();
            self.close_list();
        }
        is_open
    }

    /// Whether a press at `time` is the second of a double click whose first
    /// click, on a category, closed the list.
    fn ends_double_click(&self, time: u32) -> bool {
        let interval = u32::try_from(self.settings().gtk_double_click_time()).unwrap_or(0);
        let clicked = self.imp().category_clicked.get();
        clicked.is_some_and(|clicked| time.wrapping_sub(clicked) <= interval)
    }

    /// Closes the open list, wherever the keyboard is.
    pub(super) fn close_list(&self) {
        self.imp().list_pane.set_visible(false);
        self.show_list_state();
    }

    /// Tells screen readers whether the button's list is open.
    fn show_list_state(&self) {
        let imp = self.imp();
        let is_open = imp.list_pane.get_visible();
        imp.list_button
            .update_state(&[gtk::accessible::State::Expanded(Some(is_open))]);
    }

    /// Where the open list lies over the page: from the top to the bottom
    /// on its button's side, wider with larger text, with some of the page
    /// beside it.
    fn list_pane_place(&self, overlay: &gtk::Overlay) -> gdk::Rectangle {
        let scale = self.context().skin().drawn_text_size().scale();
        #[expect(clippy::cast_possible_truncation, reason = "pane widths are small")]
        let width = (PANE_WIDTH * scale.max(1.0)).round() as i32;
        let width = width.min(overlay.width() - PAGE_BESIDE);
        let x = if self.direction() == gtk::TextDirection::Rtl {
            overlay.width() - width
        } else {
            0
        };
        gdk::Rectangle::new(x, 0, width, overlay.height())
    }
}
