//! The clip preview: video stage and the controls strip over its foot.

use crate::render::*;

impl Renderer {
    pub(crate) fn render_player(
        &mut self,
        model: &UiModel,
        left: f32,
        right: f32,
        height: f32,
    ) -> Result<(), String> {
        let title = model
            .active_clip()
            .map_or(self.strings.preview_title, |clip| clip.title.as_str());
        let actions_left = right - self.clip_actions_width();
        self.page_toolbar(title, left, actions_left - 16.0, Action::Back)?;
        if let Some(index) = model.active_clip {
            self.clip_actions(actions_left, content_top() + 2.0, index)?;
        }
        if model.active_clip().is_none() {
            self.empty_state(self.strings.clip_unavailable, left, right, PLAYER_TOP)?;
            return Ok(());
        }
        let stage = video_stage(left, right, height, model);
        // square like the child window on top of it; a window region cannot be antialiased
        self.fill(stage, 0x000000, 0.0)?;
        // the controls strip floats over the foot of the video in its own widget
        self.hits.push(HitRegion {
            rect: stage,
            action: Action::PlayPause,
        });
        // the clip arrows sit in the gutters beside the picture, where they used to
        let center = (stage.top + stage.bottom) / 2.0;
        let size = ((stage.left - left) - 4.0).clamp(16.0, 26.0);
        for (offset, glyph, action, x) in [
            (
                -1,
                Glyph::ChevronLeft,
                Action::PreviousClip,
                (left + stage.left) / 2.0,
            ),
            (
                1,
                Glyph::ChevronRight,
                Action::NextClip,
                (stage.right + right) / 2.0,
            ),
        ] {
            if model.adjacent_clip(offset).is_some() {
                self.door(
                    rect(
                        x - size / 2.0,
                        center - size / 2.0,
                        x + size / 2.0,
                        center + size / 2.0,
                    ),
                    glyph,
                    false,
                    action,
                )?;
            }
        }
        Ok(())
    }

    pub(crate) fn clip_actions_width(&self) -> f32 {
        let labels = [
            self.strings.rename,
            self.strings.edit_clip,
            self.strings.delete_clip,
        ];
        labels
            .iter()
            .map(|label| self.measure(label, &self.small_center) + 28.0)
            .sum::<f32>()
            + 8.0 * (labels.len() - 1) as f32
    }

    /// The preview's clip actions as quick pills in the title row, delete last.
    pub(crate) fn clip_actions(&mut self, left: f32, top: f32, index: usize) -> Result<(), String> {
        let mut x = left;
        for (label, action, destructive) in [
            (self.strings.rename, Action::RenameActiveClip, false),
            (self.strings.edit_clip, Action::EditActiveClip, false),
            (self.strings.delete_clip, Action::DeleteClip(index), true),
        ] {
            let width = self.measure(label, &self.small_center) + 28.0;
            self.quick_button(
                rect(x, top, x + width, top + 28.0),
                label,
                action,
                destructive,
            )?;
            x += width + 8.0;
        }
        Ok(())
    }

    /// Back chevron and page title in one row, the macOS navigation bar.
    pub(crate) fn page_toolbar(
        &mut self,
        title: &str,
        left: f32,
        right: f32,
        back: Action,
    ) -> Result<(), String> {
        let top = content_top();
        self.door(
            rect(left - 4.0, top + 3.0, left + 22.0, top + 29.0),
            Glyph::ChevronLeft,
            false,
            back,
        )?;
        self.text(
            &self.shorten(title, &self.page_title, right - left - 36.0),
            rect(left + 34.0, top, right, top + 32.0),
            &self.page_title.clone(),
            self.palette.primary,
        )
    }

    /// One slider for seeking and levels: a 4 px track, the filled part in ink and
    /// a white knob that grows while the pointer is on it.
    pub(crate) fn slider(
        &self,
        track: LogicalRect,
        fraction: f32,
        hovered: bool,
    ) -> Result<(), String> {
        let center = (track.top + track.bottom) / 2.0;
        let track = rect(track.left, center - 2.0, track.right, center + 2.0);
        self.tint(track, 0.12, 2.0)?;
        let x = track.left + (track.right - track.left) * fraction.clamp(0.0, 1.0);
        if x > track.left + 1.0 {
            self.fill(
                rect(track.left, track.top, x, track.bottom),
                mix(self.palette.surface, self.palette.primary, 0.82),
                2.0,
            )?;
        }
        let radius = if hovered { 8.0 } else { 6.5 };
        let knob = rect(x - radius, center - radius, x + radius, center + radius);
        for (spread, alpha) in [(2.0, 0.08), (1.0, 0.16)] {
            self.fill_alpha(
                rect(
                    knob.left - spread,
                    knob.top - spread + 1.0,
                    knob.right + spread,
                    knob.bottom + spread + 1.0,
                ),
                0x000000,
                alpha,
                radius + spread,
            )?;
        }
        self.fill(knob, 0xffffff, radius)?;
        self.stroke(knob, 0xd9d9d9, radius, 0.5)
    }

    /// The strip over the foot of the video: a shade from clear to dark, the seek rail,
    /// then YouTube's row of play, clip arrows, sound with its level and the time, the
    /// fullscreen door at the right.
    pub(crate) fn render_player_controls(
        &mut self,
        model: &UiModel,
        width: f32,
        height: f32,
    ) -> Result<(), String> {
        self.shade(rect(0.0, 0.0, width, height))?;
        let layout = controls_layout(width);
        let seek = Action::DragPlayerSeek;
        let lit = if self.is_hovered(&seek) || self.held.as_ref() == Some(&seek) {
            self.hover_progress
        } else {
            0.0
        };
        let progress = if model.player_duration_seconds > 0.0 {
            (model.player_position_seconds / model.player_duration_seconds) as f32
        } else {
            0.0
        };
        self.bar(layout.seek, progress, 3.0 + 2.0 * lit, lit)?;
        self.hits.push(HitRegion {
            rect: rect(
                layout.seek.left - 6.0,
                layout.seek.top - 12.0,
                layout.seek.right + 6.0,
                layout.seek.bottom + 12.0,
            ),
            action: seek,
        });
        self.floating_glyph(
            layout.play,
            if model.player_playing {
                Glyph::Pause
            } else {
                Glyph::Play
            },
            self.palette.primary,
            Some(Action::PlayPause),
        )?;
        self.floating_glyph(
            layout.sound,
            if model.player_volume_percent == 0 {
                Glyph::Muted
            } else {
                Glyph::Audio
            },
            self.palette.primary,
            Some(Action::ToggleMute),
        )?;
        self.volume_slider(model, layout.volume)?;
        self.text(
            &format!(
                "{} / {}",
                format_player_time(model.player_position_seconds),
                format_player_time(model.player_duration_seconds)
            ),
            layout.time,
            &self.small.clone(),
            self.palette.secondary,
        )?;
        self.floating_glyph(
            layout.fullscreen,
            Glyph::Fullscreen,
            self.palette.primary,
            Some(Action::ToggleFullscreen),
        )
    }

    /// YouTube's bar: a thin white track at 20 %, the played part in white, and a knob
    /// that grows out of it while the pointer is on the rail.
    pub(crate) fn bar(
        &self,
        rail: LogicalRect,
        fraction: f32,
        thickness: f32,
        knob: f32,
    ) -> Result<(), String> {
        let center = (rail.top + rail.bottom) / 2.0;
        let track = rect(
            rail.left,
            center - thickness / 2.0,
            rail.right,
            center + thickness / 2.0,
        );
        self.fill_alpha(track, 0xffffff, 0.2, thickness / 2.0)?;
        let x = rail.left + (rail.right - rail.left) * fraction.clamp(0.0, 1.0);
        if x > track.left {
            self.fill(
                rect(track.left, track.top, x, track.bottom),
                0xffffff,
                thickness / 2.0,
            )?;
        }
        let radius = 6.5 * knob.clamp(0.0, 1.0);
        if radius > 0.5 {
            self.fill(
                rect(x - radius, center - radius, x + radius, center + radius),
                0xffffff,
                radius,
            )?;
        }
        Ok(())
    }

    /// The level slides out of the sound door while the pointer rests on either, as
    /// on YouTube, and stays while it is dragged.
    fn volume_slider(&mut self, model: &UiModel, open: LogicalRect) -> Result<(), String> {
        let volume = Action::DragPlayerVolume;
        let wanted = self.held.as_ref() == Some(&volume)
            || self.is_hovered(&Action::ToggleMute)
            || self.is_hovered(&volume);
        let now = Instant::now();
        let reduced = self.reduced_motion;
        let motion = self.volume_motion.get_or_insert_with(|| {
            rewa_shell::motion::Motion::with_curve(0.0, rewa_shell::motion::Curve::Glide)
        });
        motion.retarget(if wanted { 1.0 } else { 0.0 }, now, reduced);
        let opening = motion.value(now).clamp(0.0, 1.0);
        self.navigation_was_moving |= motion.active(now);
        if opening < 0.02 {
            return Ok(());
        }
        let rail = rect(
            open.left,
            open.top,
            open.left + (open.right - open.left) * opening,
            open.bottom,
        );
        self.bar(
            rail,
            f32::from(model.player_volume_percent) / 100.0,
            3.0,
            0.85,
        )?;
        self.hits.push(HitRegion {
            rect: rect(
                rail.left - 8.0,
                rail.top - 14.0,
                rail.right + 8.0,
                rail.bottom + 14.0,
            ),
            action: volume,
        });
        Ok(())
    }
}
