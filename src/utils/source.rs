use crate::utils::position::Position;
use apica_common::utils::chars::count_utf8_codepoints;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceInformations {
    pub line_start: u32,
    pub line_end: u32,
    pub left_offset: u32,
    pub right_offset: u32,
}

#[derive(Debug, Clone)]
pub struct SourceText {
    pub source: String,
    pub line_starts: Vec<u32>,
}

impl SourceText {
    pub fn init(source: impl Into<String>) -> Self {
        let source = source.into();
        let line_starts = Self::calculate_lines(&source);
        Self {
            source,
            line_starts,
        }
    }

    #[inline(always)]
    pub fn byte_at(&self, index: u32) -> u8 {
        let idx = index as usize;
        let bytes = self.source.as_bytes();
        if idx >= bytes.len() { 0 } else { bytes[idx] }
    }

    pub fn line_position(&self, line_index: u32) -> Option<Position> {
        let idx = line_index as usize;
        if idx >= self.line_starts.len() {
            return None;
        }
        let start = self.line_starts[idx];
        let end = if idx + 1 < self.line_starts.len() {
            self.line_starts[idx + 1] - 1
        } else {
            self.source.len() as u32
        };
        Some(Position::init(start, end))
    }

    pub fn line_text(&self, line_index: u32) -> Option<&str> {
        let pos = self.line_position(line_index)?;
        self.source.get(pos.start as usize..pos.end as usize)
    }

    pub fn line_length(&self, line_index: u32) -> Option<u32> {
        let text = self.line_text(line_index)?;
        Some(count_utf8_codepoints(text) as u32)
    }

    #[inline]
    pub fn text_from(&self, position: Position) -> Option<&str> {
        if position.start > position.end || (position.end as usize) > self.source.len() {
            return None;
        }
        self.source.get(position.start as usize..position.end as usize)
    }

    pub fn line_at_offset(&self, offset: u32) -> u32 {
        let idx = self.line_starts.partition_point(|&start| start <= offset);
        if idx == 0 { 0 } else { (idx - 1) as u32 }
    }

    pub fn infos_from(&self, position: Position) -> Option<SourceInformations> {
        if position.start > position.end || (position.end as usize) > self.source.len() {
            return None;
        }

        let line_start = self.line_at_offset(position.start);
        let line_end = self.line_at_offset(position.end);

        let start_line_pos = self.line_position(line_start)?;
        let end_line_pos = self.line_position(line_end)?;

        let clamped_start = position.start.min(start_line_pos.end) as usize;
        let clamped_end = position.end.min(end_line_pos.end) as usize;

        let left_offset =
            count_utf8_codepoints(self.source.get(start_line_pos.start as usize..clamped_start)?);
        let col_end =
            count_utf8_codepoints(self.source.get(end_line_pos.start as usize..clamped_end)?);
        let end_line_len = count_utf8_codepoints(
            self.source
                .get(end_line_pos.start as usize..end_line_pos.end as usize)?,
        );

        Some(SourceInformations {
            line_start,
            line_end,
            left_offset: left_offset as u32,
            right_offset: end_line_len.saturating_sub(col_end) as u32,
        })
    }

    fn calculate_lines(source: &str) -> Vec<u32> {
        let bytes = source.as_bytes();
        let line_count = 1 + bytes.iter().filter(|&&b| b == b'\n').count();
        let mut lines = Vec::with_capacity(line_count);
        lines.push(0);
        for (i, &b) in bytes.iter().enumerate() {
            if b == b'\n' {
                lines.push((i + 1) as u32);
            }
        }
        lines
    }
}