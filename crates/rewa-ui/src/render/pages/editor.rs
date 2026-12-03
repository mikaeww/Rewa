//! The trim editor: the video, the film strip with keyframe-snapped handles under
//! it, and the three ways out: discard, replace the original, save as a new clip.

use crate::render::*;

impl Renderer {
    pub(crate) fn render_editor(
        &mut self,
        model: &UiModel,
        left: f32,
        right: f32,
        height: f32,
    ) -> Result<(), String> {
        if model.active_clip().is_none() {
            self.page_toolbar(self.strings.edit_clip, left, right, Action::Back)?;
            self.empty_state(self.strings.clip_unavailable, left, right, PLAYER_TOP)?;
            return Ok(());
        }
        let actions_left = right - self.editor_actions_width(model);
        self.page_toolbar(
            self.strings.edit_clip,
            left,
            actions_left - 16.0,
            Action::Back,
        )?;
        self.editor_actions(model, actions_left, content_top() + 2.0)?;

        let stage = video_stage(left, right, height, model);
        // square corners: the editor shows the whole frame, a rounded region would crop it
        self.fill(stage, 0x000000, 0.0)?;
        self.hits.push(HitRegion {
            rect: stage,
            action: Action::PlayPause,
        });
        self.render_editor_strip(model, stage)
    }

    /// Discard, replace the original, save as a new clip: the last is the primary and
    /// reads "saving" while the cut runs.
    fn editor_action_labels(&self, model: &UiModel) -> [&'static str; 3] {
        [
            self.strings.discard,
            self.strings.replace_original,
            if model.editor_working {
                self.strings.saving
            } else {
                self.strings.new_clip
            },
        ]
    }

    fn editor_actions_width(&self, model: &UiModel) -> f32 {
        self.editor_action_labels(model)
            .iter()
            .map(|label| self.measure(label, &self.button) + 28.0)
            .sum::<f32>()
            + 16.0
    }

    fn editor_actions(&mut self, model: &UiModel, left: f32, top: f32) -> Result<(), String> {
        let enabled = model.editor_timing.is_some() && !model.editor_working;
        let [discard, replace, save] = self.editor_action_labels(model);
        let mut x = left;
        for (label, action, primary) in [
            (discard, Some(Action::Back), false),
            (replace, enabled.then_some(Action::ReplaceCut), false),
            (save, enabled.then_some(Action::SaveCut), true),
        ] {
            let width = self.measure(label, &self.button) + 28.0;
            let (background, foreground) = if primary && enabled {
                (self.palette.accent, self.palette.accent_text)
            } else if action.is_some() {
                (self.palette.surface, self.palette.primary)
            } else {
                (self.palette.surface, self.palette.muted)
            };
            self.pill(
                rect(x, top, x + width, top + 28.0),
                background,
                label,
                foreground,
                action,
            )?;
            x += width + 8.0;
        }
        Ok(())
    }

    /// Under the editor's video: play and the time on the left, the kept range's times
    /// on the right, then the clip as a film strip with the range framed by its handles
    /// and the playhead through it.
    pub(crate) fn render_editor_strip(
        &mut self,
        model: &UiModel,
        stage: LogicalRect,
    ) -> Result<(), String> {
        let Some(clip) = model.active_clip() else {
            return Ok(());
        };
        let row = stage.bottom + 24.0;
        self.floating_glyph(
            rect(stage.left - 6.0, row - 18.0, stage.left + 26.0, row + 18.0),
            if model.player_playing {
                Glyph::Pause
            } else {
                Glyph::Play
            },
            self.palette.primary,
            Some(Action::PlayPause),
        )?;
        let middle = (stage.left + stage.right) / 2.0;
        self.text(
            &format!(
                "{} / {}",
                format_player_time(model.player_position_seconds),
                format_player_time(model.player_duration_seconds)
            ),
            rect(stage.left + 34.0, row - 18.0, middle, row + 18.0),
            &self.small.clone(),
            self.palette.muted,
        )?;
        self.text(
            &format!(
                "{} – {}   {} {}",
                format_editor_time(model.editor_start),
                format_editor_time(model.editor_end),
                self.strings.field_length,
                format_editor_time(model.editor_selected_duration())
            ),
            rect(middle, row - 18.0, stage.right, row + 18.0),
            &self.small_right.clone(),
            self.palette.muted,
        )?;
        let track = editor_track(stage);
        self.film_strip(&clip.path, track)?;
        let duration = model
            .editor_timing
            .as_ref()
            .map_or(0.0, |timing| timing.duration.as_secs_f64());
        if duration <= 0.0 {
            return Ok(());
        }
        let x_at = |seconds: f64| {
            track.left + (track.right - track.left) * (seconds / duration).clamp(0.0, 1.0) as f32
        };
        let start_x = x_at(model.editor_start.as_secs_f64());
        let end_x = x_at(model.editor_end.as_secs_f64());
        let playhead_x = x_at(model.player_position_seconds);
        // what the cut drops goes dark
        self.fill_alpha(
            rect(track.left, track.top, start_x, track.bottom),
            0x000000,
            0.6,
            0.0,
        )?;
        self.fill_alpha(
            rect(end_x, track.top, track.right, track.bottom),
            0x000000,
            0.6,
            0.0,
        )?;
        self.hits.push(HitRegion {
            rect: rect(track.left, track.top - 8.0, track.right, track.bottom + 8.0),
            action: Action::DragEditorPlayhead,
        });
        const HANDLE: f32 = 10.0;
        const BAR: f32 = 3.0;
        let ink = self.palette.primary;
        self.fill(rect(start_x, track.top - BAR, end_x, track.top), ink, 0.0)?;
        self.fill(
            rect(start_x, track.bottom, end_x, track.bottom + BAR),
            ink,
            0.0,
        )?;
        let center = (track.top + track.bottom) / 2.0;
        for (handle, action) in [
            (
                rect(
                    start_x - HANDLE,
                    track.top - BAR,
                    start_x,
                    track.bottom + BAR,
                ),
                Action::DragEditorStart,
            ),
            (
                rect(end_x, track.top - BAR, end_x + HANDLE, track.bottom + BAR),
                Action::DragEditorEnd,
            ),
        ] {
            let lit = if self.is_hovered(&action) {
                mix(ink, self.palette.secondary, 0.35)
            } else {
                ink
            };
            self.fill(handle, lit, 3.0)?;
            let grip = (handle.left + handle.right) / 2.0;
            self.fill(
                rect(grip - 1.0, center - 9.0, grip + 1.0, center + 9.0),
                self.palette.surface,
                1.0,
            )?;
            self.hits.push(HitRegion {
                rect: rect(
                    handle.left - 6.0,
                    handle.top - 6.0,
                    handle.right + 6.0,
                    handle.bottom + 6.0,
                ),
                action,
            });
        }
        self.fill(
            rect(
                playhead_x - 1.0,
                track.top - 8.0,
                playhead_x + 1.0,
                track.bottom + 8.0,
            ),
            ink,
            1.0,
        )
    }

    /// The clip across the track; the shell's one thumbnail stands in for every frame.
    fn film_strip(&mut self, path: &Path, track: LogicalRect) -> Result<(), String> {
        self.push_clip(track)?;
        self.fill(track, 0x000000, 0.0)?;
        let tile_width = (track.bottom - track.top) * 16.0 / 9.0;
        let tiles = ((track.right - track.left) / tile_width).ceil().max(1.0) as usize;
        let mut drawn = Ok(());
        for tile in 0..tiles {
            let left = track.left + tile as f32 * tile_width;
            let frame = rect(left, track.top, left + tile_width, track.bottom);
            if let Err(error) = self.draw_thumbnail(path, frame, 0.0) {
                drawn = Err(error);
                break;
            }
        }
        self.pop_clip();
        drawn.map(|_| ())
    }
}
