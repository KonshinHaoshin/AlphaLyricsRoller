use crate::model::Cue;
use anyhow::{bail, Context, Result};
use regex::Regex;
use uuid::Uuid;

pub fn parse_subtitle_text(contents: &str, extension: &str) -> Result<Vec<Cue>> {
    match extension.to_ascii_lowercase().as_str() {
        "srt" => parse_srt(contents),
        "ass" | "ssa" => parse_ass(contents),
        other => bail!("暂不支持 .{other} 字幕。请导入 SRT、ASS 或 SSA 文件。"),
    }
}

pub fn parse_srt(contents: &str) -> Result<Vec<Cue>> {
    let normalized = contents
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n");
    let blocks = normalized.split("\n\n");
    let mut cues = Vec::new();

    for block in blocks {
        let lines: Vec<_> = block.lines().collect();
        if lines.is_empty() {
            continue;
        }
        let time_index = lines
            .iter()
            .position(|line| line.contains("-->"))
            .context("SRT 中缺少时间轴行（例如 00:00:01,000 --> 00:00:03,000）。")?;
        let times: Vec<_> = lines[time_index].split("-->").map(str::trim).collect();
        if times.len() != 2 {
            bail!("无法解析 SRT 时间轴：{}", lines[time_index]);
        }
        let start_ms = parse_srt_time(times[0])?;
        let end_ms = parse_srt_time(times[1])?;
        if end_ms <= start_ms {
            bail!("SRT 字幕结束时间必须晚于开始时间：{}", lines[time_index]);
        }
        let text_lines = lines[(time_index + 1)..]
            .iter()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>();
        if !text_lines.is_empty() {
            cues.push(Cue {
                id: Uuid::new_v4(),
                start_ms,
                end_ms,
                lines: text_lines,
                translation_lines: Vec::new(),
            });
        }
    }
    if cues.is_empty() {
        bail!("没有在 SRT 中找到可用字幕。");
    }
    Ok(cues)
}

pub fn parse_ass(contents: &str) -> Result<Vec<Cue>> {
    let mut cues = Vec::new();
    let dialogue = Regex::new(
        r"(?i)^Dialogue:\s*[^,]*,([^,]*),([^,]*),[^,]*,[^,]*,[^,]*,[^,]*,[^,]*,[^,]*,(.*)$",
    )?;
    let overrides = Regex::new(r"\{[^}]*\}")?;
    for line in contents.lines() {
        let Some(captures) = dialogue.captures(line.trim()) else {
            continue;
        };
        let start_ms = parse_ass_time(captures.get(1).unwrap().as_str())?;
        let end_ms = parse_ass_time(captures.get(2).unwrap().as_str())?;
        if end_ms <= start_ms {
            continue;
        }
        let raw_text = captures.get(3).unwrap().as_str();
        let clean_text = overrides
            .replace_all(raw_text, "")
            .replace("\\N", "\n")
            .replace("\\n", "\n")
            .replace("\\h", " ");
        let lines = clean_text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        if !lines.is_empty() {
            cues.push(Cue {
                id: Uuid::new_v4(),
                start_ms,
                end_ms,
                lines,
                translation_lines: Vec::new(),
            });
        }
    }
    if cues.is_empty() {
        bail!("没有在 ASS/SSA 中找到 Dialogue 字幕行。");
    }
    Ok(cues)
}

pub fn parse_srt_time(value: &str) -> Result<u64> {
    let parts: Vec<_> = value
        .trim()
        .replace(',', ".")
        .split(':')
        .map(str::to_owned)
        .collect();
    if parts.len() != 3 {
        bail!("无效的 SRT 时间：{value}");
    }
    let hours: u64 = parts[0].parse().context("无效小时")?;
    let minutes: u64 = parts[1].parse().context("无效分钟")?;
    let second_parts: Vec<_> = parts[2].split('.').collect();
    let seconds: u64 = second_parts[0].parse().context("无效秒")?;
    let milliseconds = match second_parts.get(1) {
        Some(ms) => format!("{ms:0<3}")[..3]
            .parse::<u64>()
            .context("无效毫秒")?,
        None => 0,
    };
    Ok(hours * 3_600_000 + minutes * 60_000 + seconds * 1_000 + milliseconds)
}

pub fn parse_ass_time(value: &str) -> Result<u64> {
    let parts: Vec<_> = value.trim().split(':').collect();
    if parts.len() != 3 {
        bail!("无效的 ASS 时间：{value}");
    }
    let hours: u64 = parts[0].parse().context("无效小时")?;
    let minutes: u64 = parts[1].parse().context("无效分钟")?;
    let sec_parts: Vec<_> = parts[2].split('.').collect();
    let seconds: u64 = sec_parts[0].parse().context("无效秒")?;
    let centis: u64 = sec_parts
        .get(1)
        .unwrap_or(&"0")
        .parse()
        .context("无效厘秒")?;
    Ok(hours * 3_600_000 + minutes * 60_000 + seconds * 1_000 + centis * 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multiline_srt() {
        let cues = parse_srt("1\n00:00:01,250 --> 00:00:03,500\n原文\nTranslation\n").unwrap();
        assert_eq!(cues[0].start_ms, 1250);
        assert_eq!(cues[0].lines, vec!["原文", "Translation"]);
    }

    #[test]
    fn parses_ass_dialogue_and_removes_tags() {
        let cues =
            parse_ass("[Events]\nDialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,{\\k20}歌\\N词")
                .unwrap();
        assert_eq!(cues[0].end_ms, 2500);
        assert_eq!(cues[0].lines, vec!["歌", "词"]);
    }
}
