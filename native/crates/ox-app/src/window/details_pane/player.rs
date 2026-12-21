// SPDX-License-Identifier: AGPL-3.0-only
//! The inline player of the details pane (PROP-011), whose recording is
//! decoded in a player process of its own ([`crate::media_player`]), so a
//! file `GStreamer` aborts on never closes the window.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::content::MediaPreview;
use super::media::{length_text, AUDIO_ART_SIZE};
use super::DetailsPane;
use crate::icons::{Art, ArtImage};
use crate::window::audio_card::AudioCard;
use crate::window::preview_controls::PaneMediaBar;

/// How long the selection stays on a recording before its player starts:
/// arrowing through a folder of recordings starts none of them, and at
/// most one runs at a time.
const PLAYER_DELAY: Duration = Duration::from_millis(400);

/// The CSS class of a recording's picture over the compact bar.
pub(super) const PANE_VIDEO: &str = "pane-video";

/// A player with the desktop's own controls: `gtk::Video`, or the art
/// over `gtk::MediaControls` (Pure Windows mode, `previewPaneControls`
/// off).
fn desktop_player(
    stream: &crate::media_player::PlayerStream,
    is_video: bool,
    art: Art,
    height: i32,
) -> gtk::Widget {
    if is_video {
        let video = gtk::Video::builder().media_stream(stream).build();
        video.set_hexpand(true);
        video.set_size_request(-1, height);
        video.upcast()
    } else {
        let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
        column.append(&ArtImage::new(art, AUDIO_ART_SIZE));
        column.append(&gtk::MediaControls::new(Some(stream)));
        column.set_hexpand(true);
        column.upcast()
    }
}

/// A player with the app's compact bar (#43): the video's picture `height`
/// tall, or the `song`, over [`PaneMediaBar`].
fn player_with_bar(
    stream: &crate::media_player::PlayerStream,
    song: Option<&AudioCard>,
    height: i32,
) -> (gtk::Widget, Rc<PaneMediaBar>) {
    let bar = PaneMediaBar::new(stream);
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .build();
    if let Some(song) = song {
        song.widget().set_vexpand(true);
        column.append(song.widget());
    } else {
        let picture = gtk::Picture::builder()
            .paintable(stream)
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(true)
            .height_request(height)
            .vexpand(true)
            .css_classes([PANE_VIDEO])
            .build();
        picture.update_property(&[gtk::accessible::Property::Label(&ox_core::i18n::gettext(
            "Preview",
        ))]);
        column.append(&picture);
    }
    column.append(bar.widget());
    (column.upcast(), bar)
}

impl DetailsPane {
    /// Shows the player of the audio or video file at `path`, which the
    /// app's file operations know as `source` (a share's own URI when
    /// `path` is its local path), once the selection has stayed on it for
    /// [`PLAYER_DELAY`]; the item keeps its art until then.
    pub(super) fn show_player(&self, path: &std::path::Path, source: String) {
        let generation = self.imp().media_generation.get();
        let path = PathBuf::from(path);
        let pane = self.downgrade();
        glib::spawn_future_local(async move {
            glib::timeout_future(PLAYER_DELAY).await;
            let Some(pane) = pane.upgrade() else {
                return;
            };
            if pane.imp().media_generation.get() == generation {
                pane.start_player(&path, &source);
            }
        });
    }

    /// An inline player for the audio or video file at `path`, decoded
    /// in a player process ([`crate::media_player`]); its length joins the
    /// Properties once the stream knows it. A player that fails or dies
    /// leaves the item's art, as does one the app stops before changing
    /// its file.
    fn start_player(&self, path: &std::path::Path, source: &str) {
        let imp = self.imp();
        let shown = imp.shown_media.borrow().clone();
        let Some(MediaPreview::Recording {
            is_video,
            art,
            name,
            cover,
            ..
        }) = shown
        else {
            return;
        };
        let scale = u32::try_from(self.scale_factor().max(1)).unwrap_or(1);
        let kind = if is_video {
            crate::media_player::Kind::Video
        } else {
            crate::media_player::Kind::Audio
        };
        let size = |pixels: i32| u32::try_from(pixels).unwrap_or(1) * scale;
        let stream = crate::media_player::PlayerStream::new(
            path,
            source,
            kind,
            size(self.picture_width()),
            size(self.video_room()),
        );
        imp.player.replace(Some(stream.clone()));
        let (player, bar) = if self.has_pane_controls() {
            let song = (!is_video).then(|| AudioCard::compact(art, &name));
            if let Some(song) = &song {
                song.show_cover(cover);
            }
            let (player, bar) = player_with_bar(&stream, song.as_ref(), self.video_height());
            imp.song.replace(song);
            self.show_song_texts();
            (player, Some(bar))
        } else {
            (desktop_player(&stream, is_video, art, self.video_height()), None)
        };
        imp.media_bar.replace(bar);
        self.set_preview_widget(Some(&player));
        // Dolphin's "auto-play": off unless the user turned it on, and
        // never for the item whose player the app just stopped, nor for
        // the item under the pointer (PROP-010).
        let held = imp.holds_auto_play.replace(false);
        let viewer_open = imp.viewer_holds_auto_play.get();
        if self.options().auto_play && !held && !viewer_open && stream.error().is_none() {
            if imp.shows_hovered.get() {
                imp.auto_play_withheld.set(true);
            } else {
                stream.play();
            }
        }
        // Played by hand: selecting the item later starts nothing again.
        let pane = self.downgrade();
        stream.connect_playing_notify(move |stream| {
            if let Some(pane) = pane.upgrade().filter(|_| stream.is_playing()) {
                pane.imp().auto_play_withheld.set(false);
            }
        });
        // The video's own shape is known with its first frame.
        if is_video {
            stream.connect_invalidate_size(glib::clone!(
                #[weak(rename_to = pane)]
                self,
                move |_| pane.fit_preview_later()
            ));
        }
        let generation = imp.media_generation.get();
        let pane = self.downgrade();
        stream.connect_prepared_notify(move |stream| {
            let Some(pane) = pane.upgrade() else {
                return;
            };
            let micros = stream.duration();
            if pane.imp().media_generation.get() == generation && stream.is_prepared() && micros > 0 {
                pane.add_media_property("Length", length_text(micros));
            }
        });
        let pane = self.downgrade();
        let shows_art = move || {
            let pane = pane.upgrade()?;
            (pane.imp().media_generation.get() == generation).then(|| {
                pane.stop_player();
                pane.set_preview_widget(None);
                pane
            })
        };
        let on_error = shows_art.clone();
        stream.connect_error_notify(move |stream| {
            if stream.error().is_some() {
                on_error();
            }
        });
        if stream.error().is_some() {
            shows_art();
            return;
        }
        stream.connect_local("released", false, move |_| {
            if let Some(pane) = shows_art() {
                pane.imp().holds_auto_play.set(true);
            }
            None
        });
    }

    /// Shows the song's own title, artists and album over its bar, once the
    /// reader of the rows ([`super::metadata`]) has found them.
    pub(super) fn show_song_texts(&self) {
        let imp = self.imp();
        if let Some(song) = &*imp.song.borrow() {
            let rows = imp.metadata.rows();
            let text = |key: &str| {
                rows.iter()
                    .find(|(name, ..)| *name == key)
                    .map(|(.., value)| value.as_str())
            };
            song.set_texts(text("Title"), text("Contributing artists"), text("Album"));
        }
    }

    /// The song's texts over its bar and whether its cover shows, for
    /// tests.
    #[cfg(test)]
    pub(in crate::window) fn song_shown(&self) -> Option<(Vec<String>, bool)> {
        self.imp().song.borrow().as_ref().map(AudioCard::shown)
    }

    /// Keeps the pane's auto-play from starting a player while `held`: the
    /// enlarged preview in front plays the recording itself, so stepping
    /// onto one there never plays it twice (#40).
    pub(in crate::window) fn hold_auto_play_for_viewer(&self, held: bool) {
        self.imp().viewer_holds_auto_play.set(held);
    }

    /// The players the pane shows, each with its stream: the desktop's
    /// `gtk::Video` or `gtk::MediaControls`, or over the compact bar the
    /// video's picture, else the bar; for tests.
    #[cfg(test)]
    pub(in crate::window) fn shown_players(&self) -> Vec<(gtk::Widget, gtk::MediaStream)> {
        use crate::test_support::harness::descendants;
        let mut players: Vec<(gtk::Widget, gtk::MediaStream)> = descendants::<gtk::Video>(self)
            .into_iter()
            .filter_map(|video| video.media_stream().map(|stream| (video.upcast(), stream)))
            .collect();
        players.extend(
            descendants::<gtk::MediaControls>(self)
                .into_iter()
                .filter_map(|controls| controls.media_stream().map(|stream| (controls.upcast(), stream))),
        );
        let imp = self.imp();
        let bar = imp.media_bar.borrow().clone();
        let stream = imp.player.borrow().clone();
        if let (Some(bar), Some(stream)) = (bar, stream) {
            if let Some(column) = bar.widget().parent() {
                let video = column
                    .first_child()
                    .filter(|child| child.has_css_class(PANE_VIDEO));
                players.push((
                    video.unwrap_or_else(|| bar.widget().clone().upcast()),
                    stream.upcast(),
                ));
            }
        }
        players
    }

    /// The compact bar shown, if any, for tests.
    #[cfg(test)]
    pub(in crate::window) fn media_bar_shown(
        &self,
    ) -> Option<crate::window::preview_controls::PaneMediaShown> {
        let bar = self.imp().media_bar.borrow().clone()?;
        bar.widget().parent().is_some().then(|| bar.shown())
    }

    /// Stops the player shown, if any: paused, its pipeline set to NULL,
    /// then let go.
    pub(super) fn stop_player(&self) {
        self.imp().song.take();
        self.imp().auto_play_withheld.set(false);
        if let Some(player) = self.imp().player.take() {
            player.end();
        }
    }
}
