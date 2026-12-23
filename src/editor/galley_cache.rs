use crate::constants::editor::LINE_GALLEY_CACHE_SLOTS;
use crate::editor::buffer::EditorBuffer;
use crate::models::editor::LanguageId;
use egui::epaint::text::TextOptions;
use egui::Galley;
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct FontAtlasTracker {
    prev_options: Option<TextOptions>,
    prev_height: usize,
    prev_fill_ratio: f32,
    epoch: u64,
}

impl FontAtlasTracker {
    pub fn observe(&mut self, ctx: &egui::Context) -> u64 {
        let (options, height, fill_ratio) = ctx.fonts(|fonts| {
            (
                *fonts.options(),
                fonts.font_image_resolution()[1],
                fonts.font_atlas_fill_ratio(),
            )
        });
        let reset = match self.prev_options {
            None => false,
            Some(prev_options) => {
                prev_options != options
                    || height < self.prev_height
                    || (height == self.prev_height && fill_ratio < self.prev_fill_ratio)
            }
        };
        if reset {
            self.epoch = self.epoch.wrapping_add(1);
        }
        self.prev_options = Some(options);
        self.prev_height = height;
        self.prev_fill_ratio = fill_ratio;
        self.epoch
    }
}

#[derive(Clone)]
struct CodeGalleySlot {
    line_idx: usize,
    galley: Arc<Galley>,
}

#[derive(Clone)]
struct GutterGalleySlot {
    line_idx: usize,
    is_active: bool,
    galley: Arc<Galley>,
}

#[derive(Clone)]
pub struct LineGalleyCache {
    code_slots: Vec<Option<CodeGalleySlot>>,
    gutter_slots: Vec<Option<GutterGalleySlot>>,
    cached_revision: u64,
    cached_language: LanguageId,
    cached_ppp_bits: u32,
    cached_style_epoch: u64,
    cached_font_atlas_epoch: u64,
    pub scratch_line: String,
    pub scratch_tab_expanded: String,
}

impl std::fmt::Debug for LineGalleyCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LineGalleyCache")
            .field("cached_revision", &self.cached_revision)
            .field("cached_language", &self.cached_language)
            .field("cached_ppp_bits", &self.cached_ppp_bits)
            .finish_non_exhaustive()
    }
}

impl Default for LineGalleyCache {
    fn default() -> Self {
        Self::new()
    }
}

impl LineGalleyCache {
    pub fn new() -> Self {
        Self {
            code_slots: vec![None; LINE_GALLEY_CACHE_SLOTS],
            gutter_slots: vec![None; LINE_GALLEY_CACHE_SLOTS],
            cached_revision: 0,
            cached_language: LanguageId::Plain,
            cached_ppp_bits: 0,
            cached_style_epoch: 0,
            cached_font_atlas_epoch: 0,
            scratch_line: String::new(),
            scratch_tab_expanded: String::new(),
        }
    }

    pub fn reset(&mut self) {
        self.clear_slots();
        self.cached_revision = 0;
        self.cached_ppp_bits = 0;
        self.cached_style_epoch = 0;
        self.cached_font_atlas_epoch = 0;
    }

    pub fn sync(
        &mut self,
        buffer: &EditorBuffer,
        language: LanguageId,
        pixels_per_point: f32,
        style_epoch: u64,
        font_atlas_epoch: u64,
    ) {
        let rev = buffer.revision();
        let ppp_bits = pixels_per_point.to_bits();
        if self.cached_language != language
            || self.cached_ppp_bits != ppp_bits
            || self.cached_style_epoch != style_epoch
            || self.cached_font_atlas_epoch != font_atlas_epoch
        {
            self.clear_slots();
            self.cached_language = language;
            self.cached_ppp_bits = ppp_bits;
            self.cached_style_epoch = style_epoch;
            self.cached_font_atlas_epoch = font_atlas_epoch;
            self.cached_revision = rev;
            return;
        }
        if self.cached_revision != rev {
            let dirty_line = buffer.earliest_dirty_line_since(self.cached_revision).unwrap_or(0);
            self.invalidate_from(dirty_line);
            self.cached_revision = rev;
        }
    }

    pub fn code_galley(&self, line_idx: usize) -> Option<&Arc<Galley>> {
        let slot = line_idx & (LINE_GALLEY_CACHE_SLOTS - 1);
        self.code_slots
            .get(slot)
            .and_then(|entry| entry.as_ref())
            .filter(|entry| entry.line_idx == line_idx)
            .map(|entry| &entry.galley)
    }

    pub fn store_code_galley(&mut self, line_idx: usize, galley: Arc<Galley>) {
        let slot = line_idx & (LINE_GALLEY_CACHE_SLOTS - 1);
        if let Some(target) = self.code_slots.get_mut(slot) {
            *target = Some(CodeGalleySlot { line_idx, galley });
        }
    }

    pub fn gutter_galley(&self, line_idx: usize, is_active: bool) -> Option<&Arc<Galley>> {
        let slot = line_idx & (LINE_GALLEY_CACHE_SLOTS - 1);
        self.gutter_slots
            .get(slot)
            .and_then(|entry| entry.as_ref())
            .filter(|entry| entry.line_idx == line_idx && entry.is_active == is_active)
            .map(|entry| &entry.galley)
    }

    pub fn store_gutter_galley(&mut self, line_idx: usize, is_active: bool, galley: Arc<Galley>) {
        let slot = line_idx & (LINE_GALLEY_CACHE_SLOTS - 1);
        if let Some(target) = self.gutter_slots.get_mut(slot) {
            *target = Some(GutterGalleySlot {
                line_idx,
                is_active,
                galley,
            });
        }
    }

    fn clear_slots(&mut self) {
        self.code_slots.fill(None);
        self.gutter_slots.fill(None);
    }

    fn invalidate_from(&mut self, dirty_line: usize) {
        if dirty_line == 0 {
            self.clear_slots();
            return;
        }
        for slot in &mut self.code_slots {
            if slot.as_ref().is_some_and(|entry| entry.line_idx >= dirty_line) {
                *slot = None;
            }
        }
        for slot in &mut self.gutter_slots {
            if slot.as_ref().is_some_and(|entry| entry.line_idx >= dirty_line) {
                *slot = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, RawInput, Rect, Vec2, Visuals};

    #[test]
    fn sync_invalidates_only_from_dirty_line() {
        let mut cache = LineGalleyCache::new();
        let mut buffer = EditorBuffer::from_raw_text("a\nb\nc\nd");
        cache.sync(&buffer, LanguageId::Plain, 1.0, 0, 0);

        let rev0 = buffer.revision();
        buffer.set_cursor(buffer.line_col_to_char(2, 1), false);
        buffer.insert_text("x");
        assert_eq!(buffer.earliest_dirty_line_since(rev0), Some(2));
        cache.sync(&buffer, LanguageId::Plain, 1.0, 0, 0);
        assert_eq!(cache.cached_revision, buffer.revision());
    }

    #[test]
    fn sync_invalidates_all_slots_when_font_atlas_epoch_changes() {
        let ctx = egui::Context::default();
        let mut galley_opt = None;
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(256.0, 64.0))),
                ..Default::default()
            },
            |ui| {
                galley_opt = Some(ui.painter().layout_no_wrap(
                    "console.log(1);".to_owned(),
                    egui::FontId::monospace(16.0),
                    egui::Color32::WHITE,
                ));
            },
        );
        out.textures_delta.clear();
        let Some(galley) = galley_opt else {
            panic!("expected galley");
        };

        let mut cache = LineGalleyCache::new();
        let buffer = EditorBuffer::from_raw_text("console.log(1);");
        cache.sync(&buffer, LanguageId::Plain, 1.0, 1, 0);
        cache.store_code_galley(0, Arc::clone(&galley));
        cache.store_gutter_galley(0, true, Arc::clone(&galley));
        assert!(cache.code_galley(0).is_some());
        assert!(cache.gutter_galley(0, true).is_some());

        cache.sync(&buffer, LanguageId::Plain, 1.0, 1, 1);
        assert!(cache.code_galley(0).is_none());
        assert!(cache.gutter_galley(0, true).is_none());
    }

    #[test]
    fn font_atlas_tracker_increments_epoch_on_dark_to_light_switch() {
        let ctx = egui::Context::default();
        let mut tracker = FontAtlasTracker::default();
        let mut time = 0.0;
        let mut observed = Vec::new();

        let mut run_frame = |switch_to_light: bool| {
            time += 1.0 / 64.0;
            let mut epoch = 0;
            let mut out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(256.0, 64.0))),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    let c = ui.ctx().clone();
                    epoch = tracker.observe(&c);
                    let _ = ui.painter().layout_no_wrap(
                        "hello".to_owned(),
                        egui::FontId::monospace(16.0),
                        egui::Color32::WHITE,
                    );
                    if switch_to_light {
                        c.set_visuals(Visuals::light());
                    }
                },
            );
            out.textures_delta.clear();
            epoch
        };

        observed.push(run_frame(false));
        observed.push(run_frame(true));
        observed.push(run_frame(false));

        assert_eq!(observed[0], 0);
        assert_eq!(observed[1], 0);
        assert_eq!(observed[2], 1);
    }
}
