use bitflags::bitflags;

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct AnalyzerModifier: u8 {
        const NONE =            0b0000_0000;
        const GLOBAL =          0b0000_0001;
        const BUILTIN =         0b0000_0010;
        const IGNORE_COMPOUND = 0b0000_0100;
    }
}