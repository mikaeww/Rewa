//! Clip playback through GTK's media stream (GStreamer underneath), with the
//! calls the Windows Media Foundation player offers the interface.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerSnapshot {
    pub ready: bool,
    pub playing: bool,
    pub position_seconds: f64,
    pub duration_seconds: f64,
    pub aspect_ratio: f32,
    pub video_width: u32,
    pub video_height: u32,
}

pub struct Player {
    media: gtk::MediaFile,
    loaded: bool,
    seek: Rc<Cell<SeekState>>,
    /// Repainted for every new frame, as the Windows child window repaints itself.
    surface: glib::WeakRef<gtk::Widget>,
    /// Repainted when the stream changes, for the fullscreen playback row.
    controls: glib::WeakRef<gtk::Widget>,
}

#[derive(Clone, Copy, Default)]
struct SeekState {
    /// Where the playhead is headed until the running seek lands.
    target: Option<i64>,
    /// The latest request, held back while an earlier seek still runs.
    waiting: Option<i64>,
}

const MICROSECONDS: f64 = 1_000_000.0;

impl Player {
    pub fn new(surface: &impl IsA<gtk::Widget>, controls: &impl IsA<gtk::Widget>) -> Self {
        Self {
            // a placeholder until the first clip opens with its own
            media: gtk::MediaFile::new(),
            loaded: false,
            seek: Rc::default(),
            surface: surface.as_ref().downgrade(),
            controls: controls.as_ref().downgrade(),
        }
    }

    fn new_media(&self) -> gtk::MediaFile {
        let media = gtk::MediaFile::new();
        let state = Rc::clone(&self.seek);
        media.connect_seeking_notify(move |media| {
            if media.is_seeking() {
                return;
            }
            let mut current = state.get();
            match current.waiting.take() {
                Some(timestamp) => {
                    state.set(current);
                    media.seek(timestamp);
                }
                None => state.set(SeekState::default()),
            }
        });
        let surface = self.surface.clone();
        media.connect_invalidate_contents(move |_| {
            if let Some(surface) = surface.upgrade() {
                surface.queue_draw();
            }
        });
        let controls = self.controls.clone();
        media.connect_notify_local(None, move |_, _| {
            if let Some(controls) = controls.upgrade() {
                controls.queue_draw();
            }
        });
        media
    }

    /// The video as GTK paints it; its contents change as frames arrive.
    pub fn paintable(&self) -> gdk::Paintable {
        self.media.clone().upcast()
    }

    /// Opens a clip and starts it as soon as it is ready, like the Windows player.
    pub fn open(&mut self, path: &Path, volume_percent: u8) -> Result<(), String> {
        self.close();
        // GTK keeps the first file's duration and prepared state when a MediaFile
        // gets a second file, so every clip gets its own
        self.media = self.new_media();
        self.media.set_file(Some(&gio::File::for_path(path)));
        self.media
            .set_volume(f64::from(volume_percent.min(100)) / 100.0);
        self.media.play();
        self.loaded = true;
        match self.media.error() {
            Some(error) => Err(error.to_string()),
            None => Ok(()),
        }
    }

    pub fn close(&mut self) {
        if !self.loaded {
            return;
        }
        self.media.pause();
        self.media.clear();
        self.seek.set(SeekState::default());
        self.loaded = false;
    }

    fn loaded(&self) -> Result<(), String> {
        if let Some(error) = self.media.error() {
            return Err(error.to_string());
        }
        if self.loaded {
            Ok(())
        } else {
            Err("No clip is loaded".into())
        }
    }

    pub fn toggle(&self) -> Result<(), String> {
        self.loaded()?;
        if !self.media.is_prepared() {
            return Ok(());
        }
        if self.media.is_playing() {
            self.media.pause();
        } else {
            let snapshot = self.snapshot();
            if self.media.is_ended()
                || (snapshot.duration_seconds > 0.0
                    && snapshot.position_seconds + 0.05 >= snapshot.duration_seconds)
            {
                self.seek_fraction(0.0)?;
            }
            self.media.play();
        }
        Ok(())
    }

    pub fn play(&self) -> Result<(), String> {
        self.loaded()?;
        self.media.play();
        Ok(())
    }

    pub fn seek_fraction(&self, fraction: f64) -> Result<(), String> {
        self.loaded()?;
        if !self.media.is_prepared() || !self.media.is_seekable() {
            return Ok(());
        }
        let duration = self.media.duration();
        let timestamp = (duration as f64 * fraction.clamp(0.0, 1.0)).round() as i64;
        // GTK seeks to the exact frame; a new seek flushes the running one, so on
        // long clips a drag would cancel every seek before it shows a frame
        let waiting = self.media.is_seeking().then_some(timestamp);
        self.seek.set(SeekState {
            target: Some(timestamp),
            waiting,
        });
        if waiting.is_none() {
            self.media.seek(timestamp);
        }
        Ok(())
    }

    pub fn set_volume(&self, percent: u8) -> Result<(), String> {
        self.media.set_volume(f64::from(percent.min(100)) / 100.0);
        Ok(())
    }

    pub fn snapshot(&self) -> PlayerSnapshot {
        if !self.loaded {
            return PlayerSnapshot::default();
        }
        let ready = self.media.is_prepared();
        let duration_seconds = self.media.duration() as f64 / MICROSECONDS;
        // GStreamer reports 0 once a clip has ended; the playhead belongs at the end,
        // as on Windows, so there is something to drag back from
        let seek_target = self.seek.get().target.filter(|_| self.media.is_seeking());
        let position_seconds = if self.media.is_ended() {
            duration_seconds
        } else if let Some(target) = seek_target {
            // the old frame's time would pull the playhead back until the seek lands
            target as f64 / MICROSECONDS
        } else {
            self.media.timestamp() as f64 / MICROSECONDS
        };
        let width = self.media.intrinsic_width().max(0) as u32;
        let height = self.media.intrinsic_height().max(0) as u32;
        PlayerSnapshot {
            ready,
            playing: self.media.is_playing(),
            position_seconds,
            duration_seconds,
            aspect_ratio: if width > 0 && height > 0 {
                width as f32 / height as f32
            } else {
                16.0 / 9.0
            },
            video_width: width,
            video_height: height,
        }
    }
}
