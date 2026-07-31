use crate::model::{Alignment, Cue, Project, RenderFrame, RenderItem, TranslationLayout};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Clone)]
struct Group {
    id: Uuid,
    start_ms: u64,
    end_ms: u64,
    lines: Vec<String>,
}

pub fn render_frame(project: &Project, timestamp_ms: u64) -> RenderFrame {
    let groups = groups(project);
    let active_index = active_index(&groups, timestamp_ms);
    let row_height = project.lyric_style.font_size * 1.3 + project.lyric_style.line_gap;
    let focus_y = project.canvas.height as f32 * project.lyric_style.focus_position;
    let positions = layout_positions(&groups, active_index, focus_y, row_height);
    let x = match project.lyric_style.alignment {
        Alignment::Left => project.canvas.width as f32 * 0.1,
        Alignment::Center => project.canvas.width as f32 / 2.0,
        Alignment::Right => project.canvas.width as f32 * 0.9,
    };
    let mut items = Vec::new();

    for (group_index, group) in groups.iter().enumerate() {
        let base_y = positions[group_index];
        let active = group_index == active_index
            && timestamp_ms >= group.start_ms
            && timestamp_ms < group.end_ms;
        let edge = (base_y / project.canvas.height as f32).clamp(0.0, 1.0);
        let edge_fade = (edge.min(1.0 - edge) * 4.0).clamp(0.0, 1.0);
        let opacity = if active {
            1.0
        } else {
            project.lyric_style.inactive_opacity * edge_fade
        };

        for (line_index, text) in group.lines.iter().enumerate() {
            items.push(RenderItem {
                cue_id: group.id,
                text: text.clone(),
                x,
                y: base_y + line_index as f32 * row_height,
                opacity,
                scale: if active {
                    project.lyric_style.active_scale
                } else {
                    1.0
                },
                active,
            });
        }
    }
    RenderFrame {
        timestamp_ms,
        active_group_id: groups
            .get(active_index)
            .filter(|group| timestamp_ms >= group.start_ms && timestamp_ms < group.end_ms)
            .map(|group| group.id),
        items,
    }
}

pub fn generate_ass(project: &Project) -> String {
    let groups = groups(project);
    let mut ass = String::new();
    let width = project.canvas.width;
    let height = project.canvas.height;
    let style = &project.lyric_style;
    let primary = ass_color(&style.active_color, 0.0);
    let secondary = ass_color(&style.inactive_color, 1.0 - style.inactive_opacity);
    let outline = ass_color(&style.stroke_color, 0.0);
    let shadow = ass_color(&style.shadow_color, 0.0);
    let align = match style.alignment {
        Alignment::Left => 7,
        Alignment::Center => 8,
        Alignment::Right => 9,
    };
    let margin = (width as f32 * 0.1).round() as u32;

    ass.push_str("[Script Info]\nScriptType: v4.00+\nPlayResX: ");
    ass.push_str(&width.to_string());
    ass.push_str("\nPlayResY: ");
    ass.push_str(&height.to_string());
    ass.push_str("\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\n");
    ass.push_str("Format: Name,Fontname,Fontsize,PrimaryColour,SecondaryColour,OutlineColour,BackColour,Bold,Italic,Underline,StrikeOut,ScaleX,ScaleY,Spacing,Angle,BorderStyle,Outline,Shadow,Alignment,MarginL,MarginR,MarginV,Encoding\n");
    ass.push_str(&format!(
        "Style: Lyric,{},{:.1},{},{},{},{},0,0,0,0,100,100,0,0,1,{:.1},{:.1},{},{},{},{},1\n\n",
        escape_ass_style(&style.font_family),
        style.font_size,
        primary,
        secondary,
        outline,
        shadow,
        style.stroke_width,
        style.shadow_offset,
        align,
        margin,
        margin,
        (height as f32 * 0.05).round() as u32,
    ));
    ass.push_str(
        "[Events]\nFormat: Layer,Start,End,Style,Name,MarginL,MarginR,MarginV,Effect,Text\n",
    );

    if groups.is_empty() {
        return ass;
    }
    let focus_y = height as f32 * style.focus_position;
    let row_height = style.font_size * 1.3 + style.line_gap;
    let transition = style.transition_ms.min(1_000);
    for active_index in 0..groups.len() {
        let segment_start = groups[active_index].start_ms;
        let segment_end = groups
            .get(active_index + 1)
            .map(|group| group.start_ms)
            .unwrap_or(project.canvas.duration_ms)
            .max(segment_start + 1);
        // At a segment boundary the layout should move from the previous
        // active group into the current one. The old implementation animated
        // current -> next at the start of the segment, which made the first
        // cue jump away immediately after appearing.
        let previous_active_index = active_index.saturating_sub(1);
        let positions_start = layout_positions(&groups, previous_active_index, focus_y, row_height);
        let positions_end = layout_positions(&groups, active_index, focus_y, row_height);
        for group_index in active_index.saturating_sub(4)..=(active_index + 4).min(groups.len() - 1)
        {
            let group = &groups[group_index];
            let y_start = positions_start[group_index];
            let y_end = positions_end[group_index];
            let is_active = group_index == active_index;
            let alpha = if is_active && transition == 0 {
                "00".to_string()
            } else {
                alpha_hex(1.0 - style.inactive_opacity)
            };
            let color_tag = if is_active {
                String::new()
            } else {
                format!("\\c{}", ass_rgb(&style.inactive_color))
            };
            let scale = if is_active && transition == 0 {
                style.active_scale * 100.0
            } else {
                100.0
            };
            for (line_index, text) in group.lines.iter().enumerate() {
                let line_y_start = y_start + line_index as f32 * row_height;
                let line_y_end = y_end + line_index as f32 * row_height;
                let x = match style.alignment {
                    Alignment::Left => width as f32 * 0.1,
                    Alignment::Center => width as f32 / 2.0,
                    Alignment::Right => width as f32 * 0.9,
                };
                let transition_tag = if is_active && transition > 0 {
                    format!(
                        "\\t(0,{transition},\\fscx{:.0}\\fscy{:.0}\\alpha&H00&)",
                        style.active_scale * 100.0,
                        style.active_scale * 100.0
                    )
                } else {
                    String::new()
                };
                let tags = format!(
                    "{{\\an{}\\clip(0,0,{},{})\\move({:.0},{:.0},{:.0},{:.0},0,{})\\fscx{:.0}\\fscy{:.0}\\alpha&H{}&{}{}}}",
                    align, width, height, x, line_y_start, x, line_y_end, transition, scale, scale, alpha, color_tag, transition_tag
                );
                ass.push_str(&format!(
                    "Dialogue: 0,{},{},Lyric,,0,0,0,,{}{}\n",
                    ass_time(segment_start),
                    ass_time(segment_end),
                    tags,
                    escape_ass_text(text)
                ));
            }
        }
    }
    ass
}

fn groups(project: &Project) -> Vec<Group> {
    let mut grouped: BTreeMap<u64, Vec<_>> = BTreeMap::new();
    for cue in &project.cues {
        grouped.entry(cue.start_ms).or_default().push(cue);
    }
    grouped
        .into_iter()
        .map(|(start_ms, cues)| Group {
            id: cues[0].id,
            start_ms,
            end_ms: cues
                .iter()
                .map(|cue| cue.end_ms)
                .max()
                .unwrap_or(start_ms + 1),
            lines: cues
                .into_iter()
                .flat_map(|cue| display_lines(cue, project))
                .collect(),
        })
        .collect()
}

fn display_lines(cue: &Cue, project: &Project) -> Vec<String> {
    let original = cue
        .lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .cloned()
        .collect::<Vec<_>>();
    let translation = cue
        .translation_lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .cloned()
        .collect::<Vec<_>>();
    if translation.is_empty() {
        return original;
    }
    match project.translation_settings.layout {
        TranslationLayout::Original => original,
        TranslationLayout::OriginalTranslation => original.into_iter().chain(translation).collect(),
        TranslationLayout::TranslationOriginal => translation.into_iter().chain(original).collect(),
        TranslationLayout::Translation => translation,
    }
}

fn active_index(groups: &[Group], timestamp_ms: u64) -> usize {
    groups
        .iter()
        .rposition(|group| group.start_ms <= timestamp_ms)
        .unwrap_or(0)
}

fn layout_positions(
    groups: &[Group],
    active_index: usize,
    focus_y: f32,
    row_height: f32,
) -> Vec<f32> {
    let gap = (row_height * 0.32).max(18.0);
    let heights: Vec<f32> = groups
        .iter()
        .map(|group| group.lines.len() as f32 * row_height)
        .collect();
    let mut centers = vec![focus_y; groups.len()];
    for index in (0..active_index).rev() {
        centers[index] = centers[index + 1] - (heights[index] + heights[index + 1]) / 2.0 - gap;
    }
    for index in (active_index + 1)..groups.len() {
        centers[index] = centers[index - 1] + (heights[index - 1] + heights[index]) / 2.0 + gap;
    }
    centers
        .into_iter()
        .zip(heights)
        .map(|(center, height)| center - height / 2.0)
        .collect()
}

fn ass_time(ms: u64) -> String {
    format!(
        "{}:{:02}:{:02}.{:02}",
        ms / 3_600_000,
        (ms / 60_000) % 60,
        (ms / 1_000) % 60,
        (ms / 10) % 100
    )
}

fn alpha_hex(alpha: f32) -> String {
    format!("{:02X}", (alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn ass_color(hex: &str, alpha: f32) -> String {
    let clean = hex.trim_start_matches('#');
    let r = u8::from_str_radix(clean.get(0..2).unwrap_or("FF"), 16).unwrap_or(255);
    let g = u8::from_str_radix(clean.get(2..4).unwrap_or("FF"), 16).unwrap_or(255);
    let b = u8::from_str_radix(clean.get(4..6).unwrap_or("FF"), 16).unwrap_or(255);
    format!("&H{}{:02X}{:02X}{:02X}", alpha_hex(alpha), b, g, r)
}

fn ass_rgb(hex: &str) -> String {
    let clean = hex.trim_start_matches('#');
    let r = u8::from_str_radix(clean.get(0..2).unwrap_or("FF"), 16).unwrap_or(255);
    let g = u8::from_str_radix(clean.get(2..4).unwrap_or("FF"), 16).unwrap_or(255);
    let b = u8::from_str_radix(clean.get(4..6).unwrap_or("FF"), 16).unwrap_or(255);
    format!("&H{:02X}{:02X}{:02X}&", b, g, r)
}

fn escape_ass_style(value: &str) -> String {
    value.replace(',', " ")
}

fn escape_ass_text(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('{', "\\{")
        .replace('}', "\\}")
        .replace('\n', "\\N")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Project;

    #[test]
    fn frame_highlights_active_cue() {
        let project = Project::default();
        let frame = render_frame(&project, 1_000);
        assert!(frame.items.iter().any(|item| item.active));
    }

    #[test]
    fn generated_ass_contains_transparent_clip_and_movement() {
        let ass = generate_ass(&Project::default());
        assert!(ass.contains("\\move("));
        assert!(ass.contains("\\clip("));
        assert!(ass.contains("\\c&HE6D7D0&"));
        assert!(ass.contains("[V4+ Styles]"));
    }

    #[test]
    fn generated_ass_keeps_first_active_cue_visible() {
        let mut project = Project::default();
        project.cues[0].start_ms = 17_250;
        project.cues[0].end_ms = 20_899;
        project.cues[1].start_ms = 20_900;
        project.cues[1].end_ms = 24_699;
        let ass = generate_ass(&project);

        assert!(ass.contains("Dialogue: 0,0:00:17.25,0:00:20.90"));
        assert!(ass.contains("\\t(0,220,\\fscx114\\fscy114\\alpha&H00&)"));
        assert!(!ass.contains("\\t(0,220,\\fscx100\\fscy100\\alpha&H73&)"));
    }

    #[test]
    fn frame_respects_translation_layout() {
        let mut project = Project::default();
        project.cues[0].translation_lines = vec!["中文翻译".into()];
        project.translation_settings.layout = TranslationLayout::OriginalTranslation;
        let frame = render_frame(&project, 1_000);
        assert_eq!(frame.items[0].text, "导入音频或字幕，开始制作滚动歌词");
        assert_eq!(frame.items[1].text, "中文翻译");

        project.translation_settings.layout = TranslationLayout::Translation;
        let frame = render_frame(&project, 1_000);
        assert_eq!(frame.items[0].text, "中文翻译");
    }
}
