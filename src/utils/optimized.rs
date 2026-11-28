#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OptimizedResultModifier(pub u8);

impl OptimizedResultModifier {
    pub const NONE: Self = Self(0);
    pub const IS_LITERAL: u8 = 1 << 0;
    pub const ALWAYS_NULL: u8 = 1 << 1;
    pub const ALWAYS_TRUE: u8 = 1 << 2;
    pub const ALWAYS_FALSE: u8 = 1 << 3;
    pub const IS_PURE: u8 = 1 << 4;

    pub const LITERAL: Self = Self(Self::IS_LITERAL | Self::IS_PURE);
    pub const NULL_CONST: Self = Self(Self::ALWAYS_NULL | Self::IS_PURE);
    pub const TRUE_CONST: Self = Self(Self::ALWAYS_TRUE | Self::IS_LITERAL | Self::IS_PURE);
    pub const FALSE_CONST: Self = Self(Self::ALWAYS_FALSE | Self::IS_LITERAL | Self::IS_PURE);

    #[inline]
    pub const fn from_bool(value: bool) -> Self {
        if value {
            Self::TRUE_CONST
        } else {
            Self::FALSE_CONST
        }
    }
}