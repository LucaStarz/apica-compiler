pub struct Position {
    ascii_start: usize, ascii_length: usize,
    utf8_start: usize, utf8_length: usize,
}

impl Position {
    pub fn new() -> Position {
        Position { ascii_start: 0, ascii_length: 0, utf8_start: 0, utf8_length: 0 }
    }

    pub fn with_coords(ascii_start: usize, ascii_length: usize, utf8_start: usize, utf8_length: usize) -> Position {
        Position { ascii_start, ascii_length, utf8_start, utf8_length }
    }

    pub fn from(begin: &Position, end: &Position) -> Position {
        Position {
            ascii_start: begin.ascii_start,
            ascii_length: end.ascii_end() - begin.ascii_start,
            utf8_start: begin.utf8_start,
            utf8_length: end.utf8_end() - begin.utf8_start,
        }
    }

    pub fn copy(pos: &Position) -> Position {
        Position {
            ascii_start: pos.ascii_start,
            ascii_length: pos.ascii_length,
            utf8_start: pos.utf8_start,
            utf8_length: pos.utf8_length
        }
    }

    pub fn ascii_start(&self) -> usize {
        self.ascii_start
    }

    pub fn ascii_length(&self) -> usize {
        self.ascii_length
    }

    pub fn ascii_end(&self) -> usize {
        self.ascii_start + self.ascii_length
    }

    pub fn utf8_start(&self) -> usize {
        self.utf8_start
    }

    pub fn utf8_length(&self) -> usize {
        self.utf8_length
    }

    pub fn utf8_end(&self) -> usize {
        self.utf8_start + self.utf8_length
    }

    pub fn show(&self, end: char) {
        print!("Position<ascii: {}-{}, utf8: {}-{}>{}", self.ascii_start, self.ascii_end(), self.utf8_start, self.utf8_end(), end)
    }
}