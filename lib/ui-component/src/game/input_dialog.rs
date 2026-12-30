use super::panel::{self, Press};
use crate::Window;
use crate::helper::dialog_container::DialogContainer;
use crate::hud::style;
use nostalre_ui::frame::{ButtonTextures, TextInputBg, UiFrame, WidgetId, WindowOrder};
use nostalre_ui::rect::Rect;
use nostalre_ui::text_input::TextInput;

pub const OK_BTN: ButtonTextures = ButtonTextures {
    normal: nostalre_resources::ui::BTN_OK,
    hover: nostalre_resources::ui::BTN_OK_A,
    pressed: nostalre_resources::ui::BTN_OK_B,
};
pub const CANCEL_BTN: ButtonTextures = ButtonTextures {
    normal: nostalre_resources::ui::BTN_CANCEL,
    hover: nostalre_resources::ui::BTN_CANCEL_A,
    pressed: nostalre_resources::ui::BTN_CANCEL_B,
};

const FALLBACK_BTN_W: f32 = 42.0;
const FALLBACK_BTN_H: f32 = 20.0;
const DIALOG_W: f32 = 220.0;
const DIALOG_H: f32 = 55.0;
const PADDING: f32 = 4.0;
const PADDING_X: f32 = 12.0;
const BTN_SPACING: f32 = 3.0;

const COUNT_W: f32 = 182.0;
const COUNT_H: f32 = 46.0;
const COUNT_MARGIN: f32 = 15.0;
const COUNT_NAME_Y: f32 = 6.0;
const COUNT_INPUT_Y: f32 = 22.0;
const COUNT_INPUT_W: f32 = 80.0;
const COUNT_INPUT_H: f32 = 16.0;
const COUNT_BTN_RIGHT: f32 = 55.0;
const COUNT_BTN_BOTTOM: f32 = 32.0;
/// The frame border; everything else starts below it, so a drag never lands on
/// the input or the button.
const COUNT_DRAG_H: f32 = 14.0;

/// The panel's buttons that step a number: one prompt is up at a time
const STEP_BASE_ID: u32 = 7300;
const STEPS: [(&str, i32); 4] = [("-10", -10), ("-1", -1), ("+1", 1), ("+10", 10)];
const ALL_ID: WidgetId = WidgetId(7304);
const PANEL_W: f32 = 460.0;
const FIELD_H: f32 = 44.0;
/// A text field, whose text is the small one
const TEXT_H: f32 = 24.0;
const STEP_W: f32 = 52.0;
const STEP_GAP: f32 = 8.0;
const UNDER: [f32; 4] = style::shade(0.45);
/// How far down the screen the panel starts: high enough that Android's keyboard leaves it in sight
const PANEL_TOP: f32 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputDialogResult {
    None,
    Submitted,
    Cancel,
}

pub enum InputDialogLayout {
    /// The quantity prompt every item move goes through: a fixed frame with the
    /// item name above the field and an OK button as the only way out.
    ItemCount { item_name: String },
    Text {
        label: Option<String>,
        show_cancel: bool,
    },
}

pub struct InputDialogConfig {
    pub layout: InputDialogLayout,
    pub escape_cancels: bool,
    pub default_value: String,
    pub max_len: usize,
    pub numeric_only: bool,
    pub max_value: Option<i32>,
}

pub struct InputDialog {
    pub has_grf_textures: bool,
    input: TextInput,
    btn_size: (f32, f32),
    is_item_count: bool,
    show_cancel: bool,
    escape_cancels: bool,
    label: Option<String>,
    max_value: Option<i32>,
    /// A number: the keys step it ([`InputDialog::step`])
    numeric: bool,
    /// The panel's number was tapped: it is typed, with the on-screen keyboard up
    editing: bool,
    base_id: WidgetId,
    container: DialogContainer,
}

const OFFSET_INPUT: u32 = 0;
const OFFSET_OK: u32 = 1;
const OFFSET_CANCEL: u32 = 2;
const OFFSET_WINDOW: u32 = 3;

impl InputDialog {
    pub fn new(config: InputDialogConfig, base_id: WidgetId) -> Self {
        let mut input =
            TextInput::new(config.max_len, false).with_numeric_only(config.numeric_only);
        input.text = config.default_value;
        input.select_all();
        let (is_item_count, label, show_cancel) = match config.layout {
            InputDialogLayout::ItemCount { item_name } => (true, Some(item_name), false),
            InputDialogLayout::Text { label, show_cancel } => (false, label, show_cancel),
        };
        Self {
            has_grf_textures: false,
            input,
            btn_size: (FALLBACK_BTN_W, FALLBACK_BTN_H),
            is_item_count,
            show_cancel,
            escape_cancels: config.escape_cancels,
            label,
            max_value: config.max_value,
            numeric: config.numeric_only,
            editing: false,
            base_id,
            container: DialogContainer::new(),
        }
    }

    pub fn init_container(&mut self, source: &DialogContainer) {
        self.has_grf_textures = source.has_grf_textures;
        self.container.copy_sizes_from(source);
    }

    pub fn value_str(&self) -> &str {
        &self.input.text
    }

    pub fn set_input_text(&mut self, text: &str) {
        self.input.text = text.to_string();
        self.input.select_all();
    }

    pub fn clear_input(&mut self) {
        self.input.text.clear();
        self.input.cursor_pos = 0;
        self.input.clear_selection();
    }

    pub fn value_i16(&self) -> Option<i16> {
        self.input.text.parse().ok()
    }

    pub fn value_i32(&self) -> Option<i32> {
        self.input.text.parse().ok()
    }

    pub fn win_id(&self) -> WidgetId {
        WidgetId(self.base_id.0 + OFFSET_WINDOW)
    }
    pub fn window_size(&self) -> (f32, f32) {
        if self.is_item_count {
            return (COUNT_W, COUNT_H);
        }
        let label_h = if self.label.is_some() { 18.0 } else { 0.0 };
        (DIALOG_W, DIALOG_H + label_h)
    }
    fn input_id(&self) -> WidgetId {
        WidgetId(self.base_id.0 + OFFSET_INPUT)
    }
    fn ok_id(&self) -> WidgetId {
        WidgetId(self.base_id.0 + OFFSET_OK)
    }
    fn cancel_id(&self) -> WidgetId {
        WidgetId(self.base_id.0 + OFFSET_CANCEL)
    }

    /// A number steps with the keys, a controller's D-pad: Up/Down by one, and Left/Right by ten while a
    /// controller is in use (from the keyboard they move the caret); never under 0 or over the most
    fn step(&mut self, ui: &UiFrame) {
        let c = &ui.ctx;
        let mut step = i32::from(c.key_up) - i32::from(c.key_down);
        if c.pad_labels {
            step += 10 * (i32::from(c.key_right) - i32::from(c.key_left));
        }
        self.add(step);
    }

    fn add(&mut self, step: i32) {
        if !self.numeric || step == 0 {
            return;
        }
        let value = self.value_i32().unwrap_or(0).saturating_add(step).max(0);
        let value = self.max_value.map_or(value, |max| value.min(max));
        self.set_input_text(&value.to_string());
    }

    fn clamp_to_max(&mut self) {
        let Some(max) = self.max_value else {
            return;
        };
        if self
            .input
            .text
            .parse::<i32>()
            .is_ok_and(|value| value > max)
        {
            self.set_input_text(&max.to_string());
        }
    }

    pub fn build(&mut self, ui: &mut UiFrame) -> InputDialogResult {
        if self.escape_cancels && ui.take_escape() {
            return InputDialogResult::Cancel;
        }
        if ui.ctx.frameless {
            return self.build_panel(ui);
        }
        // on top every frame: the id is reused, so a prompt opened again would come back where the last one was,
        // under a window clicked since, and take no clicks (a shop's or a vendor's list reaches the centre)
        ui.ensure_in_z_order_with(self.win_id(), WindowOrder::Foreground);
        ui.bring_to_front(self.win_id());

        let label_h = if self.label.is_some() {
            ui.atlas.line_height + PADDING
        } else {
            0.0
        };
        let (dw, dh) = if self.is_item_count {
            (COUNT_W, COUNT_H)
        } else {
            (DIALOG_W, DIALOG_H + label_h)
        };
        let title_bar_h = if self.is_item_count {
            COUNT_DRAG_H
        } else {
            PADDING * 2.0 + ui.atlas.line_height
        };
        let win = ui.window(self.win_id(), dw, dh, title_bar_h);
        ui.interact(self.win_id(), win);
        let dx = win.x;
        let dy = win.y;

        self.container.has_grf_textures = self.has_grf_textures;
        self.container
            .draw(&mut ui.draw_calls, dx, dy, dw, dh, [1.0, 1.0, 1.0, 1.0]);

        let text_color = self.container.text_color();
        let (btn_w, btn_h) = self.btn_size;

        let (input_rect, ok_rect, cancel_rect) = if self.is_item_count {
            if let Some(name) = &self.label {
                ui.text(
                    dx + COUNT_MARGIN,
                    dy + COUNT_NAME_Y + ui.atlas.line_height,
                    name,
                    text_color,
                );
            }
            (
                Rect::new(
                    dx + COUNT_MARGIN,
                    dy + COUNT_INPUT_Y,
                    COUNT_INPUT_W,
                    COUNT_INPUT_H,
                ),
                Rect::new(
                    dx + dw - COUNT_BTN_RIGHT,
                    dy + dh - COUNT_BTN_BOTTOM,
                    btn_w,
                    btn_h,
                ),
                None,
            )
        } else {
            let mut content_y = dy + PADDING + ui.atlas.line_height;
            if let Some(label) = &self.label {
                ui.text(dx + PADDING_X, content_y, label, text_color);
                content_y += label_h;
            }
            let cancel_space = if self.show_cancel {
                btn_w + BTN_SPACING
            } else {
                0.0
            };
            let input_w = dw - PADDING_X * 2.0 - btn_w - cancel_space - BTN_SPACING * 2.0;
            let btn_x = PADDING_X + dx + input_w + BTN_SPACING * 2.0;
            (
                Rect::new(dx + PADDING_X, content_y, input_w, 16.0),
                Rect::new(btn_x, content_y - 2.0, btn_w, btn_h),
                self.show_cancel
                    .then(|| Rect::new(btn_x + btn_w + BTN_SPACING, content_y - 2.0, btn_w, btn_h)),
            )
        };

        let input_bg = if self.has_grf_textures {
            TextInputBg::Gray
        } else {
            TextInputBg::Default
        };

        let input_id = self.input_id();
        let ok_id = self.ok_id();

        if ui.focused() != Some(input_id) {
            ui.set_focus(input_id);
        }

        self.step(ui);
        ui.text_input(input_id, input_rect, &mut self.input, input_bg);
        let ok = ui.button(ok_id, ok_rect, &OK_BTN, "OK");

        if let Some(cancel_rect) = cancel_rect {
            let cancel = ui.button(self.cancel_id(), cancel_rect, &CANCEL_BTN, "Cancel");
            if cancel.clicked() {
                return InputDialogResult::Cancel;
            }
        }

        if ok.clicked() || ui.ctx.key_enter {
            self.clamp_to_max();
            return InputDialogResult::Submitted;
        }

        InputDialogResult::None
    }
}

impl InputDialog {
    /// The panel's height on this screen: its top and how far it reaches
    pub(crate) fn panel_bottom(ui: &UiFrame) -> f32 {
        let rows = 2.0 * style::line(ui) + FIELD_H + panel::BAR_GAP + panel::BAR_H;
        (ui.ctx.screen_height * PANEL_TOP).floor() + rows + 10.0 + 2.0 * panel::PAD
    }

    /// The prompt as the frameless HUD draws it: what is asked, the field, and for a number the buttons that step
    /// it, so a controller or a thumb needs no keyboard
    fn build_panel(&mut self, ui: &mut UiFrame) -> InputDialogResult {
        let line = style::line(ui);
        let w = PANEL_W.min(panel::width(ui));
        let title = self.label.clone().unwrap_or_default();
        let title: Vec<String> = style::wrap_bold(ui, &title, w - 2.0 * panel::PAD)
            .into_iter()
            .take(2)
            .collect();
        let title_h = title.len() as f32 * line + 10.0;
        let h = 2.0 * panel::PAD + title_h + FIELD_H + panel::BAR_GAP + panel::BAR_H;
        let x = ((ui.ctx.screen_width - w) / 2.0).floor();
        let y = (ui.ctx.screen_height * PANEL_TOP).floor();
        // what is under it waits: a shop's lines beside the prompt are not to be read as its own
        let (sw, sh) = (ui.ctx.screen_width, ui.ctx.screen_height);
        style::fill(ui, Rect::new(0.0, 0.0, sw, sh), UNDER);
        let inner = panel::frame(ui, self.win_id(), Rect::new(x, y, w, h));
        ui.bring_to_front(self.win_id());

        for (i, row) in title.iter().enumerate() {
            let row = style::fit_bold(ui, row, inner.w);
            let baseline = style::baseline(ui, inner.y + i as f32 * line);
            style::text_bold(ui, inner.x, baseline, &row, style::TEXT);
        }
        let field = Rect::new(inner.x, inner.y + title_h, inner.w, FIELD_H);
        if self.numeric {
            self.step(ui);
            self.number_row(ui, field);
        } else {
            let id = self.input_id();
            if ui.focused() != Some(id) {
                ui.set_focus(id);
            }
            let field = Rect::new(field.x, field.y + (FIELD_H - TEXT_H) / 2.0, field.w, TEXT_H);
            ui.text_input(id, field, &mut self.input, TextInputBg::Default);
        }

        let bar = Rect::new(
            inner.x,
            inner.y + inner.h - panel::BAR_H,
            inner.w,
            panel::BAR_H,
        );
        let mut buttons = vec![panel::Button::new(self.ok_id(), Press::Confirm, "OK")];
        // an NPC's number has no way out: its script waits for one
        if self.is_item_count || self.show_cancel || self.escape_cancels {
            let cancel = panel::Button::new(self.cancel_id(), Press::Cancel, "Cancel");
            buttons.push(cancel);
        }
        match panel::bar(ui, bar, &buttons) {
            Some(1) => InputDialogResult::Cancel,
            pressed if pressed.is_some() || ui.ctx.key_enter => {
                self.clamp_to_max();
                InputDialogResult::Submitted
            }
            _ => InputDialogResult::None,
        }
    }

    /// The number between its step buttons, and "All" when there is a most. Typed digits go in as they come; the
    /// on-screen keyboard only comes up for a tap on the number
    fn number_row(&mut self, ui: &mut UiFrame, r: Rect) {
        let mut step = 0;
        let all_w = if self.max_value.is_some() {
            STEP_W + STEP_GAP
        } else {
            0.0
        };
        let pitch = STEP_W + STEP_GAP;
        let field = Rect::new(r.x + 2.0 * pitch, r.y, r.w - 4.0 * pitch - all_w, r.h);
        for (i, (label, by)) in STEPS.into_iter().enumerate() {
            let x = if i < 2 {
                r.x + i as f32 * pitch
            } else {
                field.x + field.w + STEP_GAP + (i - 2) as f32 * pitch
            };
            let b = panel::Button {
                id: WidgetId(STEP_BASE_ID + i as u32),
                press: None,
                label,
                picked: false,
                off: false,
            };
            if panel::button(ui, Rect::new(x, r.y, STEP_W, r.h), &b) {
                step = by;
            }
        }
        self.add(step);
        if let Some(max) = self.max_value {
            let b = panel::Button {
                id: ALL_ID,
                press: None,
                label: "All",
                picked: false,
                off: false,
            };
            if panel::button(ui, Rect::new(r.x + r.w - STEP_W, r.y, STEP_W, r.h), &b) {
                self.set_input_text(&max.to_string());
            }
        }

        let id = self.input_id();
        let resp = ui.interact(id, field);
        self.editing |= resp.clicked();
        if self.editing {
            ui.typing(resp.clicked());
            ui.typing_at(field);
        }
        ui.own_keys(id);
        self.input.process_keys(ui.ctx);
        style::slot(ui, field, resp.hovered() || self.editing);
        let text = style::fit_bold(ui, &self.input.text, field.w - 12.0);
        let w = style::measure_bold(ui, &text);
        let x = field.x + ((field.w - w) / 2.0).floor();
        let baseline = panel::row_baseline(ui, field);
        style::text_bold(ui, x, baseline, &text, style::TEXT);
    }
}

impl Window for InputDialog {
    fn has_grf_textures(&self) -> bool {
        self.has_grf_textures
    }
    fn set_has_grf_textures(&mut self, value: bool) {
        self.has_grf_textures = value;
    }

    fn set_texture_sizes(&mut self, size_fn: &dyn Fn(&str) -> Option<(u32, u32)>) {
        if let Some((w, h)) = size_fn(OK_BTN.normal) {
            self.btn_size = (w as f32, h as f32);
        }
        self.container.set_texture_sizes(size_fn);
    }

    fn grf_texture_paths() -> Vec<&'static str> {
        let mut paths = DialogContainer::grf_texture_paths();
        paths.extend_from_slice(&[
            OK_BTN.normal,
            OK_BTN.hover,
            OK_BTN.pressed,
            CANCEL_BTN.normal,
            CANCEL_BTN.hover,
            CANCEL_BTN.pressed,
        ]);
        paths
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use nostalre_ui::context::UiContext;
    use nostalre_ui::state::StateCache;
    use nostalre_ui::test_support::test_frame;

    fn make_dialog(default_value: &str, show_cancel: bool) -> InputDialog {
        InputDialog::new(
            InputDialogConfig {
                layout: InputDialogLayout::Text {
                    label: Some("How many?".to_string()),
                    show_cancel,
                },
                escape_cancels: true,
                default_value: default_value.to_string(),
                max_len: 6,
                numeric_only: true,
                max_value: Some(50),
            },
            WidgetId(900),
        )
    }

    #[test]
    fn a_prompt_stays_over_a_window_raised_since() {
        let mut dialog = make_dialog("5", true);
        let mut state = StateCache::new();
        let list = WidgetId(4242);
        // a vendor's list under the prompt, then clicked to the front while the prompt is open
        for raise_list in [false, true] {
            let mut ctx = UiContext::new(800.0, 600.0);
            let mut ui = test_frame(&mut ctx, &mut state);
            ui.window_at(list, 400.0, 300.0, 15.0, 200.0, 150.0);
            if raise_list {
                ui.bring_to_front(list);
            }
            dialog.build(&mut ui);
            assert_eq!(ui.get_z_order().last(), Some(&dialog.win_id()));
        }
    }

    #[test]
    fn enter_key_submits() {
        let mut dialog = make_dialog("5", true);
        let mut state = StateCache::new();
        let mut ctx = UiContext::new(800.0, 600.0);
        ctx.key_enter = true;
        let mut ui = test_frame(&mut ctx, &mut state);
        assert_eq!(dialog.build(&mut ui), InputDialogResult::Submitted);
        assert_eq!(dialog.value_str(), "5");
        assert_eq!(dialog.value_i16(), Some(5));
    }

    #[test]
    fn escape_key_cancels() {
        let mut dialog = make_dialog("10", true);
        let mut state = StateCache::new();
        let mut ctx = UiContext::new(800.0, 600.0);
        ctx.key_escape = true;
        let mut ui = test_frame(&mut ctx, &mut state);
        assert_eq!(dialog.build(&mut ui), InputDialogResult::Cancel);
    }

    #[test]
    fn no_input_returns_none() {
        let mut dialog = make_dialog("10", true);
        let mut state = StateCache::new();
        let mut ctx = UiContext::new(800.0, 600.0);
        let mut ui = test_frame(&mut ctx, &mut state);
        assert_eq!(dialog.build(&mut ui), InputDialogResult::None);
    }

    #[test]
    fn default_value_is_set() {
        let dialog = make_dialog("42", false);
        assert_eq!(dialog.value_str(), "42");
        assert_eq!(dialog.value_i16(), Some(42));
        assert_eq!(dialog.value_i32(), Some(42));
    }

    #[test]
    fn typing_replaces_prefilled_value() {
        let mut dialog = make_dialog("42", true);
        let mut state = StateCache::new();
        let mut ctx = UiContext::new(800.0, 600.0);
        {
            let mut ui = test_frame(&mut ctx, &mut state);
            dialog.build(&mut ui);
        }
        ctx.typed_chars = vec!['7'];
        let mut ui = test_frame(&mut ctx, &mut state);
        dialog.build(&mut ui);
        assert_eq!(dialog.value_str(), "7");
    }

    #[test]
    fn submitting_over_max_clamps_to_max() {
        let mut dialog = make_dialog("999", true);
        let mut state = StateCache::new();
        let mut ctx = UiContext::new(800.0, 600.0);
        ctx.key_enter = true;
        let mut ui = test_frame(&mut ctx, &mut state);
        assert_eq!(dialog.build(&mut ui), InputDialogResult::Submitted);
        assert_eq!(dialog.value_i16(), Some(50));
    }

    #[test]
    fn item_count_layout_has_one_button_at_the_official_spot() {
        let mut dialog = InputDialog::new(
            InputDialogConfig {
                layout: InputDialogLayout::ItemCount {
                    item_name: "Red Potion".to_string(),
                },
                escape_cancels: true,
                default_value: "10".to_string(),
                max_len: 6,
                numeric_only: true,
                max_value: Some(10),
            },
            WidgetId(910),
        );
        assert_eq!(dialog.window_size(), (COUNT_W, COUNT_H));

        let mut state = StateCache::new();
        let mut ctx = UiContext::new(800.0, 600.0);
        let win_x = ((800.0 - COUNT_W) / 2.0).floor();
        let win_y = ((600.0 - COUNT_H) / 2.0).floor();

        ctx.mouse_clicked = true;
        ctx.mouse_x = win_x + COUNT_W - COUNT_BTN_RIGHT + 1.0;
        ctx.mouse_y = win_y + COUNT_H - COUNT_BTN_BOTTOM + 1.0;
        {
            let mut ui = test_frame(&mut ctx, &mut state);
            assert_eq!(dialog.build(&mut ui), InputDialogResult::Submitted);
        }

        ctx.mouse_x = win_x + COUNT_W - COUNT_BTN_RIGHT + FALLBACK_BTN_W + BTN_SPACING + 1.0;
        let mut ui = test_frame(&mut ctx, &mut state);
        assert_eq!(dialog.build(&mut ui), InputDialogResult::None);
    }

    #[test]
    fn invalid_parse_returns_none() {
        let dialog = make_dialog("abc", false);
        assert_eq!(dialog.value_i16(), None);
        assert_eq!(dialog.value_i32(), None);
    }
}
