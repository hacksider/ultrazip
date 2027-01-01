//! Drag selection in the archive's virtualized list.
use super::*;
use std::collections::HashSet;
use workspace::ROW;

pub(super) struct Marquee {
    // Y is relative to the content, so scrolling keeps the anchor on its row.
    anchor: Pos2,
    last_row: Option<usize>,
    before: HashSet<String>,
    additive: bool,
}

impl Marquee {
    pub fn start(ui: &Ui, list: Rect, offset: f32, selected: &mut HashSet<String>) -> Option<Self> {
        let (anchor, additive) = ui.input(|i| {
            (
                i.pointer.press_origin(),
                i.modifiers.command || i.modifiers.ctrl || i.modifiers.shift,
            )
        });
        let mut anchor = anchor?;
        anchor.y += offset - list.top();
        let before = if additive {
            selected.clone()
        } else {
            std::mem::take(selected)
        };
        Some(Self {
            anchor,
            last_row: None,
            before,
            additive,
        })
    }

    pub fn update<'a>(
        mut self,
        ui: &Ui,
        list: Rect,
        scroll: egui::scroll_area::ScrollAreaOutput<()>,
        count: usize,
        visible: impl Fn(usize) -> &'a Entry,
        selected: &mut HashSet<String>,
    ) -> Option<Self> {
        let (pointer, held, cancel) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.primary_down(),
                !i.focused || i.key_pressed(Key::Escape),
            )
        });
        let Some(pointer) = pointer.filter(|_| ui.is_enabled() && !cancel) else {
            *selected = self.before;
            ui.ctx().request_repaint();
            return None;
        };

        let mut state = scroll.state;
        let end = list.clamp(pointer);
        let row = |y: f32| ((y / ROW) as usize).min(count);
        let first = row(self.anchor.y);
        let last = row(end.y - list.top() + state.offset.y);
        if self.last_row != Some(last) {
            // Only visit rows crossed since the previous frame, including on reversal.
            let old = self.last_row.replace(last).unwrap_or(first);
            let inside = first.min(last)..=first.max(last);
            for index in old.min(last)..(old.max(last) + 1).min(count) {
                let name = &visible(index).name;
                if inside.contains(&index) {
                    selected.insert(name.clone());
                } else if !self.additive || !self.before.contains(name) {
                    selected.remove(name);
                }
            }
            ui.ctx().request_repaint();
        }
        if !held {
            return None;
        }

        let start = self.anchor + vec2(0., list.top() - state.offset.y);
        let accent = colors(ui).accent;
        ui.painter().with_clip_rect(list).rect(
            Rect::from_two_pos(start, end).expand(0.5),
            0.,
            accent.gamma_multiply(0.2),
            Stroke::new(1_f32, accent),
            StrokeKind::Inside,
        );

        // Continue selecting offscreen rows while the mouse stays near either edge.
        let edge = list.shrink2(vec2(0., ROW * 0.5));
        let speed = ((pointer.y - edge.clamp(pointer).y) / ROW).clamp(-1., 1.);
        let limit = (scroll.content_size.y - list.height()).max(0.);
        let delta = speed * 20. * ROW * ui.input(|i| i.stable_dt.min(0.05));
        let next = (state.offset.y + delta).clamp(0., limit);
        if next != state.offset.y {
            state.offset.y = next;
            state.store(ui.ctx(), scroll.id);
            ui.ctx().request_repaint();
        }
        Some(self)
    }
}
