use bitflags::bitflags;

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct OptimizedResultModifier: u8 {
        const NONE =                0b0000_0000;
        const ALWAYS_NULL =         0b0000_0001;
        const LITERAL =             0b0000_0010;
        const VAR_CONST_CALL =      0b0000_0100;
        const TYPE =                0b0000_1000;
    }
}