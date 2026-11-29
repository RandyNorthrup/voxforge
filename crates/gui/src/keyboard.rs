//! MIDI port choice and the on-screen piano.
use crate::design::{caption, INK, LILAC, MUTED, TARGET_MIN, TEXT};
use crate::midi::Midi;
use egui::{
    pos2, vec2, Align2, Color32, FontId, Key, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
};
use std::sync::atomic::Ordering;

const WHITE: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const BLACK: [u8; 5] = [1, 3, 6, 8, 10];
const NAMES: [&str; 12] = [
    "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B",
];
const OCTAVE: u8 = 12;
const INITIAL_C: u8 = 48;
/// The highest octave start that keeps two octaves inside the MIDI range.
const TOP_C: u8 = 96;
const KEY_HEIGHT: f32 = 69.0;
const NARROW: f32 = 480.0;

fn name(n: u8) -> String {
    format!(
        "{}{}",
        NAMES[usize::from(n % OCTAVE)],
        i16::from(n / OCTAVE) - 1
    )
}

pub struct Keyboard {
    base: u8,
    previous: Option<u8>,
    held_by_pointer: bool,
    latch_mode: bool,
    latched: [bool; 128],
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            base: INITIAL_C,
            previous: None,
            held_by_pointer: false,
            latch_mode: false,
            latched: [false; 128],
        }
    }
}

fn key_rects(rect: Rect, base: u8, octaves: u8) -> Vec<(u8, bool, Rect)> {
    let count = octaves * 7 + 1;
    let width = rect.width() / f32::from(count);
    let black_width = (width * 0.56).max(TARGET_MIN).min(width - 1.0);
    let mut key_rects = Vec::with_capacity(25);
    for i in 0..count {
        let n = base + OCTAVE * (i / 7) + WHITE[usize::from(i % 7)];
        let shape = Rect::from_min_size(
            rect.min + vec2(f32::from(i) * width, 0.0),
            vec2(width - 1.0, rect.height()),
        );
        key_rects.push((n, false, shape));
    }
    for octave in 0..octaves {
        for (offset, index) in BLACK.into_iter().zip([1u8, 2, 4, 5, 6]) {
            let x = rect.left() + f32::from(octave * 7 + index) * width;
            let shape = Rect::from_min_size(
                pos2(x - black_width * 0.5, rect.top()),
                vec2(black_width, rect.height() * 0.62),
            );
            key_rects.push((base + octave * OCTAVE + offset, true, shape));
        }
    }
    key_rects
}

impl Keyboard {
    /// Draw the panel. `playable` is false for voices that have no pitch engine.
    pub fn show(&mut self, ui: &mut Ui, midi: &mut Midi, playable: bool) {
        crate::design::card().show(ui, |ui| self.panel(ui, midi, playable));
    }

    fn panel(&mut self, ui: &mut Ui, midi: &mut Midi, playable: bool) {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Keyboard").size(17.0).strong());
            if ui.checkbox(&mut self.latch_mode, "Latch keys").changed() {
                self.release(midi);
            }
            let mut gate = midi.state.gate.load(Ordering::Relaxed);
            if ui
                .checkbox(&mut gate, "Mute between notes")
                .on_hover_text(
                    "Classic vocoder playing: the voice sounds only while a key is held.",
                )
                .changed()
            {
                midi.state.gate.store(gate, Ordering::Relaxed);
            }
            if self.latched.iter().any(|&held| held) && ui.button("Release keys").clicked() {
                self.release(midi);
            }
        });
        ui.horizontal_wrapped(|ui| {
            let label = caption(ui, "MIDI input");
            let selected = midi.selected_name().unwrap_or("On-screen only").to_owned();
            let mut pick = midi.selected.clone();
            egui::ComboBox::from_id_salt("midi-input")
                .width(170.0)
                .selected_text(selected)
                .truncate()
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut pick, None, "On-screen only");
                    for (port, label) in &midi.ports {
                        ui.selectable_value(&mut pick, Some(port.clone()), label);
                    }
                })
                .response
                .labelled_by(label.id);
            if pick != midi.selected {
                midi.select(pick);
            }
            if ui
                .add_enabled(self.base >= OCTAVE, egui::Button::new("Octave −"))
                .clicked()
            {
                self.base -= OCTAVE;
            }
            if ui
                .add_enabled(self.base < TOP_C, egui::Button::new("Octave +"))
                .clicked()
            {
                self.base += OCTAVE;
            }
            let held: Vec<_> = (0..=127u8)
                .filter(|&n| midi.state.velocity(n) > 0)
                .map(name)
                .collect();
            if !held.is_empty() {
                ui.label(RichText::new(held.join(" ")).monospace().color(LILAC));
            }
        });
        if let Some(e) = &midi.error {
            ui.colored_label(Color32::from_rgb(255, 184, 163), e);
            if ui.button("Retry MIDI").clicked() {
                let wanted = midi.selected.clone();
                midi.refresh();
                if wanted.is_some() {
                    midi.select(wanted);
                }
            }
        }
        caption(
            ui,
            if !playable {
                "This voice keeps your own pitch. Choose a transformed or synth voice to play notes."
            } else if self.latch_mode {
                "Tap notes to build a chord. Tap them again to release."
            } else {
                "Hold notes while you speak and the voice sings them. Let go and it follows you again."
            },
        );
        self.keys(ui, midi, playable);
    }

    fn release(&mut self, midi: &Midi) {
        self.latched.fill(false);
        self.previous = None;
        midi.state.clear_screen();
    }

    fn keys(&mut self, ui: &mut Ui, midi: &Midi, playable: bool) {
        let octaves: u8 = if ui.available_width() < NARROW { 1 } else { 2 };
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), KEY_HEIGHT), Sense::hover());
        let key_rects = key_rects(rect, self.base, octaves);
        let (pos, down, pressed, focused, activate) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.primary_down(),
                i.pointer.primary_pressed(),
                i.focused,
                i.key_down(Key::Space) || i.key_down(Key::Enter),
            )
        });
        let pointer_key = pos
            .and_then(|p| key_rects.iter().rev().find(|(_, _, r)| r.contains(p)))
            .map(|&(n, _, _)| n);
        if pressed {
            self.held_by_pointer = pointer_key.is_some() && ui.rect_contains_pointer(rect);
        }
        if !down {
            self.held_by_pointer = false;
        }
        let mut next = if self.held_by_pointer && !self.latch_mode {
            pointer_key
        } else {
            None
        };
        for (n, black, r) in key_rects {
            let response = ui.interact(r, ui.make_persistent_id(("piano", n)), Sense::click());
            let active = midi.state.velocity(n) > 0;
            let label = name(n);
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, playable, active, &label)
            });
            if response.has_focus() && activate && !self.latch_mode {
                next = Some(n);
            }
            // An assistive invocation has no matching physical key-up. Both
            // it and explicit latch mode support building a chord one key at a time.
            let assistive = !response.clicked_by(egui::PointerButton::Primary) && !activate;
            if response.clicked() && (self.latch_mode || assistive) && playable {
                let held = &mut self.latched[usize::from(n)];
                *held = !*held;
                midi.state.screen_note(n, *held);
            }
            let fill = if active {
                LILAC
            } else if black {
                INK
            } else {
                TEXT
            };
            ui.painter().rect_filled(r, 3, fill);
            if response.has_focus() {
                ui.painter().rect_stroke(
                    r.shrink(2.0),
                    2,
                    Stroke::new(2.0, if black { TEXT } else { INK }),
                    StrokeKind::Inside,
                );
            }
            if n % OCTAVE == 0 || active {
                ui.painter().text(
                    r.center_bottom() - vec2(0.0, 5.0),
                    Align2::CENTER_BOTTOM,
                    label,
                    FontId::monospace(11.0),
                    if black && !active { MUTED } else { INK },
                );
            }
        }
        if !playable {
            self.release(midi);
        }
        if !focused || !playable {
            next = None;
        }
        if next != self.previous {
            if let Some(n) = self.previous {
                midi.state.screen_note(n, self.latched[usize::from(n)]);
            }
            if let Some(n) = next {
                midi.state.screen_note(n, true);
            }
            self.previous = next;
        }
    }
}
