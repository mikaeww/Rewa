//! `rewa-ui --render OUT.png [page] [theme] [WIDTHxHEIGHT]`: paints one page into a
//! PNG without opening a window, for checking the interface against the Windows
//! one. It reads the real configuration and clips but never writes them.

use std::path::Path;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{graphene, gsk};
use rewa_core::config::Theme;

use crate::model::{Action, Page, SettingsSection, UiModel};
use crate::render::{PLAYER_CONTROLS_HEIGHT, Renderer, controls_layout, controls_picture};

pub fn render(arguments: &[String]) -> Result<(), String> {
    let [output, rest @ ..] = arguments else {
        return Err("usage: rewa-ui --render OUT.png [page] [theme] [WIDTHxHEIGHT]".into());
    };
    gtk::init().map_err(|error| error.to_string())?;
    let mut model = UiModel::load()?;
    crate::app::load_machine(&mut model);
    let (mut width, mut height) = (1440.0, 900.0);
    for argument in rest {
        apply(&mut model, argument, &mut width, &mut height)?;
    }
    let widget = gtk::DrawingArea::new();
    let family = crate::app::interface_family();
    let mut renderer = Renderer::new(
        widget.pango_context(),
        &family,
        model.paths.thumbnail_dir.clone(),
        true,
    );
    // the first frame asks for thumbnails; wait until they stop arriving
    paint(&mut renderer, &model, width, height)?;
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut quiet = 0;
    while Instant::now() < deadline && quiet < 10 {
        std::thread::sleep(Duration::from_millis(100));
        quiet = if renderer.collect_images() {
            0
        } else {
            quiet + 1
        };
        paint(&mut renderer, &model, width, height)?;
    }
    let node = paint(&mut renderer, &model, width, height)?;
    let display = gtk::gdk::Display::default().ok_or("no display")?;
    let cairo = gsk::CairoRenderer::new();
    cairo
        .realize_for_display(&display)
        .map_err(|error| error.to_string())?;
    let texture = cairo.render_texture(&node, Some(&graphene::Rect::new(0.0, 0.0, width, height)));
    cairo.unrealize();
    texture
        .save_to_png(Path::new(output))
        .map_err(|error| error.to_string())
}

fn paint(
    renderer: &mut Renderer,
    model: &UiModel,
    width: f32,
    height: f32,
) -> Result<gsk::RenderNode, String> {
    let snapshot = gtk::Snapshot::new();
    renderer.paint(&snapshot, model, width, height, false)?;
    if model.page == Page::Player && model.active_clip.is_some() {
        // the strip is its own widget in the window; here it lands over the picture's foot,
        // with the pointer resting on the sound door so the level shows open
        let picture = controls_picture(model, width as u32, height as u32, false);
        let strip_width = picture.right - picture.left;
        let strip_height = PLAYER_CONTROLS_HEIGHT;
        let sound = controls_layout(strip_width).sound;
        snapshot.save();
        snapshot.translate(&graphene::Point::new(
            picture.left,
            picture.bottom - strip_height,
        ));
        renderer.paint_player_controls(&snapshot, model, strip_width, strip_height)?;
        if renderer.hovered() != Some(&Action::ToggleMute) {
            renderer.update_hover(
                (sound.left + sound.right) / 2.0,
                (sound.top + sound.bottom) / 2.0,
            );
            renderer.paint_player_controls(&snapshot, model, strip_width, strip_height)?;
        }
        snapshot.restore();
    }
    snapshot
        .to_node()
        .ok_or_else(|| "nothing was painted".into())
}

fn apply(
    model: &mut UiModel,
    argument: &str,
    width: &mut f32,
    height: &mut f32,
) -> Result<(), String> {
    if let Some((w, h)) = argument.split_once('x')
        && let (Ok(w), Ok(h)) = (w.parse(), h.parse())
    {
        (*width, *height) = (w, h);
        return Ok(());
    }
    let theme = Theme::OPTIONS
        .into_iter()
        .find(|theme| format!("{theme:?}").eq_ignore_ascii_case(argument));
    if let Some(theme) = theme {
        model.config.appearance.theme = theme;
        return Ok(());
    }
    match argument {
        "clips" => model.page = Page::Library,
        "collections" => model.page = Page::Collections,
        "player" => model.open_clip(0),
        "editor" => {
            model.open_clip(0);
            if model.edit_active_clip() {
                model.apply_editor_timing(rewa_core::trim::ClipTiming {
                    duration: Duration::from_secs(30),
                    keyframes: Vec::new(),
                });
                model.set_editor_start(200);
                model.set_editor_end(800);
                model.player_position_seconds = 12.0;
            }
        }
        "capture" => model.capture_panel_open = true,
        "filters" => model.filter_panel_open = true,
        "general" | "recording" | "audio" | "storage" | "about" => {
            model.page = Page::Settings;
            model.settings_section = match argument {
                "general" => SettingsSection::General,
                "recording" => SettingsSection::Capture,
                "audio" => SettingsSection::Audio,
                "storage" => SettingsSection::Storage,
                _ => SettingsSection::About,
            };
        }
        "english" => {
            model.config.appearance.language = rewa_core::config::Language::English;
            model.refresh_language();
        }
        other => return Err(format!("unknown render option: {other}")),
    }
    Ok(())
}
