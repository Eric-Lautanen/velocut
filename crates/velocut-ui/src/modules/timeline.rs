// crates/velocut-ui/src/modules/timeline.rs
use super::EditorModule;
use crate::helpers::clip_query;
use crate::helpers::format::fit_label;
use crate::modules::ThumbnailCache;
use crate::theme::{
    ACCENT, ACTION_BTN_FILL, ACTION_BTN_STROKE, CLIP_AUDIO, CLIP_SELECTED, CLIP_VIDEO, DARK_BG_0,
    DARK_BG_2, DARK_BG_3, DARK_BORDER, DARK_TEXT_DIM, PLAYHEAD_BTN_FILL, PLAYHEAD_BTN_STROKE,
};
use egui::{Align2, Color32, FontId, Id, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use uuid::Uuid;
use velocut_core::commands::EditorCommand;
use velocut_core::filters::{FilterKind, FilterParams};
use velocut_core::helpers::time::format_time;
use velocut_core::state::{ClipType, ProjectState};
use velocut_core::transitions::TransitionType;

pub struct TimelineModule {
    /// Which clip ID's outgoing transition popup is open, and where to show it.
    transition_popup: Option<(Uuid, Pos2)>,
    /// True on the frame a transition popup is first opened — suppresses the
    /// click-outside-to-close check so the opening click doesn't immediately
    /// close the popup it just spawned.
    transition_popup_just_opened: bool,

    /// Volume popup: which clip's speaker badge was clicked, and the screen-space
    /// anchor position (bottom-center of the badge). Closed on click outside,
    /// exactly like transition_popup.
    vol_popup: Option<(Uuid, Pos2)>,
    /// True on the frame the vol popup is first opened — suppresses the
    /// click-outside-to-close check so the opening click doesn't immediately
    /// close the popup it just spawned.
    vol_popup_just_opened: bool,

    /// Filter popup: which clip's palette badge was clicked, and anchor pos.
    filter_popup: Option<(Uuid, Pos2)>,
    filter_popup_just_opened: bool,

    /// Tracks (clip_id, target_row) during a cross-track drag for lane highlight.
    /// One-frame latency is imperceptible and avoids a second pass over clips.
    drag_target: Option<(Uuid, usize)>,

    /// (clip_id, row, row origin) captured when a clip drag starts, so the row can
    /// be re-packed on release without drifting away from where it began.
    drag_origin: Option<(Uuid, usize, f64)>,

    /// Whether the hotkey reference popup is currently visible.
    /// Whether the hotkey reference popup is currently visible.
    hotkeys_open: bool,
    /// True on the frame the hotkey popup is first opened — suppresses the
    /// click-outside-to-close check so the opening click doesn't immediately
    /// close the popup it just spawned.
    hotkeys_just_opened: bool,

    /// Last timeline position (seconds) for which a scrub decode was emitted.
    ///
    /// Used to deduplicate `SetPlayhead` commands during ruler and playhead-handle
    /// drags.  At low zoom levels many pixels of mouse movement map to sub-frame
    /// time deltas, firing redundant decode wakes and RGBA allocations.  We skip
    /// the emit when `|new_t - last_t| < 1/30 s` (one frame at 30 fps).
    ///
    /// Reset to a negative sentinel on construction.  Updated whenever a
    /// `SetPlayhead` is actually pushed so the filter stays tight.
    last_scrub_emitted_time: f64,
}

impl TimelineModule {
    pub fn new() -> Self {
        Self {
            transition_popup: None,
            transition_popup_just_opened: false,
            vol_popup: None,
            vol_popup_just_opened: false,
            hotkeys_open: false,
            hotkeys_just_opened: false,
            last_scrub_emitted_time: f64::NEG_INFINITY,
            filter_popup: None,
            filter_popup_just_opened: false,
            drag_target: None,
            drag_origin: None,
        }
    }
}

// ── Small styling helpers ──────────────────────────────────────────────────────
// These keep the toolbar code readable without a macro.

/// Standard toolbar button — consistent height, icon-forward.
fn tool_btn(label: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(label).min_size(egui::vec2(0.0, 26.0))
}

/// Accented action button (Split) — subtle tinted fill so it reads as primary.
fn action_btn(label: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(label)
        .fill(ACTION_BTN_FILL)
        .stroke(Stroke::new(1.0_f32, ACTION_BTN_STROKE))
        .min_size(egui::vec2(0.0, 26.0))
}

/// Playhead-frame export button — consistent dark style matching the toolbar theme.
fn playhead_btn(label: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(label)
        .fill(PLAYHEAD_BTN_FILL)
        .stroke(Stroke::new(1.0_f32, PLAYHEAD_BTN_STROKE))
        .min_size(egui::vec2(0.0, 26.0))
}

impl EditorModule for TimelineModule {
    fn ui(
        &mut self,
        ui: &mut Ui,
        state: &ProjectState,
        thumb_cache: &mut ThumbnailCache,
        cmd: &mut Vec<EditorCommand>,
    ) {
        // Auto-clear save status after 3 seconds (pure UI memory, no state mutation)
        if state.save_status.is_some() {
            let t = ui.input(|i| i.time);
            ui.memory_mut(|mem| {
                let key = egui::Id::new("save_status_time");
                let start = mem.data.get_temp_mut_or_insert_with(key, || t);
                if t - *start > 3.0 {
                    cmd.push(EditorCommand::ClearSaveStatus);
                    mem.data.remove::<f64>(key);
                }
            });
            ui.ctx().request_repaint();
        } else {
            ui.memory_mut(|mem| mem.data.remove::<f64>(egui::Id::new("save_status_time")));
        }

        // ── Keyboard shortcuts (only when no popup is open) ───────────────────
        if self.transition_popup.is_none() {
            if ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
            {
                if let Some(id) = state.selected_timeline_clip {
                    cmd.push(EditorCommand::PushUndoSnapshot);
                    cmd.push(EditorCommand::DeleteTimelineClip(id));
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Space)) {
                if state.is_playing {
                    cmd.push(EditorCommand::Pause);
                } else {
                    cmd.push(EditorCommand::Play);
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                cmd.push(EditorCommand::Pause);
                cmd.push(EditorCommand::SetPlayhead(
                    (state.current_time - 1.0 / 30.0).max(0.0),
                ));
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                let total = state.total_duration();
                cmd.push(EditorCommand::Pause);
                cmd.push(EditorCommand::SetPlayhead(
                    (state.current_time + 1.0 / 30.0).min(total.max(0.0)),
                ));
            }
            // S — split clip at playhead
            if ui.input(|i| i.key_pressed(egui::Key::S)) {
                cmd.push(EditorCommand::PushUndoSnapshot);
                cmd.push(EditorCommand::SplitClipAt(state.current_time));
            }
            // Ctrl+Z — Undo
            if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Z)) {
                cmd.push(EditorCommand::Undo);
            }
            // Ctrl+Y or Ctrl+Shift+Z — Redo
            if ui.input(|i| {
                i.modifiers.ctrl
                    && (i.key_pressed(egui::Key::Y)
                        || (i.modifiers.shift && i.key_pressed(egui::Key::Z)))
            }) {
                cmd.push(EditorCommand::Redo);
            }
        }

        ui.vertical(|ui| {
            // ── Toolbar ──────────────────────────────────────────────────────
            egui::Frame::new()
                .fill(DARK_BG_2)
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {

                        // ── Playback controls ─────────────────────────────────
                        ui.group(|ui| {
                            if ui.add(tool_btn(if state.is_playing { "⏸" } else { "▶" })).clicked() {
                                if state.is_playing { cmd.push(EditorCommand::Pause); }
                                else               { cmd.push(EditorCommand::Play);  }
                            }
                            if ui.add(tool_btn("⏹")).clicked() {
                                cmd.push(EditorCommand::Stop);
                            }
                        });

                        // ── Clip ops ──────────────────────────────────────────
                        ui.group(|ui| {
                            if ui.add_enabled(
                                state.selected_timeline_clip.is_some(),
                                tool_btn("🗑"),
                            ).clicked() {
                                if let Some(id) = state.selected_timeline_clip {
                                    cmd.push(EditorCommand::PushUndoSnapshot);
                                    cmd.push(EditorCommand::DeleteTimelineClip(id));
                                }
                            }
                        });

                        // ── Frame extraction — always visible, enabled only when
                        //    a clip is selected and resolvable in the library. ──
                        ui.group(|ui| {
                            let extract_enabled = state.selected_timeline_clip.is_some()
                                && clip_query::selected_clip_library_entry(state).is_some();

                            if ui.add_enabled(extract_enabled, tool_btn("⏮"))
                                .on_hover_text("Extract first frame of selected clip as PNG")
                                .on_disabled_hover_text("Select a timeline clip first")
                                .clicked()
                            {
                                if let Some(tc) = clip_query::selected_timeline_clip(state) {
                                    if let Some(lib) = clip_query::library_entry_for(state, tc) {
                                        cmd.push(EditorCommand::RequestSaveFramePicker {
                                            path: lib.path.clone(),
                                            timestamp: tc.source_offset,
                                        });
                                    }
                                }
                            }

                            if ui.add_enabled(extract_enabled, playhead_btn("📌"))
                                .on_hover_text("Export the exact frame under the playhead as PNG")
                                .on_disabled_hover_text("Select a timeline clip first")
                                .clicked()
                            {
                                if let Some((ts, lib)) = clip_query::playhead_source_timestamp(state) {
                                    cmd.push(EditorCommand::RequestSaveFramePicker {
                                        path: lib.path.clone(),
                                        timestamp: ts,
                                    });
                                }
                            }

                            if ui.add_enabled(extract_enabled, tool_btn("⏭"))
                                .on_hover_text("Extract last frame of selected clip as PNG")
                                .on_disabled_hover_text("Select a timeline clip first")
                                .clicked()
                            {
                                if let Some(tc) = clip_query::selected_timeline_clip(state) {
                                    if let Some(lib) = clip_query::library_entry_for(state, tc) {
                                        let ts = (tc.source_offset + tc.duration - 1.0 / 30.0).max(0.0);
                                        cmd.push(EditorCommand::RequestSaveFramePicker {
                                            path: lib.path.clone(),
                                            timestamp: ts,
                                        });
                                    }
                                }
                            }
                        });

                        // ── Extract Audio ─────────────────────────────────────
                        // Enabled when a video clip is selected and hasn't been
                        // extracted yet. Mutes the video clip's audio and drops
                        // a linked audio clip on the A track below it.
                        ui.group(|ui| {
                            let extract_enabled = clip_query::selected_timeline_clip(state)
                                .map(|tc| {
                                    !tc.audio_muted
                                        && clip_query::library_entry_for(state, tc)
                                            .map(|l| l.clip_type == velocut_core::state::ClipType::Video)
                                            .unwrap_or(false)
                                })
                                .unwrap_or(false);

                            if ui.add_enabled(extract_enabled, tool_btn("♪"))
                                .on_hover_text("Extract audio to track below  [splits video/audio]")
                                .on_disabled_hover_text("Select a video clip that hasn't been extracted yet")
                                .clicked()
                            {
                                if let Some(id) = state.selected_timeline_clip {
                                    cmd.push(EditorCommand::PushUndoSnapshot);
                                    cmd.push(EditorCommand::ExtractAudioTrack(id));
                                }
                            }
                        });
                        ui.group(|ui| {
                            let can_undo = state.undo_len > 0;
                            let can_redo = state.redo_len > 0;

                            if ui.add_enabled(can_undo, tool_btn("↩"))
                                .on_hover_text("Undo  [Ctrl+Z]")
                                .on_disabled_hover_text("Nothing to undo")
                                .clicked()
                            {
                                cmd.push(EditorCommand::Undo);
                            }
                            if ui.add_enabled(can_redo, tool_btn("↪"))
                                .on_hover_text("Redo  [Ctrl+Y]")
                                .on_disabled_hover_text("Nothing to redo")
                                .clicked()
                            {
                                cmd.push(EditorCommand::Redo);
                            }
                        });

                        // ── Split — accented, enabled when playhead is over a
                        //    splittable clip with > 2 frames on each side. ─────
                        {
                            let min_dur = 2.0 / 30.0;
                            let can_split = state.timeline.iter().any(|c| {
                                state.current_time > c.start_time + min_dur
                                    && state.current_time < c.start_time + c.duration - min_dur
                            });
                            ui.group(|ui| {
                                if ui.add_enabled(can_split, action_btn("✂"))
                                    .on_hover_text("Split clip at playhead  [S]")
                                    .clicked()
                                {
                                    cmd.push(EditorCommand::PushUndoSnapshot);
                                    cmd.push(EditorCommand::SplitClipAt(state.current_time));
                                }
                            });
                        }

                        // ── Hotkey reference ──────────────────────────────────
                        ui.group(|ui| {
                            let btn = egui::Button::new(
                                    egui::RichText::new("?")
                                        .size(13.0)
                                        .color(if self.hotkeys_open {
                                            ACCENT
                                        } else {
                                            egui::Color32::from_gray(175)
                                        }),
                                )
                                .fill(if self.hotkeys_open {
                                    egui::Color32::from_rgba_unmultiplied(80, 50, 10, 60)
                                } else {
                                    egui::Color32::TRANSPARENT
                                })
                                .min_size(egui::vec2(0.0, 26.0));
                            if ui.add(btn)
                                .on_hover_text("Keyboard shortcuts reference")
                                .clicked()
                            {
                                self.hotkeys_open = !self.hotkeys_open;
                                if self.hotkeys_open {
                                    self.hotkeys_just_opened = true;
                                }
                            }
                        });

                        // ── Right side: zoom + status ─────────────────────────
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(tool_btn("🔍+")).clicked() {
                                cmd.push(EditorCommand::SetTimelineZoom((state.timeline_zoom * 1.25).min(500.0)));
                            }
                            if ui.add(tool_btn("🔍-")).clicked() {
                                cmd.push(EditorCommand::SetTimelineZoom((state.timeline_zoom * 0.8).max(10.0)));
                            }
                            ui.label(format!("Zoom: {:.0}px/s", state.timeline_zoom));
                            ui.separator();
                            if let Some(msg) = &state.save_status {
                                ui.label(
                                    egui::RichText::new(msg).size(10.0)
                                        .color(egui::Color32::from_rgb(100, 220, 100))
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new("Space=Play  Del=Remove  ⬅➡=Frame  S=Split  Ctrl+Z=Undo")
                                        .size(9.0).color(egui::Color32::from_gray(80))
                                );
                            }
                        });
                    });
                });

            // ── Hotkey reference popup ────────────────────────────────────────
            // Floats above the timeline panel, anchored near the bottom-left of
            // the toolbar. Closed by clicking ? again or clicking outside.
            if self.hotkeys_open {
                let anchor    = ui.next_widget_position();
                let popup_w   = 360.0_f32;
                let popup_h   = 420.0_f32;
                let popup_pos = egui::pos2(anchor.x + 6.0, anchor.y - popup_h - 40.0);

                let area_resp = egui::Area::new(egui::Id::new("hotkeys_popup"))
                    .fixed_pos(popup_pos)
                    .order(egui::Order::Tooltip)
                    .interactable(true)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::new()
                            .fill(egui::Color32::from_rgb(18, 18, 26))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgba_unmultiplied(255, 160, 50, 90),
                            ))
                            .corner_radius(egui::CornerRadius::same(8))
                            .inner_margin(egui::Margin::same(14))
                            .shadow(egui::Shadow {
                                offset: [0, 6],
                                blur: 18,
                                spread: 0,
                                color: egui::Color32::from_black_alpha(150),
                            })
                            .show(ui, |ui| {
                                ui.set_min_width(popup_w - 28.0);
                                ui.set_max_width(popup_w - 28.0);

                                // Title row
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("⌨  Keyboard Shortcuts")
                                        .size(12.5).strong().color(ACCENT));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button(
                                                egui::RichText::new("🗙")
                                                    .size(10.0)
                                                    .color(egui::Color32::from_gray(130)),
                                            ).clicked() {
                                                self.hotkeys_open = false;
                                            }
                                        },
                                    );
                                });
                                ui.add_space(4.0);
                                ui.separator();
                                ui.add_space(4.0);

                                hotkey_section(ui, "Playback", &[
                                    ("Space",            "Play / Pause"),
                                    ("← →",             "Step one frame"),
                                    ("⏹  Stop button",  "Stop & return to start"),
                                ]);
                                hotkey_section(ui, "Timeline", &[
                                    ("S",                "Split clip at playhead"),
                                    ("Del / Backspace",  "Remove selected clip"),
                                    ("Ctrl + Z",         "Undo"),
                                    ("Ctrl + Y",         "Redo"),
                                    ("Ctrl + Shift + Z", "Redo (alternate)"),
                                ]);
                                hotkey_section(ui, "Media Library", &[
                                    ("Del / Backspace",  "Remove selected clip(s)"),
                                    ("Ctrl + A",         "Select all"),
                                    ("Ctrl + Click",     "Toggle clip in selection"),
                                    ("Shift + Click",    "Range select"),
                                    ("Escape",           "Clear selection"),
                                ]);
                                hotkey_section(ui, "Timeline Clips", &[
                                    ("Click",            "Select clip"),
                                    ("Drag body",        "Move clip"),
                                    ("Drag left edge",   "Trim clip start"),
                                    ("Drag right edge",  "Trim clip end"),
                                    ("Right-click",      "Clip context menu"),
                                    ("🔊 badge",         "Adjust clip volume"),
                                    ("✂ badge",          "Set transition type"),
                                ]);
                                hotkey_section(ui, "Zoom", &[
                                    ("🔍+  /  🔍−",     "Zoom timeline in / out"),
                                ]);
                            });
                    });

                // Click outside → close (same guard as transition_popup / vol_popup)
                if !self.hotkeys_just_opened
                    && ui.input(|i| {
                        i.pointer.any_click()
                            && i.pointer.interact_pos()
                                .map(|p| !area_resp.response.rect.contains(p))
                                .unwrap_or(false)
                    }) {
                    self.hotkeys_open = false;
                }
                self.hotkeys_just_opened = false;
            }

            ui.separator();

            // ── Adaptive track sizing ─────────────────────────────────────────
            // The panel height is owned by app.rs (timeline_height_frac) and
            // driven with exact_height every frame, so available_height() here is
            // always a real, stable value — immune to the minimize/restore shrink
            // bug. Track heights scale between [28, 54] px to fill the space as
            // the user resizes the panel via the drag handle at the top.
            let header_height = 28.0_f32;
            let label_col     = 48.0_f32;  // fixed track-label column width
            let track_gap     = 4.0_f32;
            let num_tracks    = 4_usize;
            let track_height  = {
                let avail = ui.available_height();
                let natural = (avail - header_height) / num_tracks as f32 - track_gap;
                natural.clamp(28.0, 54.0)
            };

            // Floor for the ScrollArea: never measure smaller than all 4 tracks at
            // minimum height. auto_shrink(false) prevents egui from collapsing the
            // outer scroll frame to content size when the timeline is empty.
            let min_content_h = header_height + (28.0 + track_gap) * num_tracks as f32;

            egui::ScrollArea::both()
                .id_salt("timeline_scroll")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .auto_shrink([false, false])
                .min_scrolled_height(min_content_h)
                .show(ui, |ui: &mut egui::Ui| {

                    let max_time = state.total_duration().max(60.0);
                    let total_w  = (max_time as f32 * state.timeline_zoom) + 300.0;
                    let total_h  = header_height + (track_height + track_gap) * num_tracks as f32;

                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(total_w, total_h), Sense::click());
                    // `.clone()` gives an owned Painter (egui Painter is Arc-backed)
                    // so ui is free for mutable calls like ui.put() later in the loop.
                    let painter = ui.painter().clone();
                    // All time→x conversions use this as x=0, offsetting past the label column.
                    let time_origin_x = rect.min.x + label_col;

                    // Track lanes (start after label column)
                    let viewport_w = ui.clip_rect().width();
                    let fill_w = rect.width().max(viewport_w);
                    painter.rect_filled(Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height())), 0.0, DARK_BG_0);
                    let label_painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("track_labels")));
                    let label_col_x  = ui.clip_rect().min.x;
                    for t in 0..num_tracks {
                        let y    = rect.min.y + header_height + t as f32 * (track_height + track_gap);
                        // Lane background starts at time_origin_x
                        let lane = Rect::from_min_size(Pos2::new(time_origin_x, y),
                            egui::vec2(fill_w, track_height));
                        painter.rect_filled(lane, 0.0,
                            if t % 2 == 0 { Color32::from_rgba_unmultiplied(255, 255, 255, 3) }
                            else { Color32::TRANSPARENT });
                        // Label column — pinned to visible left, always on top
                        let label_rect = Rect::from_min_size(Pos2::new(label_col_x, y), egui::vec2(label_col, track_height));
                        label_painter.rect_filled(label_rect, 0.0, DARK_BG_2);
                        label_painter.rect_stroke(label_rect, 0.0, Stroke::new(1.0_f32, DARK_BORDER), egui::StrokeKind::Inside);
                        let label = match t { 0 => "V1", 1 => "A1", 2 => "V2", _ => "A2" };
                        label_painter.text(Pos2::new(label_col_x + label_col * 0.5, y + track_height * 0.5),
                            Align2::CENTER_CENTER, label, FontId::monospace(9.0),
                            Color32::from_rgba_unmultiplied(120, 120, 138, 200));
                    }

                    // Ruler
                    painter.rect_filled(
                        Rect::from_min_size(Pos2::new(time_origin_x, rect.min.y), egui::vec2(fill_w, header_height)),
                        0.0, Color32::from_rgb(16, 16, 20));
                    // Label column header
                    label_painter.rect_filled(
                        Rect::from_min_size(Pos2::new(label_col_x, rect.min.y), egui::vec2(label_col, header_height)),
                        0.0, Color32::from_rgb(12, 12, 16));
                    label_painter.rect_stroke(
                        Rect::from_min_size(Pos2::new(label_col_x, rect.min.y), egui::vec2(label_col, header_height)),
                        0.0, Stroke::new(1.0_f32, DARK_BORDER), egui::StrokeKind::Inside);
                    let step = ruler_step(state.timeline_zoom);
                    let mut s = 0.0f64;
                    while s <= max_time + step {
                        let x        = time_origin_x + (s as f32 * state.timeline_zoom);
                        let is_major = (s % (step * 5.0)).abs() < step * 0.1;
                        let tick_h   = if is_major { header_height } else { header_height * 0.4 };
                        painter.line_segment(
                            [Pos2::new(x, rect.min.y + header_height - tick_h),
                             Pos2::new(x, rect.min.y + header_height)],
                            Stroke::new(1.0_f32, Color32::from_gray(60)));
                        if is_major {
                            painter.text(Pos2::new(x + 3.0, rect.min.y + 4.0),
                                Align2::LEFT_TOP, format_time(s), FontId::monospace(10.0),
                                Color32::from_gray(140));
                        }
                        s += step;
                    }
                    let snap_secs = 8.0_f64 / state.timeline_zoom as f64;
                    let video_clip_ends: Vec<f64> = state.timeline.iter()
                        .filter(|c| c.track_row % 2 == 0)
                        .map(|c| c.start_time + c.duration - (1.0 / 30.0))
                        .collect();
                    let snap_to_video_end = |t: f64| -> f64 {
                        video_clip_ends.iter()
                            .copied()
                            .find(|&e| (t - e).abs() < snap_secs)
                            .unwrap_or(t)
                    };
                    // Ruler click/drag → seek
                    let ruler_rect = Rect::from_min_size(Pos2::new(time_origin_x, rect.min.y), egui::vec2(fill_w, header_height));
                    let ruler_resp = ui.interact(ruler_rect, Id::new("timeline_ruler"), Sense::click_and_drag());
                    if ruler_resp.clicked() || ruler_resp.dragged() {
                        if let Some(ptr) = ruler_resp.interact_pointer_pos() {
                            let t         = ((ptr.x - time_origin_x) / state.timeline_zoom).max(0.0) as f64;
                            let t_clamped = t.min(state.total_duration().max(0.0));
                            if ruler_resp.drag_started() || ruler_resp.clicked() {
                                let snapped = snap_to_video_end(t_clamped);
                                cmd.push(EditorCommand::Pause);
                                cmd.push(EditorCommand::SetPlayhead(snapped));
                                self.last_scrub_emitted_time = snapped;
                            } else if (t_clamped - self.last_scrub_emitted_time).abs() >= 1.0 / 30.0 {
                                let snapped = snap_to_video_end(t_clamped);
                                cmd.push(EditorCommand::SetPlayhead(snapped));
                                self.last_scrub_emitted_time = snapped;
                            }
                        }
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    } else if ruler_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }

                    // DnD drop zone
                    let payload: Option<Uuid> = ui.memory(|m| m.data.get_temp(Id::new("DND_PAYLOAD")));
                    let content_rect = Rect::from_min_max(
                        Pos2::new(time_origin_x, rect.min.y + header_height), rect.max);

                    if payload.is_some() && !ui.input(|i| i.pointer.any_down()) {
                        ui.memory_mut(|mem| mem.data.remove::<Uuid>(Id::new("DND_PAYLOAD")));
                    }

                    if let Some(clip_id) = payload {
                        // Resolve clip type for track enforcement before any hover logic.
                        let drag_clip_type = state.library.iter()
                            .find(|l| l.id == clip_id)
                            .map(|l| l.clip_type)
                            .unwrap_or(ClipType::Video);

                        if let Some(hover) = ui.input(|i| i.pointer.hover_pos()) {
                            if content_rect.contains(hover) {
                                let raw_t = ((hover.x - time_origin_x) / state.timeline_zoom).max(0.0) as f64;

                                // Raw row from hover y position.
                                let raw_row = {
                                    let rel_y = hover.y - (rect.min.y + header_height);
                                    ((rel_y / (track_height + track_gap)) as usize).min(num_tracks - 1)
                                };

                                // ── Track enforcement ──────────────────────────
                                // Video → even rows (V1=0, V2=2); Audio → odd rows (A1=1, A2=3).
                                let enforced_row = match drag_clip_type {
                                    ClipType::Video => {
                                        let r = if raw_row % 2 == 0 { raw_row } else { raw_row.saturating_sub(1) };
                                        r.min(2)
                                    }
                                    ClipType::Audio => {
                                        let r = if raw_row % 2 == 1 { raw_row } else { raw_row + 1 };
                                        r.min(3)
                                    }
                                };

                                // A drop near another clip on the target row butts up
                                // against it instead of leaving a sliver of a gap: the
                                // head snaps to a neighbour's end and the tail to a
                                // neighbour's start, exactly like dragging a clip that is
                                // already on the timeline. Only the row's single furthest
                                // end used to be a target, so dropping before an existing
                                // clip (or into a gap between two) landed wherever the
                                // pointer was and looked adjacent without being adjacent —
                                // which is also what stops a transition there from having
                                // a zone to play in.
                                let drop_lib = state.library.iter().find(|l| l.id == clip_id);
                                let drop_duration = drop_lib.map(|l| l.duration).unwrap_or(0.0);
                                let drop_is_video = drop_lib
                                    .map(|l| l.clip_type == ClipType::Video)
                                    .unwrap_or(false);
                                let mut neighbors: Vec<SnapEdge> = state
                                    .timeline
                                    .iter()
                                    .filter(|c| c.track_row == enforced_row)
                                    .map(|c| (c.start_time, c.start_time + c.duration))
                                    .collect();
                                neighbors.sort_unstable_by(|a, b| {
                                    a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
                                });
                                let mut snapped = raw_t;
                                let row_end = neighbors
                                    .iter()
                                    .map(|(_, end)| *end)
                                    .filter(|end| end.is_finite())
                                    .fold(f64::NEG_INFINITY, f64::max);
                                if drop_is_video && row_end.is_finite() {
                                    // A video row is a sequence: the new clip joins
                                    // the end of it wherever it is released.
                                    snapped = row_end;
                                } else if snapped < 0.5 {
                                    snapped = 0.0;
                                } else {
                                    snapped = snap_clip_start(
                                        snapped,
                                        drop_duration,
                                        &neighbors,
                                        DROP_SNAP_SECS,
                                    );
                                }

                                // Draw snap indicator only within the enforced lane.
                                let lane_y = rect.min.y + header_height
                                    + enforced_row as f32 * (track_height + track_gap);
                                let lane_rect = Rect::from_min_size(
                                    Pos2::new(time_origin_x, lane_y),
                                    egui::vec2(rect.width(), track_height));

                                let line_x   = time_origin_x + snapped as f32 * state.timeline_zoom;
                                let snapping = (snapped - raw_t).abs() > f64::EPSILON;

                                // Highlight the target lane so the user sees enforcement.
                                painter.rect_stroke(
                                    lane_rect,
                                    0.0,
                                    Stroke::new(1.0_f32, ACCENT.linear_multiply(0.5)),
                                    egui::StrokeKind::Inside
                                );
                                painter.line_segment(
                                    [Pos2::new(line_x, lane_rect.min.y),
                                     Pos2::new(line_x, lane_rect.max.y)],
                                    Stroke::new(2.0_f32, if snapping {
                                        Color32::from_rgb(255, 200, 50)
                                    } else { ACCENT }));

                                if ui.input(|i| i.pointer.any_released()) {
                                    cmd.push(EditorCommand::PushUndoSnapshot);
                                    cmd.push(EditorCommand::AddToTimeline {
                                        media_id:  clip_id,
                                        at_time:   snapped,
                                        track_row: enforced_row,
                                    });
                                    ui.memory_mut(|mem| mem.data.remove::<Uuid>(Id::new("DND_PAYLOAD")));
                                }
                            }
                        }
                    }
                    // ── Target-row highlight during cross-track drag ──────────────
                    // Uses self.drag_target set on the PREVIOUS frame (one-frame latency,
                    // imperceptible) so the highlight renders under the clips.
                    if let Some((_, target_row)) = self.drag_target {
                        let hy = rect.min.y + header_height
                            + target_row as f32 * (track_height + track_gap);
                        let hr = Rect::from_min_size(
                            Pos2::new(time_origin_x, hy),
                            egui::vec2(fill_w, track_height),
                        );
                        painter.rect_filled(hr, 0.0,
                            Color32::from_rgba_unmultiplied(100, 160, 255, 22));
                        painter.rect_stroke(hr, 0.0,
                            Stroke::new(1.0_f32, ACCENT.linear_multiply(0.45)),
                            egui::StrokeKind::Inside);
                    }
                    // ── Timeline Clips ─────────────────────────────────────────────
                    let mut to_delete: Option<Uuid> = None;

                    for clip in &state.timeline {
                        let lib        = clip_query::library_entry_for(state, clip);
                        let media_name = lib.map(|l| l.name.as_str()).unwrap_or("Unknown");
                        let clip_type  = lib.map(|l| l.clip_type).unwrap_or(ClipType::Video);
                        let waveform   = lib.map(|l| l.waveform_peaks.as_slice()).unwrap_or(&[]);

                        // A clip whose library entry is Video but which sits on an audio
                        // track row is an extracted-audio clip.  Give it audio rendering so
                        // it looks like an audio clip (green, waveform-only, no thumbnail).
                        let is_extracted_audio_clip = clip_query::is_extracted_audio_clip(clip);
                        let render_type = if is_extracted_audio_clip {
                            ClipType::Audio
                        } else {
                            clip_type
                        };

                        let start_x = time_origin_x + (clip.start_time as f32 * state.timeline_zoom);
                        let width   = (clip.duration as f32 * state.timeline_zoom).max(4.0);
                        let y_off   = header_height + clip.track_row as f32 * (track_height + track_gap);

                        let clip_rect = Rect::from_min_size(
                            Pos2::new(start_x, rect.min.y + y_off),
                            egui::vec2(width, track_height));

                        let is_selected = state.selected_timeline_clip == Some(clip.id);
                        let body_color  = if is_selected { CLIP_SELECTED }
                            else if render_type == ClipType::Audio { CLIP_AUDIO }
                            else { CLIP_VIDEO };

                        painter.rect_filled(clip_rect, 4.0, body_color);

                        // Thumbnail strip on video clips only — extracted audio clips
                        // sit on audio tracks and should show only waveform, not frames.
                        if render_type == ClipType::Video && width > 20.0 {
                            if let Some(media) = lib {
                                if let Some(tex) = thumb_cache.get(&media.id) {
                                    let tex_aspect = tex.size_vec2().x / tex.size_vec2().y.max(1.0);
                                    let tile_w = (track_height * tex_aspect).min(width);
                                    let mut tx_start = clip_rect.min.x;
                                    let uv = egui::Rect::from_min_max(
                                        egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0));
                                    while tx_start < clip_rect.max.x {
                                        let tile_end = (tx_start + tile_w).min(clip_rect.max.x);
                                        let uv_frac = (tile_end - tx_start) / tile_w;
                                        let tile_rect = Rect::from_min_max(
                                            Pos2::new(tx_start, clip_rect.min.y + 3.0),
                                            Pos2::new(tile_end, clip_rect.max.y));
                                        let tile_uv = egui::Rect::from_min_max(
                                            egui::Pos2::ZERO, egui::Pos2::new(uv_frac, uv.max.y));
                                        painter.image(tex.id(), tile_rect, tile_uv,
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 120));
                                        tx_start += tile_w;
                                        if tile_w <= 0.0 { break; }
                                    }
                                }
                            }
                        }

                        // Waveform overlay.
                        // · Video clip with audio extracted (audio_muted=true): hide waveform —
                        //   the audio now lives on the extracted audio clip below.
                        // · Extracted audio clip (is_extracted_audio_clip): always show waveform.
                        // · Regular audio clip: always show waveform.
                        if !waveform.is_empty() && width > 10.0 && !clip.audio_muted {
                            draw_waveform(&painter, clip_rect, &WaveformView {
                                peaks: waveform,
                                clip_type: render_type,
                                clip_volume: clip.volume,
                                global_volume: state.volume,
                                source_offset: clip.source_offset as f32,
                                source_duration: lib.map(|l| l.duration as f32).unwrap_or(0.0),
                                duration: clip.duration as f32,
                                fade_in_secs: clip.fade_in_secs,
                                fade_in_start_secs: clip.fade_in_start_secs,
                                fade_out_secs: clip.fade_out_secs,
                                fade_out_end_secs: clip.fade_out_end_secs,
                            });
                        }

                        // Top stripe
                        let stripe_color = if is_selected { ACCENT }
                            else if render_type == ClipType::Audio { Color32::from_rgb(80, 200, 140) }
                            else { Color32::from_rgb(100, 140, 220) };
                        painter.rect_filled(
                            Rect::from_min_size(clip_rect.min, egui::vec2(clip_rect.width(), 3.0)),
                            egui::CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, stripe_color);

                        // Border
                        painter.rect_stroke(clip_rect, 4,
                            Stroke::new(if is_selected { 1.5_f32 } else { 1.0_f32 },
                                if is_selected { ACCENT } else { DARK_BORDER }),
                            egui::StrokeKind::Outside);

                        // Name label — capped to half the clip width so it never
                        // overflows into the duration badge or the right-hand clip.
                        // Suppressed at small track heights where waveform/thumbnail
                        // is the only visual that fits.
                        if width > 30.0 && track_height > 36.0 {
                            let label_font = FontId::proportional(11.0);
                            let label_text = fit_label(media_name, width * 0.5);
                            let label_pos  = clip_rect.min + Vec2::new(6.0, 8.0);
                            painter.text(label_pos, Align2::LEFT_TOP, label_text,
                                label_font,
                                Color32::from_rgba_unmultiplied(255, 255, 255, 220));
                        }


                        // Duration badge — only at comfortable track heights.
                        if width > 50.0 && track_height > 36.0 {
                            painter.text(clip_rect.right_bottom() - Vec2::new(4.0, 4.0),
                                Align2::RIGHT_BOTTOM, format!("{:.1}s", clip.duration),
                                FontId::monospace(9.0),
                                Color32::from_rgba_unmultiplied(255, 255, 255, 140));
                        }

                        // ── Speaker / volume badge ─────────────────────────────
                        // Paint only here. ui.interact is registered AFTER
                        // clip_interact below so it wins the hit-test.
                        // Suppressed at small track heights where the badge
                        // would overlap the waveform or clip label.
                        let vol_badge_geo: Option<(Rect, Pos2, bool)> = if width > 40.0 && track_height > 40.0 {
                            let badge_center = Pos2::new(
                                clip_rect.center().x - 12.0,
                                clip_rect.max.y - 10.0,
                            );
                            let vol_is_open = self.vol_popup
                                .map(|(id, _)| id == clip.id)
                                .unwrap_or(false);
                            let badge_color = if vol_is_open { ACCENT } else { Color32::from_gray(165) };
                            let badge_rect  = Rect::from_center_size(badge_center, egui::vec2(18.0, 14.0));

                            painter.rect_filled(
                                badge_rect, 4.0,
                                badge_color.linear_multiply(if vol_is_open { 0.35 } else { 0.30 }),
                            );
                            painter.rect_stroke(
                                badge_rect, 4.0,
                                Stroke::new(1.0_f32, badge_color),
                                egui::StrokeKind::Outside,
                            );
                            painter.text(
                                badge_center, Align2::CENTER_CENTER,
                                "🔊", FontId::proportional(9.0), badge_color,
                            );
                            Some((badge_rect, badge_center, vol_is_open))
                        } else {
                            None
                        };
                        // ── Filter / color badge ───────────────────────────────
                        let filter_badge_geo: Option<(Rect, Pos2, bool)> =
                            if width > 60.0 && track_height > 40.0 && render_type == ClipType::Video
                        {
                            let fc = Pos2::new(clip_rect.center().x + 12.0, clip_rect.max.y - 10.0);
                            let fopen   = self.filter_popup.map(|(id,_)| id == clip.id).unwrap_or(false);
                            let factive = clip.has_filter();
                            let fcol = if fopen { ACCENT }
                                else if factive { Color32::from_rgb(120, 210, 130) }
                                else { Color32::from_gray(165) };
                            let fr = Rect::from_center_size(fc, egui::vec2(18.0, 14.0));
                            painter.rect_filled(fr, 4.0, fcol.linear_multiply(if fopen { 0.35 } else { 0.30 }));
                            painter.rect_stroke(fr, 4.0, Stroke::new(1.0_f32, fcol), egui::StrokeKind::Outside);
                            painter.text(fc, Align2::CENTER_CENTER, "🎨", FontId::proportional(9.0), fcol);
                            Some((fr, fc, fopen))
                        } else { None };

                        // ── Trim handles ──────────────────────────────────────
                        // 7px interactive strips at each clip edge. Dragging the
                        // left edge adjusts source_offset + start_time (TrimClipStart);
                        // dragging the right edge adjusts duration (TrimClipEnd).
                        // Interacted before the body so they take priority for hover.
                        let trim_w = 7.0_f32;
                        let left_trim_rect = Rect::from_min_size(
                            clip_rect.min, egui::vec2(trim_w, track_height));
                        let right_trim_rect = Rect::from_min_max(
                            Pos2::new(clip_rect.max.x - trim_w, clip_rect.min.y), clip_rect.max);

                        let left_trim  = ui.interact(left_trim_rect,
                            Id::new(("trim_l", clip.id)), Sense::drag());
                        let right_trim = ui.interact(right_trim_rect,
                            Id::new(("trim_r", clip.id)), Sense::drag());
                        let is_trimming = left_trim.dragged() || right_trim.dragged();

                        if left_trim.hovered() || right_trim.hovered() || is_trimming {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                        }

                        // Push undo snapshot once at the start of each trim drag —
                        // not every frame, so the stack stays clean.
                        if left_trim.drag_started() || right_trim.drag_started() {
                            cmd.push(EditorCommand::PushUndoSnapshot);
                        }

                        if left_trim.dragged() {
                            let delta = left_trim.drag_delta().x as f64 / state.timeline_zoom as f64;
                            // Clamp so source_offset never goes below 0 and duration stays > 2 frames.
                            let new_source_offset = (clip.source_offset + delta).max(0.0);
                            let actual_delta      = new_source_offset - clip.source_offset;
                            let new_duration      = (clip.duration - actual_delta).max(2.0 / 30.0);
                            cmd.push(EditorCommand::TrimClipStart {
                                id: clip.id, new_source_offset, new_duration });
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                        }
                        if right_trim.dragged() {
                            let delta        = right_trim.drag_delta().x as f64 / state.timeline_zoom as f64;
                            // Never let the tail run past the end of the source:
                            // the preview would freeze on the last frame and the
                            // encoder would request frames that do not exist.
                            let max_duration = max_clip_duration(
                                lib.map(|l| l.duration).unwrap_or(0.0),
                                clip.source_offset,
                            );
                            let new_duration = (clip.duration + delta)
                                .min(max_duration)
                                .max(2.0 / 30.0);
                            cmd.push(EditorCommand::TrimClipEnd { id: clip.id, new_duration });
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                        }

                        // Paint trim handle affordance — subtle bright edges on hover/drag
                        let show_handles = left_trim.hovered() || right_trim.hovered() || is_trimming;
                        if show_handles || is_selected {
                            let handle_col = Color32::from_rgba_unmultiplied(255, 255, 255,
                                if is_trimming { 180 } else { 80 });
                            painter.rect_filled(left_trim_rect.shrink2(egui::vec2(2.0, 0.0)),
                                egui::CornerRadius { nw: 4, ne: 0, sw: 4, se: 0 }, handle_col);
                            painter.rect_filled(right_trim_rect.shrink2(egui::vec2(2.0, 0.0)),
                                egui::CornerRadius { nw: 0, ne: 4, sw: 0, se: 4 }, handle_col);
                        }

                        // ── Click / drag (body) ────────────────────────────────
                        // Click/drag interact: skipped while trimming so edges don't
                        // accidentally move the whole clip.
                        let clip_interact = ui.interact(clip_rect, Id::new(clip.id), Sense::click_and_drag());
                        if !is_trimming {
                            if clip_interact.clicked() {
                                cmd.push(EditorCommand::SelectTimelineClip(Some(clip.id)));
                                cmd.push(EditorCommand::SelectLibraryClip(None));
                                // Close transition popup when clicking a clip
                                self.transition_popup = None;
                            }
                            if clip_interact.drag_started() {
                                // Push undo snapshot once at start of move drag.
                                cmd.push(EditorCommand::PushUndoSnapshot);
                                cmd.push(EditorCommand::SelectTimelineClip(Some(clip.id)));
                                cmd.push(EditorCommand::SelectLibraryClip(None));
                                self.transition_popup = None;
                                // Remember where this row began: the settle on release
                                // re-packs it from that origin, so dragging the first
                                // clip away cannot leave a hole at the front.
                                let row_origin = state
                                    .timeline
                                    .iter()
                                    .filter(|c| c.track_row == clip.track_row)
                                    .map(|c| c.start_time)
                                    .fold(f64::INFINITY, f64::min);
                                self.drag_origin = Some((clip.id, clip.track_row, row_origin));
                            }
                            if clip_interact.dragged() {
                                let delta_t = clip_interact.drag_delta().x as f64 / state.timeline_zoom as f64;
                                let snap_px = 8.0_f64 / state.timeline_zoom as f64;
                                let clip_id = clip.id;

                                // Compute target row from the pointer's current Y position so the
                                // clip follows the cursor across tracks, not just horizontally.
                                let target_row = clip_interact.interact_pointer_pos()
                                    .map(|ptr| {
                                        let rel_y = (ptr.y - (rect.min.y + header_height)).max(0.0);
                                        let raw_row = ((rel_y / (track_height + track_gap)) as usize)
                                            .min(num_tracks - 1);
                                        // Enforce track-type constraints:
                                        //   Video (incl. clips on V-rows) → even rows (V1=0, V2=2)
                                        //   Audio (incl. extracted-audio)  → odd  rows (A1=1, A2=3)
                                        match render_type {
                                            ClipType::Video => {
                                                let r = if raw_row.is_multiple_of(2) { raw_row }
                                                        else { raw_row.saturating_sub(1) };
                                                r.min(2)
                                            }
                                            ClipType::Audio => {
                                                let r = if raw_row % 2 == 1 { raw_row }
                                                        else { (raw_row + 1).min(3) };
                                                r.min(3)
                                            }
                                        }
                                    })
                                    .unwrap_or(clip.track_row);

                                // Store for the lane highlight painted on the NEXT frame.
                                self.drag_target = Some((clip_id, target_row));

                                // Snap against neighbors in the TARGET row so edge-snapping
                                // works correctly when moving between tracks. Ordered by
                                // position, not document order — snapshot order was the
                                // previous lookup order, which made gap-opening depend on
                                // which clip was dragged onto the timeline first.
                                let mut neighbors: Vec<SnapEdge> = state
                                    .timeline
                                    .iter()
                                    .filter(|c| c.id != clip_id && c.track_row == target_row)
                                    .map(|c| (c.start_time, c.start_time + c.duration))
                                    .collect();
                                // The playhead is a snap target too — it is how you line a
                                // clip up with something you just marked.
                                neighbors.push((state.current_time, f64::NAN));
                                neighbors.sort_unstable_by(|a, b| {
                                    a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
                                });
                                let mut new_start = (clip.start_time + delta_t).max(0.0);
                            if new_start < snap_px {
                                new_start = 0.0;
                            } else {
                                new_start = snap_clip_start(
                                    new_start,
                                    clip.duration,
                                    &neighbors,
                                    snap_px,
                                );
                            }
                            cmd.push(EditorCommand::MoveTimelineClip { id: clip_id, new_start, new_row: target_row });
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                        } else {
                            // Clear drag target when this clip is no longer being dragged.
                            if self.drag_target.map(|(id, _)| id) == Some(clip.id) {
                                self.drag_target = None;
                            }
                            // Released: re-pack the row so the sequence keeps no
                            // gaps. This is what makes a drop an insertion — the
                            // clip it landed in front of is bumped along.
                            if clip_interact.drag_stopped() {
                                if let Some((id, from_row, anchor)) = self.drag_origin.take() {
                                    cmd.push(EditorCommand::SettleSequence {
                                        id,
                                        from_row,
                                        anchor,
                                    });
                                }
                            }
                            if clip_interact.hovered() && !left_trim.hovered() && !right_trim.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                            }
                        }
                        }

                        // Right-click context menu
                        clip_interact.context_menu(|ui: &mut egui::Ui| {
                            ui.set_min_width(160.0);
                            let clip_id = clip.id;
                            if ui.button("🗑  Remove from timeline").clicked() {
                                to_delete = Some(clip_id);
                                ui.close();
                            }
                            ui.separator();
                            ui.label(RichText::new(media_name).size(10.0)
                                .color(egui::Color32::from_gray(120)));
                            ui.label(RichText::new(format!("Duration: {:.2}s", clip.duration))
                                .size(10.0).color(egui::Color32::from_gray(100)));
                        });

                        // ── Filter badge interact ──────────────────────────────
                        if let Some((fr, _, fopen)) = filter_badge_geo {
                            let clip_id = clip.id;
                            let cur_filter = clip.filter.clone();
                            let fr_resp = ui.interact(fr, Id::new(("filter_badge", clip_id)), Sense::click());
                            let fr_resp = fr_resp.on_hover_ui(|ui| {
                                let lbl = if !clip.has_filter() {
                                    "No filter — click to add".to_string()
                                } else {
                                    format!("Filter: {}  (click to edit)", cur_filter.kind.label())
                                };
                                ui.label(RichText::new(lbl).size(11.0));
                            });
                            if fr_resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
                            if fr_resp.clicked() {
                                if fopen {
                                    self.filter_popup = None;
                                } else {
                                    cmd.push(EditorCommand::PushUndoSnapshot);
                                    self.filter_popup             = Some((clip_id, fr.center_bottom()));
                                    self.filter_popup_just_opened = true;
                                }
                            }
                        }

                        // ── Vol badge interact (registered after clip_interact so it wins) ──
                        if let Some((badge_rect, badge_center, vol_is_open)) = vol_badge_geo {
                            let clip_vol  = clip.volume;
                            let clip_id   = clip.id;
                            let badge_resp = ui.interact(
                                badge_rect,
                                Id::new(("vol_badge", clip_id)),
                                Sense::click(),
                            );
                            let badge_resp = badge_resp.on_hover_ui(|ui| {
                                let db = if clip_vol <= 0.0001 { -60.0_f32 }
                                    else { 20.0 * clip_vol.log10() };
                                let label = if db <= -59.0 {
                                    "Volume: -∞ dB  (click to adjust)".to_string()
                                } else {
                                    format!("Volume: {:+.1} dB  (click to adjust)", db)
                                };
                                ui.label(RichText::new(label).size(11.0));
                            });
                            if badge_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if badge_resp.clicked() {
                                if vol_is_open {
                                    self.vol_popup = None;
                                } else {
                                    cmd.push(EditorCommand::PushUndoSnapshot);
                                    self.vol_popup             = Some((clip_id, badge_center));
                                    self.vol_popup_just_opened = true;
                                }
                            }
                        }
                    }

                    // ── Transition badges ──────────────────────────────────────────
                    // For each track, find adjacent touching clip pairs and render a
                    // small clickable badge at the join point.
                    for track_row in 0..num_tracks {
                        let mut track_clips: Vec<_> = state.timeline.iter()
                            .filter(|c| c.track_row == track_row)
                            .collect();
                        track_clips.sort_unstable_by(|a, b| a.start_time.total_cmp(&b.start_time));

                        for i in 0..track_clips.len().saturating_sub(1) {
                            let clip_a = track_clips[i];
                            let clip_b = track_clips[i + 1];
                            let gap = clip_b.start_time - (clip_a.start_time + clip_a.duration);
                            if gap.abs() > 0.25 { continue; } // only touching clips
                            if track_row % 2 == 1 { continue; } // audio rows — no video transitions

                            let join_x = time_origin_x
                                + ((clip_a.start_time + clip_a.duration) as f32 * state.timeline_zoom);
                            let y_off = header_height + track_row as f32 * (track_height + track_gap);
                            let badge_center = Pos2::new(
                                join_x,
                                rect.min.y + y_off + track_height * 0.5,
                            );

                            let current_kind = state.transitions.iter()
                                .find(|t| t.after_clip_id == clip_a.id)
                                .map(|t| &t.kind);

                            // Any non-Cut transition counts as "has transition"
                            // — checked against the registry so new transitions
                            // are automatically included without touching this code.
                            let has_transition = matches!(current_kind, Some(k) if k.kind != velocut_core::transitions::TransitionKind::Cut);
                            let is_open = self.transition_popup.map(|(id, _)| id == clip_a.id).unwrap_or(false);

                            let badge_color = if is_open {
                                ACCENT
                            } else if has_transition {
                                Color32::from_rgb(120, 180, 255)
                            } else {
                                Color32::from_gray(165)
                            };

                            // Badge: small pill straddling the join line
                            let badge_rect = Rect::from_center_size(
                                badge_center,
                                egui::vec2(18.0, 18.0),
                            );
                            painter.rect_filled(
                                badge_rect,
                                5.0,
                                if is_open {
                                    badge_color.linear_multiply(0.35)
                                } else {
                                    badge_color.linear_multiply(0.30)  // was 0.18 — more fill
                                },
                            );
                            painter.rect_stroke(
                                badge_rect,
                                5.0,
                                Stroke::new(1.0_f32, badge_color),
                                egui::StrokeKind::Outside,
                            );
                            // Icon: comes from the active transition's impl, or ✂ for Cut.
                            let icon = current_kind
                                .and_then(|k| {
                                    let reg = velocut_core::transitions::registry();
                                    reg.get(&k.kind).map(|t| t.icon())
                                })
                                .unwrap_or("✂");
                            painter.text(
                                badge_center,
                                Align2::CENTER_CENTER,
                                icon,
                                FontId::proportional(10.0),
                                badge_color,
                            );

                            // Hit area and interaction
                            let badge_sense = ui.interact(
                                badge_rect,
                                Id::new(("transition_badge", clip_a.id)),
                                Sense::click(),
                            );
                            let badge_sense = badge_sense.on_hover_ui(|ui: &mut egui::Ui| {
                                let tip = match current_kind {
                                    Some(k) if k.kind != velocut_core::transitions::TransitionKind::Cut => {
                                        let reg = velocut_core::transitions::registry();
                                        let label = reg.get(&k.kind).map(|t| t.label()).unwrap_or("Transition");
                                        format!("{}  {:.2}s — click to edit", label, k.duration_secs)
                                    }
                                    _ => "Cut — click to add transition".to_string(),
                                };
                                ui.label(RichText::new(tip).size(11.0));
                            });
                            if badge_sense.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if badge_sense.clicked() {
                                if is_open {
                                    self.transition_popup = None;
                                } else {
                                    self.transition_popup             = Some((clip_a.id, badge_center));
                                    self.transition_popup_just_opened = true;
                                }
                            }
                        }
                    }

                    if let Some(del_id) = to_delete {
                        cmd.push(EditorCommand::PushUndoSnapshot);
                        cmd.push(EditorCommand::DeleteTimelineClip(del_id));
                    }

                    // Playhead
                    let total_duration = state.total_duration();
                    let clamped_time = if total_duration > 0.0 {
                        state.current_time.min(total_duration)
                    } else {
                        state.current_time
                    };
                    let ph_x = time_origin_x + (clamped_time as f32 * state.timeline_zoom);
                    painter.line_segment(
                        [Pos2::new(ph_x + 1.0, rect.min.y), Pos2::new(ph_x + 1.0, rect.max.y)],
                        Stroke::new(1.0_f32, Color32::from_black_alpha(60)));
                    painter.line_segment(
                        [Pos2::new(ph_x, rect.min.y), Pos2::new(ph_x, rect.max.y)],
                        Stroke::new(2.0_f32, ACCENT));
                    painter.add(egui::Shape::convex_polygon(
                        vec![Pos2::new(ph_x - 6.0, rect.min.y),
                             Pos2::new(ph_x + 6.0, rect.min.y),
                             Pos2::new(ph_x, rect.min.y + 12.0)],
                        ACCENT, Stroke::NONE));

                    // ── Floating timecode label — foreground, inside ruler strip ──
                    {
                        let time_str = format_time(clamped_time);
                        let font     = FontId::monospace(10.0);
                        let fg_painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("ph_timecode")));
                        let galley  = fg_painter.layout_no_wrap(time_str, font, ACCENT);
                        let pad     = egui::vec2(5.0, 2.0);
                        let label_w = galley.size().x + pad.x * 2.0;
                        let label_h = galley.size().y + pad.y * 2.0;
                        let label_x = ph_x - label_w * 0.5;
                        let label_y = rect.min.y - label_h - 6.0;
                        let pill    = Rect::from_min_size(Pos2::new(label_x, label_y), egui::vec2(label_w, label_h));
                        fg_painter.rect_filled(pill, egui::CornerRadius::same(3), Color32::from_rgba_unmultiplied(10, 10, 14, 220));
                        fg_painter.rect_stroke(pill, egui::CornerRadius::same(3), Stroke::new(1.0_f32, ACCENT.linear_multiply(0.4)), egui::StrokeKind::Inside);
                        fg_painter.galley(Pos2::new(label_x + pad.x, label_y + pad.y), galley, ACCENT);
                    }

                    // Playhead handle drag
                    let handle_rect = Rect::from_center_size(
                        Pos2::new(ph_x, rect.min.y + 6.0),
                        egui::vec2(16.0, 16.0),
                    );
                    let handle_resp = ui.interact(
                        handle_rect, Id::new("playhead_handle"), Sense::click_and_drag(),
                    );
                    if handle_resp.dragged() {
                        if let Some(ptr) = handle_resp.interact_pointer_pos() {
                            let t         = ((ptr.x - time_origin_x) / state.timeline_zoom).max(0.0) as f64;
                            let t_clamped = t.min(state.total_duration().max(0.0));
                            if handle_resp.drag_started() {
                                let snapped = snap_to_video_end(t_clamped);
                                cmd.push(EditorCommand::Pause);
                                cmd.push(EditorCommand::SetPlayhead(snapped));
                                self.last_scrub_emitted_time = snapped;
                            } else if (t_clamped - self.last_scrub_emitted_time).abs() >= 1.0 / 30.0 {
                                let snapped = snap_to_video_end(t_clamped);
                                cmd.push(EditorCommand::SetPlayhead(snapped));
                                self.last_scrub_emitted_time = snapped;
                            }
                        }
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    } else if handle_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }

                    // Background click = deselect + close popup
                    if response.clicked() {
                        cmd.push(EditorCommand::SelectTimelineClip(None));
                        cmd.push(EditorCommand::SelectLibraryClip(None));
                    }
                });

            // ── Transition popup ───────────────────────────────────────────────
            // Rendered outside the ScrollArea so it floats above everything.
            if let Some((after_clip_id, badge_pos)) = self.transition_popup {
                let current_kind = state.transitions.iter()
                    .find(|t| t.after_clip_id == after_clip_id)
                    .map(|t| t.kind.clone())
                    .unwrap_or(TransitionType::cut());

                // Position the popup below and centered on the badge.
                // Clamp to avoid going off-screen bottom.
                let popup_pos = Pos2::new(badge_pos.x - 90.0, badge_pos.y + 16.0);

                let area_resp = egui::Area::new(Id::new("transition_popup_area"))
                    .fixed_pos(popup_pos)
                    .order(egui::Order::Foreground)
                    .interactable(true)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::new()
                            .fill(DARK_BG_3)
                            .stroke(Stroke::new(1.0_f32, DARK_BORDER))
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::same(10))
                            .shadow(egui::Shadow {
                                offset: [0, 4],
                                blur: 12,
                                spread: 0,
                                color: Color32::from_black_alpha(120),
                            })
                            .show(ui, |ui| {
                                ui.set_min_width(180.0);

                                // Header
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("↔  Transition")
                                            .size(12.0)
                                            .strong()
                                            .color(ACCENT),
                                    );
                                });
                                ui.add_space(6.0);
                                ui.separator();
                                ui.add_space(6.0);

                                // Type selector buttons — driven entirely by the registry.
                                // Adding a new transition requires no changes here.
                                // Grid wraps after every 5 buttons so the popup doesn't
                                // grow horizontally without bound as transitions are added.
                                const COLS: usize = 5;
                                egui::Grid::new("transition_grid")
                                    .num_columns(COLS)
                                    .spacing([4.0, 4.0])
                                    .show(ui, |ui| {
                                        // Cut is always the first option (col 0),
                                        // hardcoded as "remove transition".
                                        let cut_selected = current_kind.kind == velocut_core::transitions::TransitionKind::Cut;
                                        let cut_btn = egui::Button::new(
                                            RichText::new("✂  Cut")
                                                .size(11.0)
                                                .color(if cut_selected { Color32::BLACK } else { DARK_TEXT_DIM }),
                                        )
                                        .fill(if cut_selected { ACCENT } else { DARK_BG_2 })
                                        .stroke(Stroke::new(1.0_f32, if cut_selected { ACCENT } else { DARK_BORDER }))
                                        .min_size(egui::vec2(80.0, 26.0));
                                        if ui.add(cut_btn).clicked() {
                                            cmd.push(EditorCommand::RemoveTransition(after_clip_id));
                                        }

                                        // One button per registered transition — no hardcoding.
                                        // `col` tracks position within the current row; Cut
                                        // already occupies column 0 so the counter starts at 1.
                                        for (i, entry) in
                                            velocut_core::transitions::registered().iter().enumerate()
                                        {
                                            let col = i + 1;
                                            if col.is_multiple_of(COLS) {
                                                ui.end_row();
                                            }
                                            let selected = current_kind.kind == entry.kind();
                                            let btn = egui::Button::new(
                                                RichText::new(format!("{}  {}", entry.icon(), entry.label()))
                                                    .size(11.0)
                                                    .color(if selected { Color32::BLACK } else { DARK_TEXT_DIM }),
                                            )
                                            .fill(if selected { ACCENT } else { DARK_BG_2 })
                                            .stroke(Stroke::new(1.0_f32, if selected { ACCENT } else { DARK_BORDER }))
                                            .min_size(egui::vec2(80.0, 26.0));
                                            if ui.add(btn).clicked() {
                                                // Preserve duration if switching between transitions,
                                                // fall back to the new transition's default.
                                                let dur = if current_kind.duration_secs > 0.0 {
                                                    current_kind.duration_secs
                                                } else {
                                                    entry.default_duration_secs()
                                                };
                                                cmd.push(EditorCommand::SetTransition {
                                                    after_clip_id,
                                                    kind: entry.build(dur),
                                                });
                                            }
                                        }
                                    });

                                // Duration slider — shown for any active non-Cut transition.
                                if current_kind.kind != velocut_core::transitions::TransitionKind::Cut {
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new("Duration").size(10.0).color(DARK_TEXT_DIM),
                                    );
                                    ui.add_space(2.0);
                                    let mut dur = current_kind.duration_secs;
                                    let slider = egui::Slider::new(&mut dur, 0.1f32..=3.0)
                                        .step_by(0.05)
                                        .suffix("s")
                                        .show_value(true);
                                    if ui.add(slider).changed() {
                                        // Re-build the same transition type with the new duration.
                                        let reg = velocut_core::transitions::registry();
                                        if let Some(entry) = reg.get(&current_kind.kind) {
                                            cmd.push(EditorCommand::SetTransition {
                                                after_clip_id,
                                                kind: entry.build(dur),
                                            });
                                        }
                                    }
                                }
                            });
                    });

                // Close on click outside the popup — but skip the frame we just
                // opened it on, because the badge click that opened it would
                // immediately close it (badge is outside the popup rect).
                if !self.transition_popup_just_opened {
                    let clicked_somewhere = ui.input(|i| i.pointer.any_click());
                    if clicked_somewhere {
                        let click_pos = ui.input(|i| i.pointer.interact_pos());
                        if let Some(pos) = click_pos {
                            if !area_resp.response.rect.contains(pos) {
                                self.transition_popup = None;
                            }
                        }
                    }
                }
                self.transition_popup_just_opened = false;
            } else {
                // No popup open — ensure the flag is always cleared.
                self.transition_popup_just_opened = false;
            }

            // ── Volume / Fade popup ───────────────────────────────────────────────────
            // Three-section floating panel: [Fade In | Volume | Fade Out].
            if let Some((vol_clip_id, anchor)) = self.vol_popup {
                let clip_data = state.timeline.iter()
                    .find(|c| c.id == vol_clip_id)
                    .map(|c| (c.volume, c.fade_in_secs, c.fade_in_start_secs, c.fade_out_secs, c.fade_out_end_secs));

                if let Some((cur_vol, cur_fi, cur_fi_start, cur_fo, cur_fo_end)) = clip_data {
                    let vol_to_db = |v: f32| -> f32 {
                        if v <= 0.0001 { -60.0 } else { 20.0 * v.log10() }
                    };
                    let db_to_vol = |db: f32| -> f32 { 10.0_f32.powf(db / 20.0) };

                    let mut vol_db   = vol_to_db(cur_vol);
                    let mut fi_ramp  = cur_fi;
                    let mut fi_delay = cur_fi_start;
                    let mut fo_ramp  = cur_fo;
                    let mut fo_tail  = cur_fo_end;

                    let col_w   = 54.0_f32;
                    let sep_w   =  6.0_f32;
                    let margin  =  8.0_f32;
                    let popup_w = col_w * 3.0 + sep_w * 2.0 + margin * 2.0;
                    let popup_h = 210.0_f32;
                    let popup_pos = Pos2::new(
                        (anchor.x - popup_w * 0.5).max(4.0),
                        anchor.y - popup_h - 14.0,
                    );

                    let area_resp = egui::Area::new(Id::new("vol_popup_area"))
                        .fixed_pos(popup_pos)
                        .order(egui::Order::Tooltip)
                        .interactable(true)
                        .show(ui.ctx(), |ui| {
                            egui::Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(18, 18, 24, 215))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 40)))
                                .corner_radius(egui::CornerRadius::same(7))
                                .inner_margin(egui::Margin::same(margin as _))
                                .shadow(egui::Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(120) })
                                .show(ui, |ui| {
                                    ui.set_min_width(popup_w - margin * 2.0);

                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("🔊  Clip Audio").size(11.0).strong().color(ACCENT));
                                    });
                                    ui.add_space(5.0);
                                    ui.separator();
                                    ui.add_space(5.0);

                                    // Column headers
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                                        let hdr = |ui: &mut egui::Ui, text: &str| {
                                            ui.allocate_ui(Vec2::new(col_w, 14.0), |ui| {
                                                ui.centered_and_justified(|ui| {
                                                    ui.label(RichText::new(text).size(8.5).color(Color32::from_rgba_unmultiplied(100, 200, 255, 200)));
                                                });
                                            });
                                        };
                                        hdr(ui, "FADE IN");
                                        ui.add_space(sep_w);
                                        hdr(ui, "VOLUME");
                                        ui.add_space(sep_w);
                                        hdr(ui, "FADE OUT");
                                    });
                                    ui.add_space(3.0);

                                    // Slider rows
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 4.0);

                                        // ── Fade In column ──────────────────────
                                        ui.vertical(|ui| {
                                            ui.set_min_width(col_w);
                                            ui.set_max_width(col_w);
                                            // Ramp slider
                                            ui.label(RichText::new("Ramp").size(8.0).color(Color32::from_gray(150)));
                                            ui.allocate_ui(Vec2::new(col_w, 12.0), |ui| { ui.centered_and_justified(|ui| {
                                                ui.label(RichText::new(format!("{:.1}s", fi_ramp)).size(9.0).monospace().color(ACCENT));
                                            }); });
                                            if ui.add_sized([22.0, 65.0], egui::Slider::new(&mut fi_ramp, 0.0_f32..=10.0).vertical().show_value(false).step_by(0.05)).changed() {
                                                cmd.push(EditorCommand::SetClipFadeIn { id: vol_clip_id, secs: fi_ramp });
                                            }
                                            ui.add_space(5.0);
                                            // Delay slider (silence before ramp)
                                            ui.label(RichText::new("Delay").size(8.0).color(Color32::from_gray(150)));
                                            ui.allocate_ui(Vec2::new(col_w, 12.0), |ui| { ui.centered_and_justified(|ui| {
                                                ui.label(RichText::new(format!("{:.1}s", fi_delay)).size(9.0).monospace().color(Color32::from_rgba_unmultiplied(255, 190, 60, 220)));
                                            }); });
                                            if ui.add_sized([22.0, 65.0], egui::Slider::new(&mut fi_delay, 0.0_f32..=10.0).vertical().show_value(false).step_by(0.05)).changed() {
                                                cmd.push(EditorCommand::SetClipFadeInStart { id: vol_clip_id, secs: fi_delay });
                                            }
                                        });

                                        ui.add_space(sep_w);

                                        // ── Volume column ────────────────────────
                                        ui.vertical(|ui| {
                                            ui.set_min_width(col_w);
                                            ui.set_max_width(col_w);
                                            let db_label = if vol_db <= -59.0 { "-inf dB".to_string() } else { format!("{:+.1}dB", vol_db) };
                                            ui.allocate_ui(Vec2::new(col_w, 12.0), |ui| { ui.centered_and_justified(|ui| {
                                                ui.label(RichText::new(&db_label).size(9.0).monospace().color(ACCENT));
                                            }); });
                                            ui.add_space(4.0);
                                            if ui.add_sized([22.0, 150.0], egui::Slider::new(&mut vol_db, -60.0_f32..=6.0).vertical().show_value(false).step_by(0.1)).changed() {
                                                let new_vol = db_to_vol(vol_db).clamp(0.0, 2.0);
                                                cmd.push(EditorCommand::SetClipVolume { id: vol_clip_id, volume: new_vol });
                                            }
                                            ui.add_space(2.0);
                                            ui.label(RichText::new("0 dB").size(7.5).color(Color32::from_gray(90)));
                                        });

                                        ui.add_space(sep_w);

                                        // ── Fade Out column ──────────────────────
                                        ui.vertical(|ui| {
                                            ui.set_min_width(col_w);
                                            ui.set_max_width(col_w);
                                            // Ramp slider
                                            ui.label(RichText::new("Ramp").size(8.0).color(Color32::from_gray(150)));
                                            ui.allocate_ui(Vec2::new(col_w, 12.0), |ui| { ui.centered_and_justified(|ui| {
                                                ui.label(RichText::new(format!("{:.1}s", fo_ramp)).size(9.0).monospace().color(ACCENT));
                                            }); });
                                            if ui.add_sized([22.0, 65.0], egui::Slider::new(&mut fo_ramp, 0.0_f32..=10.0).vertical().show_value(false).step_by(0.05)).changed() {
                                                cmd.push(EditorCommand::SetClipFadeOut { id: vol_clip_id, secs: fo_ramp });
                                            }
                                            ui.add_space(5.0);
                                            // Tail slider (silence after ramp)
                                            ui.label(RichText::new("Tail").size(8.0).color(Color32::from_gray(150)));
                                            ui.allocate_ui(Vec2::new(col_w, 12.0), |ui| { ui.centered_and_justified(|ui| {
                                                ui.label(RichText::new(format!("{:.1}s", fo_tail)).size(9.0).monospace().color(Color32::from_rgba_unmultiplied(255, 190, 60, 220)));
                                            }); });
                                            if ui.add_sized([22.0, 65.0], egui::Slider::new(&mut fo_tail, 0.0_f32..=10.0).vertical().show_value(false).step_by(0.05)).changed() {
                                                cmd.push(EditorCommand::SetClipFadeOutEnd { id: vol_clip_id, secs: fo_tail });
                                            }
                                        });
                                    });
                                });
                        });

                    if !self.vol_popup_just_opened {
                        let clicked = ui.input(|i| i.pointer.any_click());
                        if clicked {
                            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                                if !area_resp.response.rect.contains(pos) {
                                    self.vol_popup = None;
                                }
                            }
                        }
                    }
                    self.vol_popup_just_opened = false;
                } // end if let Some(clip_data)
            } else {
                self.vol_popup_just_opened = false;
            }

            // ── Filter / Color popup ──────────────────────────────────────────
            if let Some((filter_clip_id, anchor)) = self.filter_popup {
                let clip_data = state.timeline.iter()
                    .find(|c| c.id == filter_clip_id)
                    .map(|c| (c.filter.clone(), c.has_filter()));

                if let Some((cur_filter, has_filter)) = clip_data {
                    let popup_w = 160.0_f32;
                    let popup_pos = Pos2::new(
                        (anchor.x - popup_w * 0.5).max(4.0),
                        anchor.y - 14.0 - 360.0,  // popup height approx
                    );

                    let farea_resp = egui::Area::new(Id::new("filter_popup_area"))
                        .fixed_pos(popup_pos)
                        .order(egui::Order::Tooltip)
                        .interactable(true)
                        .show(ui.ctx(), |ui| {
                            egui::Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(18, 18, 24, 215))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 40)))
                                .corner_radius(egui::CornerRadius::same(7))
                                .inner_margin(egui::Margin::same(10))
                                .shadow(egui::Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(120) })
                                .show(ui, |ui| {
                                    ui.set_min_width(popup_w - 20.0);
                                    ui.set_max_width(popup_w - 20.0);

                                    // ── Header ────────────────────────────────────────
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("🎨  Color Filter").size(11.0).strong().color(ACCENT));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if has_filter
                                                && ui.small_button(RichText::new("Reset").size(9.0).color(Color32::from_gray(130))).clicked()
                                            {
                                                cmd.push(EditorCommand::SetClipFilter {
                                                    id: filter_clip_id,
                                                    filter: FilterParams::none(),
                                                });
                                            }
                                        });
                                    });
                                    ui.add_space(4.0);
                                    ui.separator();
                                    ui.add_space(5.0);

                                    // ── Preset grid — 3 columns so labels never clip ──
                                    ui.label(RichText::new("PRESET").size(8.5).monospace()
                                        .color(Color32::from_rgba_unmultiplied(0, 180, 210, 130)));
                                    ui.add_space(3.0);
                                    // Manual rows of 3 — Grid auto-sizes columns to the widest
                                    // label, breaking uniformity. chunks(3) + add_sized gives
                                    // every button exactly the same pixel width.
                                    let kinds: Vec<_> = FilterKind::all().to_vec();
                                    for row in kinds.chunks(3) {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            for kind in row {
                                                let selected = cur_filter.kind == *kind;
                                                let btn = egui::Button::new(
                                                    RichText::new(kind.label())
                                                        .size(10.0)
                                                        .color(if selected { Color32::BLACK } else { DARK_TEXT_DIM }),
                                                )
                                                .fill(if selected { ACCENT } else { DARK_BG_2 })
                                                .stroke(Stroke::new(1.0_f32, if selected { ACCENT } else { DARK_BORDER }));
                                                if ui.add_sized([57.0, 24.0], btn).clicked() {
                                                    let mut p = FilterParams::from_preset(*kind);
                                                    p.strength = cur_filter.strength;
                                                    cmd.push(EditorCommand::SetClipFilter { id: filter_clip_id, filter: p });
                                                }
                                            }
                                        });
                                        ui.add_space(4.0);
                                    }

                                    // ── Strength — inline label + slider + value ───────
                                    if cur_filter.kind != FilterKind::None {
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("STRENGTH").size(8.5).monospace()
                                                .color(Color32::from_rgba_unmultiplied(0, 180, 210, 130)));
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                ui.label(RichText::new(format!("{:.0}%", cur_filter.strength * 100.0))
                                                    .size(9.0).monospace().color(ACCENT));
                                            });
                                        });
                                        let mut strength = cur_filter.strength;
                                        if ui.add(
                                            egui::Slider::new(&mut strength, 0.0_f32..=1.0)
                                                .step_by(0.01)
                                                .show_value(false)
                                        ).changed() {
                                            let mut p = cur_filter.clone();
                                            p.strength = strength;
                                            cmd.push(EditorCommand::SetClipFilter { id: filter_clip_id, filter: p });
                                        }
                                    }

                                    ui.add_space(6.0);
                                    ui.separator();
                                    ui.add_space(4.0);

                                    // ── Manual sliders ────────────────────────────────
                                    ui.label(RichText::new("MANUAL").size(8.5).monospace()
                                        .color(Color32::from_rgba_unmultiplied(0, 180, 210, 130)));
                                    ui.add_space(4.0);

                                    // label(50) | slider(fills to ~80px) | value(38)
                                    let slider_row = |ui: &mut egui::Ui,
                                                      label: &str,
                                                      val: &mut f32,
                                                      range: std::ops::RangeInclusive<f32>,
                                                      step: f64,
                                                      fmt: &str| -> bool
                                    {
                                        ui.horizontal(|ui| {
                                            ui.allocate_ui(egui::vec2(50.0, 16.0), |ui| {
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        ui.label(RichText::new(label).size(9.0)
                                                            .color(Color32::from_gray(160)));
                                                    });
                                            });
                                            ui.add_space(3.0);
                                            let changed = ui.add_sized(
                                                [80.0, 14.0],
                                                egui::Slider::new(val, range)
                                                    .step_by(step)
                                                    .show_value(false)
                                            ).changed();
                                            ui.add_space(3.0);
                                            ui.allocate_ui(egui::vec2(38.0, 16.0), |ui| {
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        ui.label(RichText::new(
                                                            fmt.replace("{}", &format!("{:.2}", val))
                                                        ).size(9.0).monospace().color(ACCENT));
                                                    });
                                            });
                                            changed
                                        }).inner
                                    };

                                    let mut p = cur_filter.clone();
                                    let mut changed = false;
                                    changed |= slider_row(ui, "Brightness", &mut p.brightness, -1.0..=1.0,  0.01, "{}");
                                    changed |= slider_row(ui, "Contrast",   &mut p.contrast,   0.0..=3.0,   0.01, "{}");
                                    changed |= slider_row(ui, "Saturation", &mut p.saturation, 0.0..=3.0,   0.01, "{}");
                                    changed |= slider_row(ui, "Gamma",      &mut p.gamma,      0.1..=4.0,   0.01, "{}");
                                    changed |= slider_row(ui, "Hue",        &mut p.hue,        -180.0..=180.0, 1.0, "{}°");
                                    changed |= slider_row(ui, "Temp",       &mut p.temperature, -1.0..=1.0, 0.01, "{}");
                                    if changed {
                                        p.kind     = FilterKind::None;
                                        p.strength = 1.0;
                                        cmd.push(EditorCommand::SetClipFilter { id: filter_clip_id, filter: p });
                                    }
                                });
                        });

                    if !self.filter_popup_just_opened && ui.input(|i| i.pointer.any_click()) {
                        if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                            if !farea_resp.response.rect.contains(pos) {
                                self.filter_popup = None;
                            }
                        }
                    }
                    self.filter_popup_just_opened = false;
                }
            } else {
                self.filter_popup_just_opened = false;
            }
        });
    }
}

// ── Hotkey reference popup helper ─────────────────────────────────────────────

/// Renders one labelled category block inside the hotkey popup.
///
/// Each row is a two-column table: key chord on the left (monospace, accented),
/// description on the right (proportional, dimmed). The section header is
/// rendered in a muted uppercase style to visually separate categories without
/// taking up much vertical space.
fn hotkey_section(ui: &mut egui::Ui, title: &str, rows: &[(&str, &str)]) {
    ui.label(
        egui::RichText::new(title.to_uppercase())
            .size(9.5)
            .monospace()
            .color(egui::Color32::from_rgba_unmultiplied(0, 180, 210, 130)),
    );
    ui.add_space(2.0);

    for &(key, desc) in rows {
        ui.horizontal(|ui| {
            // Fixed-width key column so all descriptions align cleanly.
            ui.allocate_ui(egui::vec2(148.0, 16.0), |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(key)
                            .size(10.5)
                            .monospace()
                            .color(ACCENT),
                    );
                });
            });
            ui.add_space(6.0);
            ui.label(egui::RichText::new(desc).size(10.5).color(DARK_TEXT_DIM));
        });
    }
    ui.add_space(6.0);
}

/// Everything `draw_waveform` needs to paint one clip's waveform.
struct WaveformView<'a> {
    peaks: &'a [f32],
    clip_type: ClipType,
    clip_volume: f32,
    global_volume: f32,
    /// Seconds into the source file at the clip's left edge.
    source_offset: f32,
    /// Full source duration — `peaks` span the whole file.
    source_duration: f32,
    /// Timeline-visible duration of the clip.
    duration: f32,
    fade_in_secs: f32,
    fade_in_start_secs: f32,
    fade_out_secs: f32,
    fade_out_end_secs: f32,
}

impl WaveformView<'_> {
    /// Peak amplitude for column `i` out of `columns`.
    ///
    /// `peaks` spans the whole source file, but a clip can show just a slice of
    /// it (trimmed head, overlay range, separated audio). Mapping each column
    /// through `[source_offset, source_offset + duration]` makes the drawing
    /// match the audio that actually plays at that point in the clip.
    ///
    /// Falls back to stretching the whole file across the clip when the source
    /// duration is unknown, which is the old behaviour.
    fn peak_at(&self, i: usize, columns: usize) -> f32 {
        let peaks = self.peaks;
        if peaks.is_empty() {
            return 0.0;
        }
        let frac = if self.source_duration > 0.0 && self.duration > 0.0 {
            let frac_of_clip = i as f32 / columns.saturating_sub(1).max(1) as f32;
            ((self.source_offset + frac_of_clip * self.duration) / self.source_duration)
                .clamp(0.0, 1.0)
        } else {
            (i as f32 / columns.max(1) as f32).clamp(0.0, 1.0)
        };
        peaks[((frac * peaks.len() as f32) as usize).min(peaks.len() - 1)]
    }
}

fn draw_waveform(painter: &egui::Painter, clip_rect: Rect, view: &WaveformView<'_>) {
    let WaveformView {
        peaks,
        clip_type,
        clip_volume,
        global_volume,
        duration,
        fade_in_secs,
        fade_in_start_secs,
        fade_out_secs,
        fade_out_end_secs,
        ..
    } = *view;

    if peaks.is_empty() {
        return;
    }
    let w = clip_rect.width();
    let h = clip_rect.height();
    let mid_y = clip_rect.min.y + h * 0.5;
    // One bar per pixel, capped so an extreme zoom-out can't emit 30k segments
    // per clip per frame. Bars are spaced across the FULL clip width either way,
    // so a very wide clip is never drawn only half-filled.
    let visible = (w as usize).clamp(1, 4000);
    let x_step = w / visible as f32;
    let wave_color = if clip_type == ClipType::Audio {
        Color32::from_rgba_unmultiplied(100, 240, 165, 220)
    } else {
        Color32::from_rgba_unmultiplied(160, 200, 255, 38)
    };

    // Peaks are indexed across the whole source file, but a clip may show only a
    // slice of it (trimmed head, overlay range, separated audio). Map each column
    // to that source window so the picture matches what plays.
    let peak_at = |i: usize| -> f32 { view.peak_at(i, visible) };

    // Equal-power 3-zone gain: silence → sqrt-ramp → full (fade-in)
    //                          full → sqrt-ramp → silence (fade-out)
    let fade_gain = |i: usize| -> f32 {
        if duration <= 0.0 {
            return 1.0;
        }
        let t = (i as f32 / visible as f32) * duration;
        let r = duration - t;
        let in_gain = if t < fade_in_start_secs {
            0.0
        } else if fade_in_secs > 0.0 {
            ((t - fade_in_start_secs) / fade_in_secs)
                .clamp(0.0, 1.0)
                .sqrt()
        } else {
            1.0
        };
        let out_gain = if r < fade_out_end_secs {
            0.0
        } else if fade_out_secs > 0.0 {
            ((r - fade_out_end_secs) / fade_out_secs)
                .clamp(0.0, 1.0)
                .sqrt()
        } else {
            1.0
        };
        in_gain.min(out_gain)
    };

    let vol = (global_volume * clip_volume).clamp(0.0, 2.0);

    // Draw waveform bars scaled by volume * fade envelope.
    for i in 0..visible {
        let peak = peak_at(i);
        let half = peak * vol * fade_gain(i) * (h * 0.44);
        let x = clip_rect.min.x + i as f32 * x_step;
        painter.line_segment(
            [Pos2::new(x, mid_y - half), Pos2::new(x, mid_y + half)],
            Stroke::new(1.0_f32, wave_color),
        );
    }

    // Amber envelope lines showing the 3-zone shape.
    // Blue tint = silence zones; amber = ramp zones.
    let silence_color = Color32::from_rgba_unmultiplied(80, 140, 255, 100);
    let ramp_color = Color32::from_rgba_unmultiplied(255, 190, 60, 200);

    // Helper: draw a filled silence strip from col `a` to col `b`.
    let draw_silence = |a: usize, b: usize| {
        if a >= b {
            return;
        }
        let x0 = clip_rect.min.x + a as f32 * x_step;
        let x1 = clip_rect.min.x + b as f32 * x_step;
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(x0, mid_y - 2.0), Pos2::new(x1, mid_y + 2.0)),
            0.0,
            silence_color,
        );
    };

    if duration > 0.0 {
        // ── Fade-in envelope ──────────────────────────────────────────────
        if fade_in_start_secs > 0.0 || fade_in_secs > 0.0 {
            // Silence zone: col 0 → fade_in_start end
            let silence_end_col =
                ((fade_in_start_secs / duration) * visible as f32).ceil() as usize;
            let silence_end_col = silence_end_col.min(visible);
            draw_silence(0, silence_end_col);

            // Ramp zone: silence_end_col → silence_end_col + ramp_cols
            let ramp_end_col =
                (((fade_in_start_secs + fade_in_secs) / duration) * visible as f32).ceil() as usize;
            let ramp_end_col = ramp_end_col.min(visible);
            if ramp_end_col > silence_end_col {
                let ramp_cols = ramp_end_col - silence_end_col;
                let mut prev: Option<Pos2> = None;
                for i in silence_end_col..=ramp_end_col {
                    let progress = ((i - silence_end_col) as f32 / ramp_cols.max(1) as f32)
                        .clamp(0.0, 1.0)
                        .sqrt();
                    let half = vol * progress * (h * 0.44);
                    let pt = Pos2::new(clip_rect.min.x + i as f32 * x_step, mid_y - half);
                    if let Some(p) = prev {
                        painter.line_segment([p, pt], Stroke::new(1.5_f32, ramp_color));
                    }
                    prev = Some(pt);
                }
            }
        }

        // ── Fade-out envelope ─────────────────────────────────────────────
        if fade_out_end_secs > 0.0 || fade_out_secs > 0.0 {
            // Silence zone: last fade_out_end_secs → clip end
            let silence_start_col =
                (((duration - fade_out_end_secs).max(0.0) / duration) * visible as f32) as usize;
            draw_silence(silence_start_col, visible);

            // Ramp zone: (duration - fade_out_end - fade_out_secs) → silence_start_col
            let ramp_start_t = (duration - fade_out_end_secs - fade_out_secs).max(0.0);
            let ramp_start_col = ((ramp_start_t / duration) * visible as f32) as usize;
            if silence_start_col > ramp_start_col {
                let ramp_cols = silence_start_col - ramp_start_col;
                let mut prev: Option<Pos2> = None;
                for i in ramp_start_col..=silence_start_col {
                    let remain_progress = ((silence_start_col - i) as f32
                        / ramp_cols.max(1) as f32)
                        .clamp(0.0, 1.0)
                        .sqrt();
                    let half = vol * remain_progress * (h * 0.44);
                    let pt = Pos2::new(clip_rect.min.x + i as f32 * x_step, mid_y - half);
                    if let Some(p) = prev {
                        painter.line_segment([p, pt], Stroke::new(1.5_f32, ramp_color));
                    }
                    prev = Some(pt);
                }
            }
        }
    }
}
fn ruler_step(zoom: f32) -> f64 {
    if zoom >= 1200.0 {
        0.0333
    } else if zoom >= 600.0 {
        0.05
    } else if zoom >= 300.0 {
        0.1
    } else if zoom >= 150.0 {
        0.25
    } else if zoom >= 80.0 {
        0.5
    } else if zoom >= 40.0 {
        1.0
    } else if zoom >= 18.0 {
        2.0
    } else if zoom >= 8.0 {
        5.0
    } else if zoom >= 3.0 {
        10.0
    } else if zoom >= 1.5 {
        30.0
    } else {
        60.0
    }
}
// fit_label moved to crate::helpers::format — imported above.

/// Longest duration a clip can show without reading past the end of its source.
///
/// Returns `f64::MAX` while the source duration is unknown (not probed yet), so
/// an unprobed clip is never frozen to a one-frame length.
fn max_clip_duration(source_duration: f64, source_offset: f64) -> f64 {
    if source_duration > 0.0 {
        (source_duration - source_offset).max(1.0 / 30.0)
    } else {
        f64::MAX
    }
}

/// Snap a dragging clip so either its head or its tail lands on one of `edges`.
///
/// (start_time, end_time) of a neighbor clip on the target row; the playhead
/// comes through as (time, NAN) — the tail is meaningless for that target.
type SnapEdge = (f64, f64);

/// How near a dropped clip's edge has to be to another clip's edge before the
/// two are butted together. A drop is a deliberate placement, so this is looser
/// than the 8 px used while dragging a clip that is already on the timeline.
const DROP_SNAP_SECS: f64 = 1.0;

/// Each entry is the (start, end) time pair of a neighbor clip on the target
/// row, or a bare time paired with `NAN` (the playhead). **Both** of a
/// neighbor's edges are snap lines: its start (hang the moved clip's tail off
/// it, or butt heads with it) and its end (butt the moved clip's head against
/// it). Using only the start left a drag that approached a neighbor from the
/// right unable to close the gap, so two clips that looked touching kept a
/// sub-second hole between them — and a transition between them had no zone to
/// play in. Only the head used to snap either, so a clip dragged right-to-left
/// could never butt up against the clip after it.
///
/// Whichever line is nearer wins; on an exact distance tie the POSITION-earlier
/// line is chosen (the list is pre-sorted, so this makes the result independent
/// of document order: the strict `<` comparison keeps the first candidate
/// seen), and `new_start` is returned untouched when nothing is within
/// `tolerance` seconds.
fn snap_clip_start(new_start: f64, duration: f64, edges: &[SnapEdge], tolerance: f64) -> f64 {
    let mut best: Option<(f64, f64)> = None;
    for &(start, end) in edges {
        // `end` is NAN for a bare time (the playhead): it has no far edge, and
        // every comparison against NAN is false, so it simply drops out below.
        for edge in [start, end] {
            let head = (new_start - edge).abs();
            let tail = (new_start + duration - edge).abs();
            for (dist, snapped) in [(head, edge), (tail, edge - duration)] {
                // A snap that would push the clip before t=0 cannot line up
                // with the edge anyway, so treat it as no candidate.
                if snapped < 0.0 {
                    continue;
                }
                if dist < tolerance && best.is_none_or(|(d, _)| dist < d) {
                    best = Some((dist, snapped));
                }
            }
        }
    }
    match best {
        Some((_, snapped)) => snapped,
        None => new_start,
    }
}

#[cfg(test)]
mod waveform_tests {
    use super::*;

    fn view<'a>(
        peaks: &'a [f32],
        source_offset: f32,
        source_duration: f32,
        duration: f32,
    ) -> WaveformView<'a> {
        WaveformView {
            peaks,
            clip_type: ClipType::Audio,
            clip_volume: 1.0,
            global_volume: 1.0,
            source_offset,
            source_duration,
            duration,
            fade_in_secs: 0.0,
            fade_in_start_secs: 0.0,
            fade_out_secs: 0.0,
            fade_out_end_secs: 0.0,
        }
    }

    #[test]
    fn untrimmed_clip_spans_the_whole_file() {
        let peaks: Vec<f32> = (0..101).map(|i| i as f32).collect();
        let v = view(&peaks, 0.0, 100.0, 100.0);
        assert_eq!(v.peak_at(0, 101), 0.0);
        assert_eq!(v.peak_at(100, 101), 100.0);
        assert_eq!(v.peak_at(50, 101), 50.0);
    }

    #[test]
    fn trimmed_head_starts_at_the_source_offset() {
        let peaks: Vec<f32> = (0..101).map(|i| i as f32).collect();
        // 25s into a 100s file, showing 50s.
        let v = view(&peaks, 25.0, 100.0, 50.0);
        assert_eq!(v.peak_at(0, 101), 25.0, "left edge must map to 25s");
        assert_eq!(v.peak_at(100, 101), 75.0, "right edge must map to 75s");
        assert_eq!(v.peak_at(50, 101), 50.0);
    }

    #[test]
    fn unknown_source_duration_falls_back_to_full_file() {
        let peaks: Vec<f32> = (0..101).map(|i| i as f32).collect();
        let v = view(&peaks, 50.0, 0.0, 50.0);
        assert_eq!(v.peak_at(0, 101), 0.0);
        assert_eq!(v.peak_at(100, 101), 100.0);
    }

    #[test]
    fn empty_peaks_are_safe() {
        let v = view(&[], 0.0, 10.0, 5.0);
        assert_eq!(v.peak_at(0, 10), 0.0);
    }

    // ── snap_clip_start ───────────────────────────────────────────────────────

    #[test]
    fn snap_locks_the_head_to_an_edge() {
        assert_eq!(snap_clip_start(4.9, 2.0, &[(5.0, 7.0)], 0.25), 5.0);
    }

    #[test]
    fn snap_locks_the_head_to_a_neighbors_end() {
        // Approaching the previous clip from the right: its END is the line to
        // butt against, so the gap closes exactly.
        assert_eq!(snap_clip_start(4.9, 2.0, &[(0.0, 5.0)], 0.25), 5.0);
    }

    #[test]
    fn snap_locks_the_tail_to_a_neighbors_end() {
        // Tail 0.1 past the end of a clip that is entirely to the left.
        assert_eq!(snap_clip_start(3.1, 2.0, &[(0.0, 5.0)], 0.25), 3.0);
    }

    #[test]
    fn snap_uses_a_bare_time_as_a_single_line() {
        // The playhead arrives as (time, NAN) — the NAN edge must not win.
        assert_eq!(snap_clip_start(4.9, 2.0, &[(5.0, f64::NAN)], 0.25), 5.0);
    }

    #[test]
    fn snap_locks_the_tail_to_an_edge() {
        // Tail is at 7.1, edge at 7.0 → head becomes 5.0.
        assert_eq!(snap_clip_start(5.1, 2.0, &[(7.0, 9.0)], 0.25), 5.0);
    }

    #[test]
    fn snap_prefers_the_nearer_edge() {
        // Head is 0.02 from 5.0; tail is 0.18 from 9.0. Head wins.
        assert_eq!(
            snap_clip_start(5.02, 4.0, &[(5.0, 7.0), (9.0, 11.0)], 0.25),
            5.0
        );
    }

    #[test]
    fn snap_leaves_distant_positions_alone() {
        assert_eq!(snap_clip_start(5.5, 2.0, &[(5.0, 7.0)], 0.25), 5.5);
    }

    #[test]
    fn snap_never_produces_a_negative_start() {
        // Tail is 0.6 from the edge at 1.5, which would put the head at -0.5.
        // The impossible snap is discarded instead of clamping the clip to 0.
        assert_eq!(snap_clip_start(0.1, 2.0, &[(1.5, 3.5)], 1.0), 0.1);
    }

    // ── max_clip_duration ─────────────────────────────────────────────────────

    #[test]
    fn max_duration_is_the_unused_tail_of_the_source() {
        assert_eq!(max_clip_duration(10.0, 3.0), 7.0);
    }

    #[test]
    fn max_duration_is_unbounded_for_unprobed_sources() {
        assert_eq!(max_clip_duration(0.0, 5.0), f64::MAX);
    }

    #[test]
    fn max_duration_keeps_a_usable_minimum() {
        // Source fully consumed — still allow one frame rather than zero.
        assert!((max_clip_duration(5.0, 5.0) - 1.0 / 30.0).abs() < 1e-12);
    }
}
