//! Índice do Markdown: layout estilizado do editor, ações da toolbar e prévia.
//! 1. md_layout (editor)  2. wrap_markers/prefix_line  3. inline_runs/render_markdown
use eframe::egui::{self, Color32, FontId, RichText};

use crate::theme::*;


fn marker_job(job: &mut egui::text::LayoutJob, text: &str, hide: bool, base: &FontId) {
    if hide {
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: FontId::proportional(0.6),
                color: egui::Color32::TRANSPARENT,
                ..Default::default()
            },
        );
    } else {
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: base.clone(),
                color: overlay(),
                ..Default::default()
            },
        );
    }
}

fn push_span(
    job: &mut egui::text::LayoutJob,
    buffer: &mut String,
    bold: bool,
    italic: bool,
    strike: bool,
    underline: bool,
    code: bool,
    base: &FontId,
    size: f32,
    color: Color32,
    mono: &FontId,
) {
    if buffer.is_empty() {
        return;
    }
    let font = if code {
        mono.clone()
    } else if bold {
        crate::theme::bold(size)
    } else {
        base.clone()
    };
    job.append(
        buffer,
        0.0,
        egui::TextFormat {
            font_id: font,
            color: if code { teal() } else { color },
            italics: italic,
            strikethrough: egui::Stroke::new(if strike { 1.2 } else { 0.0 }, subtext()),
            underline: egui::Stroke::new(if underline { 1.2 } else { 0.0 }, subtext()),
            background: if code { surface0() } else { Color32::TRANSPARENT },
            ..Default::default()
        },
    );
    buffer.clear();
}

#[allow(clippy::too_many_arguments)]
fn inline_job(
    job: &mut egui::text::LayoutJob,
    text: &str,
    hide: bool,
    base: &FontId,
    mono: &FontId,
    size: f32,
    color: Color32,
) {
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0usize;
    let mut bold = false;
    let mut italic = false;
    let mut strike = false;
    let mut underline = false;
    let mut code = false;
    let mut buffer = String::new();
    while index < chars.len() {
        let ch = chars[index];
        let rest: String = chars[index..chars.len().min(index + 4)].iter().collect();
        if ch == '!' && chars.get(index + 1) == Some(&'[') {
            let mut close = index + 2;
            while close < chars.len() && chars[close] != ']' {
                close += 1;
            }
            if close + 1 < chars.len() && chars[close] == ']' && chars[close + 1] == '(' {
                let mut end = close + 2;
                let mut depth = 1usize;
                while end < chars.len() {
                    match chars[end] {
                        '(' => depth += 1,
                        ')' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    end += 1;
                }
                if end < chars.len() {
                    push_span(
                        job, &mut buffer, bold, italic, strike, underline, code, base, size, color,
                        mono,
                    );
                    let span: String = chars[index..=end].iter().collect();
                    marker_job(job, &span, hide, base);
                    index = end + 1;
                    continue;
                }
            }
        }
        if rest.starts_with("**") {
            push_span(
                job, &mut buffer, bold, italic, strike, underline, code, base, size, color, mono,
            );
            bold = !bold;
            marker_job(job, "**", hide, base);
            index += 2;
            continue;
        }
        if rest.starts_with("~~") {
            push_span(
                job, &mut buffer, bold, italic, strike, underline, code, base, size, color, mono,
            );
            strike = !strike;
            marker_job(job, "~~", hide, base);
            index += 2;
            continue;
        }
        if rest.starts_with("<u>") {
            push_span(
                job, &mut buffer, bold, italic, strike, underline, code, base, size, color, mono,
            );
            underline = true;
            marker_job(job, "<u>", hide, base);
            index += 3;
            continue;
        }
        if rest.starts_with("</u>") {
            push_span(
                job, &mut buffer, bold, italic, strike, underline, code, base, size, color, mono,
            );
            underline = false;
            marker_job(job, "</u>", hide, base);
            index += 4;
            continue;
        }
        match ch {
            '`' => {
                push_span(
                    job, &mut buffer, bold, italic, strike, underline, code, base, size, color,
                    mono,
                );
                code = !code;
                marker_job(job, "`", hide, base);
                index += 1;
            }
            '*' => {
                push_span(
                    job, &mut buffer, bold, italic, strike, underline, code, base, size, color,
                    mono,
                );
                italic = !italic;
                marker_job(job, "*", hide, base);
                index += 1;
            }
            _ => {
                buffer.push(ch);
                index += 1;
            }
        }
    }
    push_span(
        job, &mut buffer, bold, italic, strike, underline, code, base, size, color, mono,
    );
}

pub fn md_layout(ui: &egui::Ui, text: &str, wrap: f32, hide_markers: bool) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap;
    let marker = if hide_markers { egui::Color32::TRANSPARENT } else { overlay() };
    let base = FontId::proportional(fs(14.0));
    let mono = FontId::monospace(12.5);
    let mut code = false;
    for raw in text.split('\n') {
        let stars = raw.len() - raw.trim_start_matches('*').len();
        let core = &raw[stars..];
        let line = if stars > 0 && core.trim_start().starts_with('#') {
            marker_job(&mut job, &raw[..stars], hide_markers, &base);
            core
        } else {
            raw
        };
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            code = !code;
            job.append(
                line,
                0.0,
                egui::TextFormat {
                    font_id: mono.clone(),
                    color: marker,
                    ..Default::default()
                },
            );
        } else if code {
            job.append(
                line,
                0.0,
                egui::TextFormat {
                    font_id: mono.clone(),
                    color: teal(),
                    background: crust(),
                    ..Default::default()
                },
            );
        } else if let Some(rest) = line.strip_prefix("### ") {
            job.append(
                "### ",
                0.0,
                egui::TextFormat {
                    font_id: FontId::proportional(fs(10.0)),
                    color: marker,
                    ..Default::default()
                },
            );
            inline_job(&mut job, rest, hide_markers, &bold(14.0), &mono, 14.0, mauve());
            job.append(
                "",
                0.0,
                egui::TextFormat {
                    font_id: bold(14.0),
                    color: mauve(),
                    ..Default::default()
                },
            );
        } else if let Some(rest) = line.strip_prefix("## ") {
            job.append(
                "## ",
                0.0,
                egui::TextFormat {
                    font_id: FontId::proportional(fs(10.0)),
                    color: marker,
                    ..Default::default()
                },
            );
            inline_job(&mut job, rest, hide_markers, &bold(17.0), &mono, 17.0, ink());
        } else if let Some(rest) = line.strip_prefix("# ") {
            job.append(
                "# ",
                0.0,
                egui::TextFormat {
                    font_id: FontId::proportional(fs(10.0)),
                    color: marker,
                    ..Default::default()
                },
            );
            inline_job(&mut job, rest, hide_markers, &bold(20.0), &mono, 20.0, ink());
        } else if let Some(rest) = line.strip_prefix("> ") {
            job.append(
                "> ",
                0.0,
                egui::TextFormat {
                    font_id: base.clone(),
                    color: mauve(),
                    ..Default::default()
                },
            );
            inline_job(&mut job, rest, hide_markers, &base, &mono, 13.0, mauve());
        } else if trimmed.starts_with("- [ ] ") || trimmed.starts_with("- [x] ") {
            let marker_end = line.find("] ").map(|i| i + 2).unwrap_or(line.len());
            job.append(
                &line[..marker_end],
                0.0,
                egui::TextFormat {
                    font_id: mono.clone(),
                    color: green(),
                    ..Default::default()
                },
            );
            inline_job(&mut job, &line[marker_end..], hide_markers, &base, &mono, 13.0, ink());
        } else if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            job.append(
                if hide_markers { "• " } else { "- " },
                0.0,
                egui::TextFormat {
                    font_id: base.clone(),
                    color: mauve(),
                    ..Default::default()
                },
            );
            inline_job(&mut job, rest, hide_markers, &base, &mono, 13.0, ink());
        } else if let Some(rest) = line
            .strip_prefix("1. ")
            .or_else(|| line.strip_prefix("2. "))
            .or_else(|| line.strip_prefix("3. "))
        {
            let marker = &line[..line.len() - rest.len()];
            job.append(
                marker,
                0.0,
                egui::TextFormat {
                    font_id: base.clone(),
                    color: mauve(),
                    ..Default::default()
                },
            );
            inline_job(&mut job, rest, hide_markers, &base, &mono, 13.0, ink());
        } else if line.is_empty() {
            job.append(
                " ",
                0.0,
                egui::TextFormat {
                    font_id: base.clone(),
                    color: ink(),
                    ..Default::default()
                },
            );
        } else {
            inline_job(&mut job, line, hide_markers, &base, &mono, 13.0, ink());
        }
        job.append(
            "\n",
            0.0,
            egui::TextFormat {
                font_id: base.clone(),
                color: ink(),
                ..Default::default()
            },
        );
    }
    ui.ctx().fonts_mut(|fonts| fonts.layout_job(job))
}

pub fn wrap_markers(body: &str, sel: (usize, usize), before: &str, after: &str) -> String {
    let chars: Vec<char> = body.chars().collect();
    let a = sel.0.min(chars.len());
    let b = sel.1.min(chars.len()).max(a);
    let mut out: String = chars[..a].iter().collect();
    out.push_str(before);
    out.extend(&chars[a..b]);
    out.push_str(after);
    out.extend(&chars[b..]);
    out
}

pub fn prefix_line(body: &str, sel: (usize, usize), prefix: &str) -> String {
    let chars: Vec<char> = body.chars().collect();
    let mut start = sel.0.min(chars.len());
    while start > 0 && chars[start - 1] != '\n' {
        start -= 1;
    }
    let mut out: String = chars[..start].iter().collect();
    out.push_str(prefix);
    out.extend(&chars[start..]);
    out
}

// ---------------------------------------------------------------- imagens

/// Referências `![alt](src)` encontradas no texto, com os limites em bytes.

pub fn leading_image(text: &str) -> Option<(String, String, usize, usize)> {
    let trimmed = text.trim_start();
    if !trimmed.starts_with("![") {
        return None;
    }
    image_refs(text).into_iter().next()
}

pub fn image_refs(text: &str) -> Vec<(String, String, usize, usize)> {
    let bytes = text.as_bytes();
    let mut refs = Vec::new();
    let mut index = 0usize;
    while index + 1 < bytes.len() {
        if bytes[index] == b'!' && bytes[index + 1] == b'[' {
            let alt_start = index + 2;
            let mut close = alt_start;
            while close < bytes.len() && bytes[close] != b']' {
                close += 1;
            }
            if close + 1 < bytes.len() && bytes[close] == b']' && bytes[close + 1] == b'(' {
                let src_start = close + 2;
                let mut depth = 1usize;
                let mut end = src_start;
                while end < bytes.len() {
                    match bytes[end] {
                        b'(' => depth += 1,
                        b')' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    end += 1;
                }
                if end < bytes.len() {
                    refs.push((
                        text[alt_start..close].to_string(),
                        text[src_start..end].to_string(),
                        index,
                        end + 1,
                    ));
                    index = end + 1;
                    continue;
                }
            }
        }
        index += 1;
    }
    refs
}

pub fn strip_images(text: &str) -> String {
    let refs = image_refs(text);
    if refs.is_empty() {
        return text.to_string();
    }
    let mut out = String::new();
    let mut cursor = 0usize;
    for (_, _, start, end) in refs {
        out.push_str(&text[cursor..start]);
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    out
}

// ---------------------------------------------------------------- preview

pub fn inline_runs(ui: &mut egui::Ui, text: &str, size: f32, color: Color32) {
    let mut bold = false;
    let mut code = false;
    let mut italic = false;
    let mut buffer = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                push_run(ui, &mut buffer, size, color, bold, italic, code);
                bold = !bold;
            }
            '`' => {
                push_run(ui, &mut buffer, size, color, bold, italic, code);
                code = !code;
            }
            '*' => {
                push_run(ui, &mut buffer, size, color, bold, italic, code);
                italic = !italic;
            }
            _ => buffer.push(ch),
        }
    }
    push_run(ui, &mut buffer, size, color, bold, italic, code);
}

pub fn push_run(
    ui: &mut egui::Ui,
    buffer: &mut String,
    size: f32,
    color: Color32,
    bold: bool,
    italic: bool,
    code: bool,
) {
    if buffer.is_empty() {
        return;
    }
    let mut text = RichText::new(buffer.as_str()).size(size).color(color);
    if bold {
        text = text.strong();
    }
    if italic {
        text = text.italics();
    }
    if code {
        text = text.monospace().background_color(surface0());
    }
    ui.label(text);
    buffer.clear();
}

pub fn render_markdown(ui: &mut egui::Ui, markdown: &str) {
    let mut code_block = false;
    for line in markdown.lines() {
        let trimmed = line.trim_end();
        if trimmed.starts_with("```") {
            code_block = !code_block;
            continue;
        }
        if code_block {
            ui.label(
                RichText::new(trimmed)
                    .monospace()
                    .size(fs(12.0))
                    .color(ink())
                    .background_color(crust()),
            );
            continue;
        }
        if trimmed.trim().is_empty() {
            ui.add_space(6.0);
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("### ") {
            ui.label(RichText::new(rest).size(fs(15.0)).strong().color(mauve()));
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("## ") {
            ui.label(RichText::new(rest).size(fs(18.0)).strong().color(ink()));
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            ui.label(RichText::new(rest).size(fs(22.0)).strong().color(ink()));
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("> ") {
            ui.horizontal(|ui| {
                ui.painter().vline(
                    ui.cursor().left(),
                    ui.cursor().top()..=ui.cursor().bottom(),
                    (2.0, surface1()),
                );
                ui.add_space(6.0);
                ui.label(RichText::new(rest).italics().color(subtext()));
            });
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
            ui.horizontal(|ui| {
                ui.label(RichText::new("☐").color(overlay()));
                inline_runs(ui, rest, 13.0, ink());
            });
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- [x] ").or_else(|| trimmed.strip_prefix("- [X] ")) {
            ui.horizontal(|ui| {
                ui.label(RichText::new("☑").color(green()));
                ui.label(RichText::new(rest).size(fs(13.0)).strikethrough().color(overlay()));
            });
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
        {
            ui.horizontal(|ui| {
                ui.label(RichText::new("•").color(mauve()));
                inline_runs(ui, rest, 13.0, ink());
            });
            continue;
        }
        if trimmed == "---" || trimmed == "***" {
            ui.separator();
            continue;
        }
        ui.horizontal_wrapped(|ui| inline_runs(ui, trimmed, 13.0, ink()));
    }
}

