//! The enumerations: builtin ones and those of the program.

use std::collections::HashMap;
use apica_common::utils::InternalError;
use apica_common::values::Value;
use crate::nodes::declarations::enumeration::NodeEnumDeclaration;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use super::Analyzer;

/// Name of the builtin enumeration of keyboard keys, `enum<APICA::Key>`.
pub const KEY_ENUM_NAME: &str = "APICA::Key";
/// Name of the builtin enumeration of hour formats, `enum<APICA::HourFormat>`.
pub const HOUR_FORMAT_ENUM_NAME: &str = "APICA::HourFormat";
/// Name of the builtin enumeration of mouse buttons, `enum<APICA::MouseButton>`.
pub const MOUSE_BUTTON_ENUM_NAME: &str = "APICA::MouseButton";
/// Name of the builtin enumeration of file modes, `enum<APICA::FileMode>`.
pub const FILE_MODE_ENUM_NAME: &str = "APICA::FileMode";
/// Name of the builtin enumeration of gamepad buttons, `enum<APICA::GamepadButton>`.
pub const GAMEPAD_BUTTON_ENUM_NAME: &str = "APICA::GamepadButton";
/// Name of the builtin enumeration of gamepad axes, `enum<APICA::GamepadAxis>`.
pub const GAMEPAD_AXIS_ENUM_NAME: &str = "APICA::GamepadAxis";
/// Name of the builtin enumeration of text alignments, `enum<APICA::TextAlign>`.
pub const TEXT_ALIGN_ENUM_NAME: &str = "APICA::TextAlign";
/// Name of the builtin enumeration of blend modes, `enum<APICA::BlendMode>`.
pub const BLEND_MODE_ENUM_NAME: &str = "APICA::BlendMode";
/// Name of the builtin enumeration of easings, `enum<APICA::Easing>`.
pub const EASING_ENUM_NAME: &str = "APICA::Easing";
/// Every builtin enumeration.
pub const BUILTIN_ENUM_NAMES: &[&str] = &[
    KEY_ENUM_NAME,
    HOUR_FORMAT_ENUM_NAME,
    MOUSE_BUTTON_ENUM_NAME,
    FILE_MODE_ENUM_NAME,
    GAMEPAD_BUTTON_ENUM_NAME,
    GAMEPAD_AXIS_ENUM_NAME,
    TEXT_ALIGN_ENUM_NAME,
    BLEND_MODE_ENUM_NAME,
    EASING_ENUM_NAME,
    "APICA::ScalingMode",
    "APICA::CursorShape",
    "APICA::InputDevice",
    "APICA::MessageBoxKind",
    "APICA::SoundGroup",
    "APICA::Wave",
    "APICA::AudioEffect",
    "APICA::Direction",
    "APICA::Weekday",
    "APICA::Month",
    "APICA::Color",
];

#[derive(Debug, Clone)]
pub struct EnumMemberSymbol {
    pub name: String,
    pub value: u64,
    /// Position of the member name; `None` for builtin enumerations.
    pub position: Option<Position>,
}

/// An enumeration: named `uint` constants, only known at compile time.
#[derive(Debug, Clone)]
pub struct EnumSymbol {
    pub name: String,
    /// Position of the enumeration name; `None` for builtin enumerations.
    pub position: Option<Position>,
    pub members: Vec<EnumMemberSymbol>,
    /// `flag Name { … }`: the members are bits, combined with `|`, `&`, `^` and `~`.
    pub is_flag: bool,
}

impl EnumSymbol {
    pub fn member(&self, name: &str) -> Option<&EnumMemberSymbol> {
        self.members.iter().find(|m| m.name == name)
    }

    pub fn has_value(&self, value: u64) -> bool {
        if self.is_flag {
            return value & !self.mask() == 0;
        }
        self.members.iter().any(|m| m.value == value)
    }

    /// Every bit used by the members of a flag.
    pub fn mask(&self) -> u64 {
        self.members.iter().fold(0, |mask, m| mask | m.value)
    }

    /// `APICA::Key`: one member per key, named after `ApicaKey` (`Space`, `Digit0`…).
    pub fn builtin_keys() -> Self {
        Self {
            name: KEY_ENUM_NAME.to_string(),
            position: None,
            is_flag: false,
            members: apica_common::constants::input::keys::ALL_KEYS
                .iter()
                .map(|&key| EnumMemberSymbol {
                    name: format!("{key:?}"),
                    value: key as u64,
                    position: None,
                })
                .collect(),
        }
    }

    /// `APICA::HourFormat`: `H12` and `H24`, valued 12 and 24.
    pub fn builtin_hour_formats() -> Self {
        Self {
            name: HOUR_FORMAT_ENUM_NAME.to_string(),
            position: None,
            is_flag: false,
            members: apica_common::constants::system::hour_format::ALL_HOUR_FORMATS
                .iter()
                .map(|&format| EnumMemberSymbol {
                    name: format!("{format:?}"),
                    value: format as u64,
                    position: None,
                })
                .collect(),
        }
    }

    /// `APICA::MouseButton`: `Left`, `Right`, `Middle`, `Back` and `Forward`.
    pub fn builtin_mouse_buttons() -> Self {
        Self {
            name: MOUSE_BUTTON_ENUM_NAME.to_string(),
            position: None,
            is_flag: false,
            members: apica_common::constants::input::mouse_buttons::ALL_MOUSE_BUTTONS
                .iter()
                .map(|&button| EnumMemberSymbol {
                    name: format!("{button:?}"),
                    value: button as u64,
                    position: None,
                })
                .collect(),
        }
    }

    /// `APICA::FileMode`: `Read`, `Overwrite`, `Append`, `CreateNew` and `ReadWrite`.
    pub fn builtin_file_modes() -> Self {
        Self {
            name: FILE_MODE_ENUM_NAME.to_string(),
            position: None,
            is_flag: false,
            members: apica_common::constants::system::file_mode::ALL_FILE_MODES
                .iter()
                .map(|&mode| EnumMemberSymbol {
                    name: format!("{mode:?}"),
                    value: mode as u64,
                    position: None,
                })
                .collect(),
        }
    }

    /// `APICA::GamepadButton`: `South`, `East`, `West`, `North`, the bumpers, triggers,
    /// sticks and the directional pad.
    pub fn builtin_gamepad_buttons() -> Self {
        Self {
            name: GAMEPAD_BUTTON_ENUM_NAME.to_string(),
            position: None,
            is_flag: false,
            members: apica_common::constants::input::gamepad::ALL_GAMEPAD_BUTTONS
                .iter()
                .map(|&button| EnumMemberSymbol { name: format!("{button:?}"), value: button as u64, position: None })
                .collect(),
        }
    }

    /// `APICA::GamepadAxis`: `LeftX`, `LeftY`, `RightX`, `RightY`, `LeftTrigger` and
    /// `RightTrigger`.
    pub fn builtin_gamepad_axes() -> Self {
        Self {
            name: GAMEPAD_AXIS_ENUM_NAME.to_string(),
            position: None,
            is_flag: false,
            members: apica_common::constants::input::gamepad::ALL_GAMEPAD_AXES
                .iter()
                .map(|&axis| EnumMemberSymbol { name: format!("{axis:?}"), value: axis as u64, position: None })
                .collect(),
        }
    }

    /// `APICA::TextAlign`: `Left`, `Center` and `Right`.
    pub fn builtin_text_aligns() -> Self {
        Self {
            name: TEXT_ALIGN_ENUM_NAME.to_string(),
            position: None,
            is_flag: false,
            members: apica_common::constants::graphics::text_align::ALL_TEXT_ALIGNS
                .iter()
                .map(|&align| EnumMemberSymbol { name: format!("{align:?}"), value: align as u64, position: None })
                .collect(),
        }
    }

    /// `APICA::BlendMode`: `Alpha`, `Additive`, `Subtract` and `Multiply`.
    pub fn builtin_blend_modes() -> Self {
        Self {
            name: BLEND_MODE_ENUM_NAME.to_string(),
            position: None,
            is_flag: false,
            members: apica_common::constants::graphics::blend_mode::ALL_BLEND_MODES
                .iter()
                .map(|&mode| EnumMemberSymbol { name: format!("{mode:?}"), value: mode as u64, position: None })
                .collect(),
        }
    }

    /// `APICA::Easing`: how `APICA::Tween` goes from a value to another.
    pub fn builtin_easings() -> Self {
        Self {
            name: EASING_ENUM_NAME.to_string(),
            position: None,
            is_flag: false,
            members: apica_common::constants::graphics::easing::ALL_EASINGS
                .iter()
                .map(|&easing| EnumMemberSymbol { name: format!("{easing:?}"), value: easing as u64, position: None })
                .collect(),
        }
    }

    /// Every builtin enumeration, by name.
    pub fn builtins() -> HashMap<String, Self> {
        [
            Self::builtin_keys(),
            Self::builtin_hour_formats(),
            Self::builtin_mouse_buttons(),
            Self::builtin_file_modes(),
            Self::builtin_gamepad_buttons(),
            Self::builtin_gamepad_axes(),
            Self::builtin_text_aligns(),
            Self::builtin_blend_modes(),
            Self::builtin_easings(),
        ]
            .into_iter()
            .chain(apica_common::constants::enums::BUILTIN_ENUMS.iter().map(|builtin| Self {
                name: builtin.name.to_string(),
                position: None,
                is_flag: false,
                members: (builtin.members)()
                    .into_iter()
                    .map(|(name, value)| EnumMemberSymbol { name: name.to_string(), value, position: None })
                    .collect(),
            }))
            .map(|e| (e.name.clone(), e))
            .collect()
    }
}

impl<'a> Analyzer<'a> {
    pub fn resolve_enum_name(&self, written: &str) -> Option<String> {
        if self.enums.get(written).is_some_and(|e| e.position.is_none()) {
            return Some(written.to_string());
        }
        let segments: Vec<String> = written.split("::").map(str::to_string).collect();
        let (name, path) = segments.split_last()?;
        let key = if path.is_empty() {
            self.qualify(name)
        } else {
            self.resolve_imported_name(path, name).ok()?
        };
        self.enums.contains_key(&key).then_some(key)
    }

    pub(super) fn register_enum(
        &mut self,
        pos: Position,
        decl: &mut NodeEnumDeclaration,
    ) -> Result<(), InternalError> {
        if crate::utils::type_spec::is_builtin_type_name(&decl.name) {
            self.report_error(
                pos,
                format!("`{}` is a builtin type name and cannot be used as an enumeration name", decl.name),
            );
            return Ok(());
        }
        let key = self.qualify(&decl.name);
        if let Some(first) = self.enums.get(&key) {
            let related = Self::first_place(first.position.unwrap_or_else(Position::empty));
            let kind = if decl.is_flag { "Flag" } else { "Enumeration" };
            self.report_error_with(pos, format!("{kind} `{}` is already declared", decl.name), related);
            return Ok(());
        }
        if decl.is_exported {
            self.export_name(&decl.name);
        }
        if decl.members.is_empty() {
            let kind = if decl.is_flag { "Flag" } else { "Enumeration" };
            self.report_error(pos, format!("{kind} `{}` has no member", decl.name));
        }
        crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Type, &decl.name, pos, self);
        self.note_deprecation(pos, &key, &decl.name);
        self.add_reference(pos, pos, false);

        let mut members: Vec<EnumMemberSymbol> = Vec::with_capacity(decl.members.len());
        let mut next = Some(if decl.is_flag { 1u64 } else { 0 });
        for member in &mut decl.members {
            if let Some(first) = members.iter().find(|m| m.name == member.name) {
                let related = Self::first_place(first.position.unwrap_or_else(Position::empty));
                self.report_error_with(
                    member.position,
                    format!("Member `{}` is already declared in `{}`", member.name, decl.name),
                    related,
                );
                continue;
            }
            let value = if let Some(expr) = &mut member.value {
                expr.analyze(self)?;
                let constant = match &expr.effective().content {
                    NodeContent::Literal(lit) => match lit.value {
                        Value::UnsignedInteger(Some(v)) => Some(v),
                        Value::Integer(Some(v)) => u64::try_from(v).ok(),
                        _ => None,
                    },
                    _ => None,
                };
                if constant.is_none() {
                    self.report_error(
                        expr.position,
                        format!(
                            "Value of `{}.{}` must be a constant unsigned integer",
                            decl.name, member.name
                        ),
                    );
                }
                constant
            } else {
                if next.is_none() {
                    let message = match decl.is_flag {
                        true => format!("`{}.{}` needs a 65th bit: a flag has 64 members at most", decl.name, member.name),
                        false => format!("Value of `{}.{}` overflows a <uint>", decl.name, member.name),
                    };
                    self.report_error(member.position, message);
                }
                next
            };
            let value = value.unwrap_or(0);
            next = if decl.is_flag {
                // The next bit above every bit used so far.
                let used = members.iter().fold(value, |bits, m| bits | m.value);
                match used {
                    0 => Some(1),
                    _ => 1u64.checked_shl(64 - used.leading_zeros()),
                }
            } else {
                value.checked_add(1)
            };
            if let Some(twin) = members.iter().find(|m| m.value == value) {
                let related = twin.position.map(|p| vec![(p, format!("`{}` has the value {value} here", twin.name))]).unwrap_or_default();
                self.report_error_with(
                    member.position,
                    format!(
                        "`{0}.{1}` has the value {value}, like `{0}.{2}`: each member needs its own value",
                        decl.name, member.name, twin.name
                    ),
                    related,
                );
            }
            self.add_reference(member.position, member.position, false);
            members.push(EnumMemberSymbol {
                name: member.name.clone(),
                value,
                position: Some(member.position),
            });
        }

        self.enums.insert(
            key.clone(),
            EnumSymbol {
                name: key,
                position: Some(pos),
                members,
                is_flag: decl.is_flag,
            },
        );
        Ok(())
    }

    /// Enumeration named by `node` when it is the left side of `Name.Member`: a user
    /// enumeration not shadowed by a variable, or a builtin one (`APICA::Key`).
    pub fn enum_access_target(&self, node: &Node) -> Option<String> {
        match &node.content {
            NodeContent::VarConstCall(vc) => {
                if self.lookup_symbol(&vc.name).is_some() {
                    return None;
                }
                let key = self.qualify(&vc.name);
                self.enums.contains_key(&key).then_some(key)
            }
            NodeContent::PackageCall(pkg) => {
                let (path, inner) = pkg.flatten();
                let NodeContent::VarConstCall(vc) = &inner.content else {
                    return None;
                };
                self.resolve_enum_name(&format!("{}::{}", path.join("::"), vc.name))
            }
            _ => None,
        }
    }

    /// Asks for the checker function of `enum_name` (see [`NodeEnumChecker`](crate::nodes::declarations::enumeration::NodeEnumChecker)).
    pub fn require_enum_checker(&mut self, enum_name: &str) {
        if !self.enum_checkers.iter().any(|n| n == enum_name) {
            self.enum_checkers.push(enum_name.to_string());
        }
    }
}
