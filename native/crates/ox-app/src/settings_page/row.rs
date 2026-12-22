// SPDX-License-Identifier: AGPL-3.0-only
//! One setting: a one-line title on the left, with an ⓘ whose bubble has
//! the details, and a compact control on the right.
//!
//! Replaces the `.settings-line` rows of `v2.0.0:desktop/ui/app.js`
//! (`renderSettingsPage`), whose controls sat under long paragraphs. As in
//! the settings mockup, each row is one short line; what it used to say
//! under its name is in the ⓘ's bubble ([`InfoBubble`]). A row whose line
//! states something read later, such as the app that opens ZIP files,
//! still shows that status under its name. The right-click menu's rows
//! say what they do under their name instead ([`SettingRow::described`]),
//! as their mockup draws them. The static layout is the template
//! `resources/ui/settings-row.ui`.

use std::cell::{Cell, OnceCell, RefCell};

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::i18n::gettext;

use super::info_bubble::InfoBubble;
use super::radio_cards::RadioCards;
use super::search::{jump_to, shown_text, RowText, SearchQuery};
use super::wrap_layout::{flow_children_of, Flow};
use crate::icons;
use crate::window::{children, MenuCommand};

/// The glyph before a command's name.
const ROW_GLYPH: i32 = 16;

/// What a screen reader calls a control put on a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ControlName {
    /// The row's title, for a switch or a drop-down that has no text.
    RowTitle,
    /// Its own label, such as a button's "Reset"; the row describes it.
    OwnLabel,
}

/// How much room the settings page has for its rows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum PageWidth {
    /// Room for the controls beside the text.
    #[default]
    Roomy,
    /// A narrow window: every row puts its controls under the text.
    Narrow,
}

/// Where a row puts its controls.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum RowLayout {
    /// To the right of the text.
    #[default]
    ControlsBeside,
    /// Under the text: for wide controls, and every row of a narrow window.
    ControlsBelow,
}

mod imp {
    use super::{flow_children_of, Cell, Flow, InfoBubble, OnceCell, RefCell, RowLayout, RowText};
    use gtk::glib;
    use gtk::subclass::prelude::*;

    /// Private state of [`super::SettingRow`].
    #[derive(Debug, Default, gtk::CompositeTemplate)]
    #[template(file = "../../resources/ui/settings-row.ui")]
    pub(crate) struct SettingRow {
        /// The name and the ⓘ after it.
        #[template_child]
        pub(super) title_line: TemplateChild<gtk::Box>,
        /// The row's name.
        #[template_child]
        pub(super) title_label: TemplateChild<gtk::Label>,
        /// A live status under the name, for the rows that have one.
        #[template_child]
        pub(super) description_label: TemplateChild<gtk::Label>,
        /// The ⓘ with the row's details, when it has any.
        pub(super) info: OnceCell<InfoBubble>,
        /// Details added after the row's own, which the search finds too.
        pub(super) more_words: RefCell<String>,
        /// The switch, drop-down or buttons.
        #[template_child]
        pub(super) control_slot: TemplateChild<gtk::Box>,
        /// What the row says, set once by `SettingRow::new`.
        pub(super) text: OnceCell<RowText>,
        /// The name the row shows in place of its title's, such as a sync
        /// client's own, which the search finds it by too.
        pub(super) shown_title: RefCell<String>,
        /// Where the controls go while the window has room.
        pub(super) roomy_layout: Cell<RowLayout>,
        /// Whether the row lays itself out for the width it gets
        /// ([`super::SettingRow::flowing`]).
        pub(super) flows: Cell<bool>,
        /// A pill after the name, such as "Off in Pure Windows mode".
        pub(super) pill: OnceCell<gtk::Label>,
        /// The items a command is for, and "Changed", under its name.
        pub(super) tag: OnceCell<(gtk::Label, gtk::Label)>,
        /// Hidden, search included, as the feature it sets is turned off.
        pub(super) withdrawn: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SettingRow {
        const NAME: &'static str = "OxSettingRow";
        type Type = super::SettingRow;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(row: &glib::subclass::InitializingObject<Self>) {
            row.init_template();
        }
    }

    impl ObjectImpl for SettingRow {
        fn constructed(&self) {
            self.parent_constructed();
            crate::i18n::translate_template(&*self.obj(), "settings-row.ui");
            flow_children_of(
                &*self.title_line,
                Flow {
                    gap: 4,
                    one_line: true,
                    ..Flow::default()
                },
            );
            // Controls wider than the row together, at a large text size
            // in a narrow window, go onto further lines.
            super::super::wrap_layout::wrap_children_of(&*self.control_slot);
        }
    }
    impl WidgetImpl for SettingRow {}
    impl BoxImpl for SettingRow {}
}

glib::wrapper! {
    /// One setting of a [`SettingsGroup`](super::group::SettingsGroup).
    pub(crate) struct SettingRow(ObjectSubclass<imp::SettingRow>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl SettingRow {
    /// A row saying `text`, without controls yet: its title on one line,
    /// and its description in the ⓘ's bubble.
    pub(crate) fn new(text: RowText) -> Self {
        let row: Self = glib::Object::new();
        let imp = row.imp();
        imp.title_label.set_text(&gettext(text.title));
        imp.description_label.set_visible(false);
        imp.text.set(text).expect("a new row has no text yet");
        if !text.description.is_empty() {
            row.add_details(&gettext(text.description));
        }
        row
    }

    /// A row whose description shows under its title, and which has no ⓘ:
    /// help with nothing to change, such as how dragging works, and the
    /// rows whose mockup says what they do in view.
    pub(crate) fn described(text: RowText) -> Self {
        let row: Self = glib::Object::new();
        let imp = row.imp();
        imp.title_label.set_text(&gettext(text.title));
        imp.text.set(text).expect("a new row has no text yet");
        // A pill after the name goes onto a line of its own when it must.
        flow_children_of(&*imp.title_line, Flow::default());
        if text.description.is_empty() {
            row.set_description("");
        } else {
            row.set_description(&gettext(text.description));
        }
        row
    }

    /// A [`Self::described`] row that puts its control beside the text
    /// where the row has room for both, whatever the window's width, and
    /// under it where not. A switch or a chevron always stays beside.
    pub(crate) fn flowing(text: RowText) -> Self {
        let row = Self::described(text);
        row.flow_parts(false);
        row.imp().flows.set(true);
        row
    }

    /// Lays a flowing row's parts out, as `one_line` says or with what does
    /// not fit beside the text under it: the text keeps 220 pixels while it
    /// says what the setting does, 120 for a title alone, and 100 for a
    /// command's name, which has its tag under it.
    fn flow_parts(&self, one_line: bool) {
        let basis = if !self.text().description.is_empty() {
            220
        } else if self.imp().tag.get().is_some() {
            100
        } else {
            120
        };
        flow_children_of(
            self,
            Flow {
                gap: 12,
                basis: Some(basis),
                one_line,
            },
        );
    }

    /// Puts `command`'s glyph before the title, in the colours its menu row
    /// draws it in (`menus.css`).
    pub(crate) fn set_icon(&self, command: MenuCommand) {
        let image = icons::image(command.icon(), ROW_GLYPH);
        image.add_css_class("command-glyph");
        if command.glyph_look().accent {
            image.add_css_class("accent-glyph");
        }
        image.set_valign(gtk::Align::Center);
        self.prepend(&image);
    }

    /// What the pill after the title says, for the tests.
    #[cfg(test)]
    pub(crate) fn pill_text(&self) -> Option<String> {
        let pill = self.imp().pill.get()?;
        pill.get_visible().then(|| pill.text().into())
    }

    /// Shows `text` in a pill after the title, or none.
    pub(crate) fn set_pill(&self, text: Option<&str>) {
        let imp = self.imp();
        let pill = imp.pill.get_or_init(|| {
            let pill = pill();
            imp.title_line.append(&pill);
            pill
        });
        pill.set_text(text.unwrap_or_default());
        pill.set_visible(text.is_some());
    }

    /// Shows `items`, what a command is for, under its name. Set before
    /// its control, which it describes to a screen reader.
    pub(crate) fn set_tag(&self, items: &str) {
        // It wraps as the name does, so a switch stays beside the two in a
        // narrow window.
        let tag = gtk::Label::builder()
            .label(items)
            .xalign(0.0)
            .wrap(true)
            .css_classes(["setting-description"])
            .build();
        let changed = gtk::Label::builder()
            .label(gettext("Changed"))
            .visible(false)
            .css_classes(["setting-changed"])
            .build();
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        line.append(&tag);
        line.append(&changed);
        if let Some(texts) = self.imp().title_line.parent().and_downcast::<gtk::Box>() {
            texts.append(&line);
        }
        let _ = self.imp().tag.set((tag, changed));
    }

    /// Marks a command the user put elsewhere than its default place.
    pub(crate) fn set_changed(&self, changed: bool) {
        if let Some((_, mark)) = self.imp().tag.get() {
            mark.set_visible(changed);
        }
    }

    /// Greys the name of a command whose choice is paused.
    pub(crate) fn set_paused(&self, paused: bool) {
        if paused {
            self.add_css_class("paused");
        } else {
            self.remove_css_class("paused");
        }
    }

    /// Whether the row says "Changed".
    #[cfg(test)]
    pub(crate) fn is_changed(&self) -> bool {
        self.imp().tag.get().is_some_and(|(_, mark)| mark.get_visible())
    }

    /// The title's label.
    #[cfg(test)]
    pub(crate) fn title_label(&self) -> gtk::Label {
        self.imp().title_label.get()
    }

    /// Adds `details` to the ⓘ's bubble, opening one if the row has none
    /// yet, such as a note that used to follow the row's group. The
    /// settings search finds the row by them too.
    pub(crate) fn add_details(&self, details: &str) {
        let imp = self.imp();
        if let Some(info) = imp.info.get() {
            info.add_paragraph(details);
            let mut more = imp.more_words.borrow_mut();
            more.push(' ');
            more.push_str(details);
            return;
        }
        let title = imp.title_label.text();
        let info = InfoBubble::new(&title, details);
        imp.title_line.append(info.widget());
        let _ = imp.info.set(info);
    }

    /// The ⓘ with the row's details, when it has any.
    #[cfg(test)]
    pub(crate) fn info(&self) -> Option<&InfoBubble> {
        self.imp().info.get()
    }

    /// What the row says.
    pub(crate) fn text(&self) -> RowText {
        *self.imp().text.get().expect("SettingRow::new sets the text")
    }

    /// Shows `title` as the row's name, in place of its own: a name only
    /// known while the app runs, such as a sync client's (CMD-048).
    pub(crate) fn set_title(&self, title: &str) {
        self.imp().title_label.set_text(title);
        self.imp().shown_title.replace(title.to_owned());
    }

    /// The words that name the row ([`RowText::name_words`]), and the name
    /// it shows in place of its title.
    pub(crate) fn name_words(&self) -> String {
        format!("{} {}", self.text().name_words(), self.imp().shown_title.borrow())
    }

    /// Shows `description` under the title, for a line that states
    /// something read later, such as the app that opens ZIP files. The
    /// row's own details stay in its ⓘ, and the search still finds the
    /// row by its own words.
    pub(crate) fn set_description(&self, description: &str) {
        let label = &self.imp().description_label;
        label.set_text(description);
        label.set_visible(!description.is_empty());
    }

    /// The line the row shows under its title.
    #[cfg(test)]
    pub(crate) fn shown_description(&self) -> String {
        self.imp().description_label.text().into()
    }

    /// Puts `control` after the row's other controls, named for screen
    /// readers as `name` says.
    pub(crate) fn add_control(&self, control: &impl IsA<gtk::Widget>, name: ControlName) {
        let imp = self.imp();
        let title: &gtk::Accessible = imp.title_label.upcast_ref();
        let description: &gtk::Accessible = imp.description_label.upcast_ref();
        let labels = [title];
        let descriptions = [title, description];
        let shown: Vec<&gtk::Accessible> = std::iter::once(description)
            .chain(
                imp.tag
                    .get()
                    .into_iter()
                    .flat_map(|(tag, changed)| [tag.upcast_ref(), changed.upcast_ref()]),
            )
            .collect();
        let relation = || match name {
            ControlName::RowTitle => gtk::accessible::Relation::LabelledBy(&labels),
            ControlName::OwnLabel => gtk::accessible::Relation::DescribedBy(&descriptions),
        };
        let control = control.upcast_ref::<gtk::Widget>();
        // The drop-down that stands in for segments is named as they are.
        let drop_down = control
            .downcast_ref::<RadioCards>()
            .and_then(RadioCards::drop_down);
        if drop_down.is_some() && !imp.flows.get() {
            // Segments go under the title before they cut it; a long line
            // under the title wraps and moves nothing.
            imp.description_label.set_max_width_chars(1);
            let gap = self.spacing();
            flow_children_of(
                self,
                Flow {
                    gap,
                    ..Flow::default()
                },
            );
        }
        // A menu button's keyboard stop is the toggle inside it, which a
        // screen reader reads instead, so it is named the same way.
        let toggle = drop_down
            .or(control.downcast_ref())
            .and_then(crate::accessible_names::menu_button_toggle);
        let named: Vec<gtk::Widget> = std::iter::once(control.clone())
            .chain(drop_down.cloned().map(Cast::upcast))
            .chain(toggle.map(Cast::upcast))
            .collect();
        for widget in &named {
            widget.update_relation(&[relation()]);
            // The details the ⓘ shows are read with the control, so a
            // screen reader user needs no bubble.
            if let (ControlName::RowTitle, Some(info)) = (name, imp.info.get()) {
                widget.update_property(&[gtk::accessible::Property::Description(&info.details())]);
            } else if name == ControlName::RowTitle {
                widget.update_relation(&[gtk::accessible::Relation::DescribedBy(&shown)]);
            }
        }
        if imp.flows.get() {
            if let Some(switch) = control.downcast_ref::<gtk::Switch>() {
                state_label(switch).insert_before(self, Some(&*imp.control_slot));
            }
            self.flow_parts(stays_beside(control));
        }
        imp.control_slot.append(control);
    }

    /// The row's controls, in order.
    pub(crate) fn controls(&self) -> Vec<gtk::Widget> {
        children(&*self.imp().control_slot).collect()
    }

    /// Shows the row when it matches `query` by its own words, the labels
    /// of its controls or `heading`, what its group's heading shows; marks
    /// it as a match while a search is typed, and says whether it shows.
    pub(crate) fn apply_query(&self, query: &SearchQuery, heading: &str) -> bool {
        if self.imp().withdrawn.get() {
            self.set_visible(false);
            return false;
        }
        let text = self.text();
        let details = format!("{} {}", text.detail_words(), self.imp().more_words.borrow());
        // The places every command of the right-click menu can go to name
        // none of them: "hidden" finds the settings of hidden files.
        let controls: Vec<String> = self
            .controls()
            .iter()
            .filter(|control| !(self.imp().flows.get() && control.is::<RadioCards>()))
            .map(shown_text)
            .collect();
        let controls = controls.join(" ");
        let finding = query.find_in_parts(&[&self.name_words(), &controls, heading], &[&details]);
        finding.show_on(self);
        finding.is_shown()
    }

    /// Shows the row, or hides it while the feature it sets is turned off
    /// elsewhere in Settings; the settings search passes a hidden one by.
    /// Whether that changed: a search typed then needs filtering again.
    /// Unchanged, the row keeps what the search shows of it.
    pub(crate) fn set_offered(&self, offered: bool) -> bool {
        if self.imp().withdrawn.replace(!offered) != offered {
            return false;
        }
        self.set_visible(offered);
        true
    }

    /// Outlines the row as the one the search jumped to, and gives its
    /// first working control keyboard focus. False when it has none, as a
    /// disabled row.
    pub(crate) fn jump_here(&self) -> bool {
        jump_to(self, &self.controls())
    }

    /// Where the controls go while the window has room; wide controls such
    /// as the theme cards go below.
    pub(crate) fn set_roomy_layout(&self, layout: RowLayout) {
        self.imp().roomy_layout.set(layout);
        self.apply_layout(layout);
    }

    /// Puts the controls below the text in a narrow window, and back where
    /// they belong in a roomy one. A switch and the chevron that opens a
    /// page are small enough to stay beside.
    pub(crate) fn fit_to_width(&self, width: PageWidth) {
        if self.imp().flows.get() {
            return;
        }
        let controls = self.controls();
        // A word before a switch, such as "Custom", stays with it.
        let only_small = controls.iter().any(stays_beside)
            && controls
                .iter()
                .all(|control| stays_beside(control) || control.is::<gtk::Label>());
        let layout = match width {
            PageWidth::Narrow if !only_small => RowLayout::ControlsBelow,
            PageWidth::Roomy | PageWidth::Narrow => self.imp().roomy_layout.get(),
        };
        self.apply_layout(layout);
    }

    fn apply_layout(&self, layout: RowLayout) {
        let slot = &self.imp().control_slot;
        match layout {
            RowLayout::ControlsBeside => {
                self.set_orientation(gtk::Orientation::Horizontal);
                slot.set_halign(gtk::Align::End);
            }
            RowLayout::ControlsBelow => {
                // Filling the row lets a field take its width; buttons keep
                // their own and start at the left.
                self.set_orientation(gtk::Orientation::Vertical);
                slot.set_halign(gtk::Align::Fill);
            }
        }
    }
}

/// Whether `control` is small enough to stay at the right of its title in
/// any width: a switch, or the chevron that opens a page.
fn stays_beside(control: &gtk::Widget) -> bool {
    control.is::<gtk::Switch>() || control.has_css_class("page-chevron")
}

/// "On" or "Off", before `switch`, as Windows 11 Settings says it. A
/// screen reader hears it from the switch.
fn state_label(switch: &gtk::Switch) -> gtk::Label {
    let label = gtk::Label::builder()
        .valign(gtk::Align::Center)
        .css_classes(["switch-state"])
        .build();
    label.update_state(&[gtk::accessible::State::Hidden(true)]);
    switch
        .bind_property("active", &label, "label")
        .transform_to(|_, on: bool| {
            Some(gettext(if on {
                crate::i18n::message_id("On")
            } else {
                crate::i18n::message_id("Off")
            }))
        })
        .sync_create()
        .build();
    label
}

/// An empty pill, the small rounded label after a title.
pub(crate) fn pill() -> gtk::Label {
    gtk::Label::builder()
        .valign(gtk::Align::Center)
        .wrap(true)
        .css_classes(["settings-pill"])
        .build()
}
