use crate::utils::chars::char_length;
use crate::utils::position::Position;

pub struct SourceInformations {
    pub line_start: usize, pub line_end: usize,
    pub left_offset: usize, pub right_offset: usize,
}

pub struct SourceText {
    source: String,
    lines: Vec<Position>,
}

impl SourceText {
    pub fn new(source: String) -> SourceText {
        let lines = SourceText::calculate_lines(&source);
        SourceText { source, lines }
    }

    pub fn empty() -> SourceText {
        SourceText { source: String::new(), lines: vec![] }
    }

    pub fn byte_at(&self, index: usize) -> u8 {
        if index >= self.source.len() {
            b'\0'
        } else {
            self.source.as_bytes()[index]
        }
    }

    pub fn line_length(&self, line_index: usize) -> Option<usize> {
        if line_index >= self.lines.len() {
            None
        } else {
            Some(self.lines[line_index].utf8_length())
        }
    }

    pub fn line_text(&self, line_index: usize) -> Option<&str> {
        if line_index >= self.lines.len() {
            None
        } else {
            let line = &self.lines[line_index];
            Some(&self.source[line.ascii_start()..line.ascii_end()])
        }
    }

    pub fn text_from(&self, position: &Position) -> Option<&str> {
        if position.ascii_end() > self.source.len() {
            None
        } else {
            Some(&self.source[position.ascii_start()..position.ascii_end()])
        }
    }

    pub fn infos_from(&self, position: &Position) -> Option<SourceInformations> {
        let mut index: usize = 0;
        let mut infos = SourceInformations{ line_start: 0, line_end: 0, left_offset: 0, right_offset: 0 };

        for line in self.lines.iter() {
            if position.utf8_start() >= line.utf8_start() && position.utf8_start() <= line.utf8_end() {
                infos.line_start = index;
                infos.left_offset = position.utf8_start() - line.utf8_start();
            }

            if position.utf8_end() >= line.utf8_start() && position.utf8_end() <= line.utf8_end() {
                infos.line_end = index;
                infos.right_offset = line.utf8_end() - position.utf8_end();
                return Some(infos);
            }

            index += 1;
        }

        None
    }

    fn calculate_lines(source: &String) -> Vec<Position> {
        let mut lines = Vec::new();
        if source.is_empty() {
            return lines;
        }

        let mut old_ascii_pos: usize = 0;
        let mut old_utf8_pos: usize = 0;
        let mut actual_ascii_pos: usize = 0;
        let mut actual_utf8_pos: usize = 0;
        let mut utf8_length = char_length(source.as_bytes()[0]);

        for c in source.bytes() {
            if c == b'\n' {
                lines.push(Position::with_coords(old_ascii_pos, actual_ascii_pos - old_ascii_pos, old_utf8_pos, actual_utf8_pos - old_utf8_pos));
                old_ascii_pos = actual_ascii_pos + 1;
                old_utf8_pos = actual_utf8_pos + 1;
            }

            actual_ascii_pos += 1;
            utf8_length -= 1;
            if utf8_length == 0 {
                utf8_length = char_length(c);
                actual_utf8_pos += 1
            }
        }

        lines.push(Position::with_coords(old_ascii_pos, actual_ascii_pos - old_ascii_pos, old_utf8_pos, actual_utf8_pos - old_utf8_pos));
        lines
    }
}