use super::{clipped, draw_mascot, fill, put, rect, Colors, Dialog, Palette, BRAND_LABEL};
use crate::{
    app::Action,
    appearance::{Editor, Setting, BUTTONS, FOCUS_COUNT},
    config::{Config, Theme},
    layout::{Line, MASCOT_HEADER_ROWS},
    syntax::config_spans,
};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    widgets::{Block, Widget},
};
use unicode_width::UnicodeWidthChar;
use unicode_width::UnicodeWidthStr;

pub(super) fn draw(dialog: &mut Dialog<'_>, editor: &mut Editor) {
    let width = usize::from(dialog.area.width);
    let height = usize::from(dialog.area.height);
    let buttons_inline = width >= 36 && height >= 6;
    let hint_row = buttons_inline.then_some(height.saturating_sub(2));
    let preview_side = width >= 64 && height >= 10;
    let stacked_height = match height {
        16.. if !preview_side && buttons_inline => 7,
        12.. if !preview_side && buttons_inline => 5,
        _ => 0,
    };
    let first = usize::from(height > 1);
    let end = hint_row.unwrap_or(height) - stacked_height;
    let visible = end - first;
    let count = if buttons_inline {
        Setting::ALL.len()
    } else {
        FOCUS_COUNT
    };
    let focus = editor.focus.min(count - 1);
    editor.offset = editor
        .offset
        .clamp((focus + 1).saturating_sub(visible), focus)
        .min(count.saturating_sub(visible));

    if first > 0 {
        // A labelled cue replaces lone arrows when the settings overflow.
        let next = editor.offset + visible;
        let (up, down) = (editor.offset > 0, next < count);
        let aside = match (up, down) {
            (true, true) => "↑↓ more",
            (true, false) => "↑ more",
            (false, true) => "↓ more",
            (false, false) => "",
        };
        if let Some(x) = dialog.title_aside("Appearance", aside) {
            if up {
                dialog.hit(x, 0, 1, Action::AppearanceFocus(editor.offset - 1));
            }
            if down {
                let arrow = x + usize::from(up) * '↑'.width().unwrap_or(1);
                dialog.hit(arrow, 0, 1, Action::AppearanceFocus(next));
                dialog.hit(arrow + 2, 0, 4, Action::AppearanceFocus(next));
            }
        }
    }
    let row_width = if preview_side { 33 } else { width };
    for (row, index) in (editor.offset..count).take(visible).enumerate() {
        let y = first + row;
        let style = if index == editor.focus {
            dialog.palette.selected
        } else {
            Style::default()
        };
        if index == editor.focus {
            fill(
                dialog.buffer,
                rect(
                    dialog.area.x.into(),
                    usize::from(dialog.area.y) + y,
                    row_width,
                    1,
                ),
                dialog.palette.panel.patch(style),
            );
        }
        if let Some(setting) = Setting::ALL.get(index) {
            setting_row(dialog, editor, *setting, index, y, row_width, style);
        } else {
            let button = index - Setting::ALL.len();
            let x = usize::from(width > 2);
            dialog.text(x, y, &clipped(BUTTONS[button], width - x), style);
            dialog.hit(0, y, width, Action::AppearanceFinish(button));
        }
    }

    if preview_side || stacked_height > 0 {
        let (x, y, w, h) = if preview_side {
            (35, 1, width - 36, height - 3)
        } else {
            let w = (width - 2).min(42);
            ((width - w) / 2, end, w, stacked_height)
        };
        preview(
            dialog.buffer,
            rect(
                usize::from(dialog.area.x) + x,
                usize::from(dialog.area.y) + y,
                w,
                h,
            ),
            &editor.draft,
        );
    }

    if let Some(y) = hint_row {
        let button = editor.focus.checked_sub(Setting::ALL.len());
        let hint = match Setting::ALL.get(editor.focus) {
            Some(Setting::Theme | Setting::Accent | Setting::Syntax) => Theme::forced_monochrome()
                .unwrap_or_else(|| {
                    if editor.focus != 0 && editor.draft.theme == Theme::Mono {
                        "Applies with color themes"
                    } else {
                        "↑↓ Move   ←→ Change   Tab Next"
                    }
                }),
            Some(_) => "↑↓ Move   ←→ Change   Tab Next",
            None => match button {
                Some(0) => "Use these settings in this session",
                Some(1) => "Use these settings on future launches",
                _ => "Discard these changes",
            },
        };
        let (text, style) = editor
            .error
            .as_deref()
            .map_or((hint, dialog.palette.quiet), |error| {
                (error, dialog.palette.warning)
            });
        dialog.text(1, y, &clipped(text, width - 2), style);
        dialog.buttons(height - 1, &BUTTONS, button, None, Action::AppearanceFinish);
    }
}

fn setting_row(
    dialog: &mut Dialog<'_>,
    editor: &Editor,
    setting: Setting,
    index: usize,
    y: usize,
    width: usize,
    style: Style,
) {
    let value = setting.value(&editor.draft);
    let x = usize::from(width > 2);
    dialog.hit(0, y, width, Action::AppearanceChange(index, true));
    if width >= 28 {
        let arrows = if editor.focus == index {
            style
        } else {
            dialog.palette.quiet
        };
        let start = width - 15;
        dialog.text(x + 1, y, &clipped(setting.label(), start - x - 1), style);
        dialog.text(start, y, "‹", arrows);
        dialog.text(start + 2 + (10 - value.width()) / 2, y, value, style);
        dialog.text(width - 2, y, "›", arrows);
        dialog.hit(start - 1, y, 3, Action::AppearanceChange(index, false));
    } else {
        let value_width = value.width().min(width / 2);
        let value_x = width.saturating_sub(value_width + x);
        dialog.text(
            x,
            y,
            &clipped(setting.label(), value_x.saturating_sub(x + 1).max(1)),
            style,
        );
        if value_width > 0 {
            dialog.text(value_x, y, &clipped(value, value_width), style);
        }
    }
}

fn preview(buffer: &mut Buffer, area: Rect, config: &Config) {
    let palette = Palette::new(config.theme, config.accent);
    let frame = Block::bordered()
        .title(" Live preview ")
        .title_style(palette.accent)
        .border_style(palette.bar.patch(palette.quiet));
    let content = frame.inner(area);
    fill(buffer, area, palette.base);
    frame.render(area, buffer);
    let x = usize::from(content.x);
    let mut y = usize::from(content.y);
    let width = usize::from(content.width);
    let header = if config.mascot && content.height >= 6 {
        MASCOT_HEADER_ROWS
    } else {
        1
    };
    fill(buffer, rect(x, y, width, header), palette.bar);
    let brand = put(
        buffer,
        x,
        y + header / 2,
        width,
        BRAND_LABEL,
        palette.bar.patch(palette.accent),
    );
    if header == MASCOT_HEADER_ROWS {
        draw_mascot(buffer, x + brand, y, &palette);
    } else if config.mascot {
        put(
            buffer,
            x + brand,
            y,
            width - brand,
            "▄█▀█▀▄",
            palette.bar.fg(palette.brand_mark),
        );
    }
    y += header;
    let gutter = if config.line_numbers { 4 } else { 1 };
    let cells = width - gutter;
    let lines = [
        "[editor]",
        "name = \"Ferlie appearance preview sample\"",
        "tab_size = 4 # spaces",
    ];
    let first = usize::from(content.height <= 3);
    for (index, text) in lines.into_iter().enumerate().skip(first) {
        let active = index == 1;
        let style = if active && config.highlight_line {
            palette.current
        } else {
            palette.base
        };
        let syntax = if config.syntax && !matches!(palette.colors, Colors::Mono) {
            config_spans(text, palette.light)
        } else {
            Vec::new()
        };
        let line = Line::new(
            text.into(),
            0,
            text.len(),
            config.tab_size,
            config.word_wrap.then_some(cells),
        );
        for part in 0..line.parts() {
            if y >= usize::from(content.bottom()) {
                return;
            }
            fill(buffer, rect(x, y, width, 1), style);
            if config.line_numbers {
                let number = if part == 0 {
                    (index + 1 - first).to_string()
                } else {
                    "↳".into()
                };
                let ink = if active && part == 0 {
                    palette.accent
                } else {
                    palette.quiet
                };
                put(buffer, x + 1, y, 1, &number, style.patch(ink));
            }
            for glyph in line.glyphs(part).take_while(|glyph| glyph.x < cells) {
                let mut ink = style;
                if let Some((_, color)) =
                    syntax.iter().find(|(range, _)| range.contains(&glyph.byte))
                {
                    ink = ink.fg(palette.colors.syntax(*color));
                }
                if active && (8..14).contains(&glyph.byte) {
                    ink = ink.patch(palette.selected);
                }
                put(
                    buffer,
                    x + gutter + glyph.x,
                    y,
                    glyph.width,
                    glyph.text,
                    ink,
                );
            }
            if line.unwrapped() && text.len() > cells {
                put(buffer, x + width - 1, y, 1, "›", style.patch(palette.quiet));
            }
            y += 1;
        }
    }
}
