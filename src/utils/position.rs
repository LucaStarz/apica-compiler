#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Position {
    pub start: u32,
    pub end: u32,
}

impl Position {
    #[inline]
    pub const fn empty() -> Self {
        Self { start: 0, end: 0 }
    }

    #[inline]
    pub const fn init(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    #[inline]
    pub fn from(begin: Self, finish: Self) -> Self {
        Self {
            start: begin.start.min(finish.start),
            end: begin.end.max(finish.end),
        }
    }
}