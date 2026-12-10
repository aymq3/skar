use crate::config::{WidgetConfig, WidgetTodo};
use crate::hud::{icons::Icon, widgets};
use crate::theme::{font_medium, rich_medium, rich_semibold, ThemePalette};
use chrono::{Local, Utc};
use egui::{Align, DragValue, Key, Layout, ScrollArea, TextEdit, TextWrapMode, Ui};
use std::time::Duration;

pub(super) fn clock(ui: &mut Ui, pal: &ThemePalette, us_date_format: bool) {
    let now = Local::now();
    ui.label(rich_medium("Local clock", 11.0, pal.text_secondary));
    ui.label(rich_semibold(
        now.format("%H:%M:%S").to_string(),
        30.0,
        pal.text_primary,
    ));
    let date_format = if us_date_format {
        "%a, %b %-d"
    } else {
        "%a, %-d %b"
    };
    ui.label(rich_medium(
        now.format(date_format).to_string(),
        11.0,
        pal.text_secondary,
    ));
    ui.ctx().request_repaint_after(Duration::from_secs(1));
}

pub(super) fn world_clock(ui: &mut Ui, pal: &ThemePalette, config: &mut WidgetConfig) -> bool {
    let mut changed = false;
    let offset = config.world_clock_offset_minutes.clamp(-720, 840);
    let now = Utc::now() + chrono::Duration::minutes(i64::from(offset));
    ui.label(rich_medium("World clock", 11.0, pal.text_secondary));
    ui.horizontal(|ui| {
        ui.label(rich_semibold(
            now.format("%H:%M").to_string(),
            30.0,
            pal.text_primary,
        ));
        ui.label(rich_medium(
            now.format("%a, %-d %b").to_string(),
            10.0,
            pal.text_secondary,
        ));
    });
    ui.horizontal(|ui| {
        changed |= ui
            .add(
                TextEdit::singleline(&mut config.world_clock_label)
                    .hint_text("City label")
                    .char_limit(30)
                    .font(font_medium(11.0))
                    .desired_width((ui.available_width() - 84.0).max(38.0)),
            )
            .on_hover_text("Name this clock")
            .changed();
        changed |= ui
            .add(
                DragValue::new(&mut config.world_clock_offset_minutes)
                    .range(-720..=840)
                    .speed(15.0)
                    .custom_formatter(|minutes, _| format_utc_offset(minutes as i32))
                    .custom_parser(parse_utc_offset)
                    .update_while_editing(false),
            )
            .on_hover_text("Drag to adjust the fixed UTC offset or click to enter ±HH:MM")
            .changed();
    });
    ui.ctx().request_repaint_after(Duration::from_secs(1));
    changed
}

fn format_utc_offset(minutes: i32) -> String {
    let magnitude = minutes.unsigned_abs();
    let sign = if minutes < 0 { '-' } else { '+' };
    format!("UTC{sign}{:02}:{:02}", magnitude / 60, magnitude % 60)
}

fn parse_utc_offset(text: &str) -> Option<f64> {
    let text = text.trim().trim_start_matches("UTC").trim();
    let is_negative = text.starts_with(['-', '−']);
    let text = text.trim_start_matches(['+', '-', '−']);
    let (hours, minutes) = text.split_once(':').unwrap_or((text, "0"));
    let hours = hours.parse::<u32>().ok()?;
    let minutes = minutes.parse::<u32>().ok()?;
    if hours > 14 || minutes >= 60 {
        return None;
    }
    let magnitude = f64::from(hours * 60 + minutes);
    Some(if is_negative { -magnitude } else { magnitude })
}

#[derive(Default)]
pub(super) struct Calculator {
    expression: String,
}

pub(super) fn calculator(ui: &mut Ui, pal: &ThemePalette, calculator: &mut Calculator) {
    ui.label(rich_medium("Calculator", 11.0, pal.text_secondary));
    ui.add(
        TextEdit::singleline(&mut calculator.expression)
            .hint_text("Enter an expression")
            .font(font_medium(12.0))
            .char_limit(120)
            .desired_width(ui.available_width()),
    );

    let expression = calculator.expression.trim();
    let result = if expression.is_empty() {
        Ok(0.0)
    } else {
        evaluate(expression)
    };
    match result {
        Ok(value) => {
            let result = format_result(value);
            ui.horizontal(|ui| {
                let result_width = ui.available_width() - 28.0;
                let size = (result_width / (result.len() as f32 * 0.63)).clamp(12.0, 30.0);
                ui.add(egui::Label::new(rich_semibold(&result, size, pal.text_primary)).truncate());
                if !expression.is_empty() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_btn(
                            ui,
                            Icon::Copy,
                            21.0,
                            pal.surface_hover,
                            pal.text_secondary,
                            "Copy result",
                        )
                        .clicked()
                        {
                            ui.ctx().copy_text(result);
                        }
                    });
                }
            });
        }
        Err(message) => {
            ui.label(rich_medium(message, 11.0, pal.danger));
        }
    }
}

fn format_result(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    if !(1e-7..1e9).contains(&value.abs()) {
        let scientific = format!("{value:.8e}");
        let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
        return format!(
            "{}e{exponent}",
            mantissa.trim_end_matches('0').trim_end_matches('.')
        );
    }
    format!("{value:.10}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}

fn evaluate(expression: &str) -> Result<f64, &'static str> {
    let expression = expression
        .replace('×', "*")
        .replace('÷', "/")
        .replace('−', "-");
    let mut parser = Expression(expression.as_bytes());
    let result = parser.sum()?;
    if parser.next().is_some() {
        return Err("Invalid expression");
    }
    finite_result(result)
}

struct Expression<'a>(&'a [u8]);

impl Expression<'_> {
    fn next(&mut self) -> Option<u8> {
        self.0 = self.0.trim_ascii_start();
        self.0.first().copied()
    }

    fn eat(&mut self, symbol: u8) -> bool {
        if self.next() == Some(symbol) {
            self.0 = &self.0[1..];
            true
        } else {
            false
        }
    }

    fn sum(&mut self) -> Result<f64, &'static str> {
        let mut value = self.product()?;
        loop {
            if self.eat(b'+') {
                value = finite_result(value + self.product()?)?;
            } else if self.eat(b'-') {
                value = finite_result(value - self.product()?)?;
            } else {
                return Ok(value);
            }
        }
    }

    fn product(&mut self) -> Result<f64, &'static str> {
        let mut value = self.factor()?;
        loop {
            if self.eat(b'*') {
                value = finite_result(value * self.factor()?)?;
            } else if self.eat(b'/') {
                let divisor = self.factor()?;
                if divisor == 0.0 {
                    return Err("Cannot divide by zero");
                }
                value = finite_result(value / divisor)?;
            } else {
                return Ok(value);
            }
        }
    }

    fn factor(&mut self) -> Result<f64, &'static str> {
        if self.eat(b'+') {
            return self.factor();
        }
        if self.eat(b'-') {
            return Ok(-self.factor()?);
        }
        if self.eat(b'(') {
            let value = self.sum()?;
            return if self.eat(b')') {
                Ok(value)
            } else {
                Err("Missing closing parenthesis")
            };
        }

        let mut length = self
            .0
            .iter()
            .take_while(|byte| matches!(byte, b'0'..=b'9' | b'.'))
            .count();
        if length > 0 && matches!(self.0.get(length), Some(b'e' | b'E')) {
            length += 1;
            if matches!(self.0.get(length), Some(b'+' | b'-')) {
                length += 1;
            }
            length += self.0[length..]
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
        }
        let (number, remaining) = self.0.split_at(length);
        self.0 = remaining;
        let value = std::str::from_utf8(number)
            .ok()
            .and_then(|number| number.parse().ok());
        finite_result(value.ok_or("Invalid expression")?)
    }
}

fn finite_result(value: f64) -> Result<f64, &'static str> {
    value
        .is_finite()
        .then_some(value)
        .ok_or("Result is out of range")
}

pub(super) fn todo(ui: &mut Ui, pal: &ThemePalette, config: &mut WidgetConfig) -> bool {
    let mut changed = false;
    let pending = config.todo.iter().filter(|task| !task.done).count();
    ui.horizontal(|ui| {
        ui.label(rich_medium("To-do", 11.0, pal.text_secondary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(rich_medium(
                format!("{pending} open"),
                10.0,
                pal.text_secondary,
            ));
        });
    });

    let draft_id = ui.make_persistent_id("todo-draft");
    let mut draft = ui.data_mut(|data| data.get_temp::<String>(draft_id).unwrap_or_default());
    ui.horizontal(|ui| {
        let input = ui.add(
            TextEdit::singleline(&mut draft)
                .hint_text("Add a task")
                .font(font_medium(11.0))
                .char_limit(240)
                .desired_width((ui.available_width() - 37.0).max(40.0)),
        );
        let enter = input.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        let add = widgets::icon_btn(
            ui,
            Icon::Plus,
            21.0,
            pal.surface_hover,
            pal.text_primary,
            "Add task",
        )
        .clicked();
        if (enter || add) && !draft.trim().is_empty() {
            config.todo.push(WidgetTodo {
                text: draft.trim().to_owned(),
                done: false,
            });
            draft.clear();
            changed = true;
            input.request_focus();
        }
    });
    ui.data_mut(|data| data.insert_temp(draft_id, draft));

    let mut remove = None;
    ScrollArea::vertical()
        .max_height(ui.available_height())
        .min_scrolled_height(0.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
            for (index, task) in config.todo.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let label = if task.done {
                        rich_medium(&task.text, 11.0, pal.text_secondary).strikethrough()
                    } else {
                        rich_medium(&task.text, 11.0, pal.text_primary)
                    };
                    ui.allocate_ui_with_layout(
                        egui::vec2((ui.available_width() - 24.0).max(20.0), 16.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            changed |= ui
                                .checkbox(&mut task.done, label)
                                .on_hover_text(&task.text)
                                .changed();
                        },
                    );
                    if widgets::icon_btn(
                        ui,
                        Icon::Trash,
                        16.0,
                        pal.surface_hover,
                        pal.text_secondary,
                        "Delete task",
                    )
                    .clicked()
                    {
                        remove = Some(index);
                    }
                });
            }
        });
    if let Some(index) = remove {
        config.todo.remove(index);
        changed = true;
    }
    changed
}
