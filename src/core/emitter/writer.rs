//! Writing the bytes: opcodes, numbers, types, constants.

use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::bytecodes::format::{MAX_STRING_BYTES, MAX_TYPE_CHILDREN};
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use super::Emitter;

/// The type and the bits of a number that `LoadSmall` can load.
fn small_number(value: &Value) -> Option<(TypeBytecode, i16)> {
    match *value {
        Value::Integer(Some(v)) => Some((TypeBytecode::Int, i16::try_from(v).ok()?)),
        Value::UnsignedInteger(Some(v)) => Some((TypeBytecode::UnsignedInt, i16::try_from(v).ok()?)),
        Value::Character(Some(v)) => Some((TypeBytecode::Char, i16::try_from(v).ok()?)),
        // The same bits, so not `-0.0`.
        Value::Float(Some(v)) => {
            let small = v as i16;
            (f64::from(small).to_bits() == v.to_bits()).then_some((TypeBytecode::Float, small))
        }
        _ => None,
    }
}

impl<'a> Emitter<'a> {
    #[inline(always)]
    pub fn write_op(&mut self, op: ApicaBytecode) -> Result<(), InternalError> {
        self.record_line();
        self.last_op = (self.current_offset(), op as u8);
        self.write_u8(op as u8)
    }

    #[inline(always)]
    pub fn write_u8(&mut self, val: u8) -> Result<(), InternalError> {
        self.buffer.push(val);
        Ok(())
    }

    #[inline(always)]
    pub fn write_bool(&mut self, val: bool) -> Result<(), InternalError> {
        self.write_u8(u8::from(val))
    }

    #[inline(always)]
    pub fn write_u16(&mut self, val: u16) -> Result<(), InternalError> {
        self.buffer.extend_from_slice(&val.to_le_bytes());
        Ok(())
    }

    #[inline(always)]
    pub fn write_u32(&mut self, val: u32) -> Result<(), InternalError> {
        self.buffer.extend_from_slice(&val.to_le_bytes());
        Ok(())
    }

    #[inline(always)]
    pub fn write_u64(&mut self, val: u64) -> Result<(), InternalError> {
        self.buffer.extend_from_slice(&val.to_le_bytes());
        Ok(())
    }

    #[inline(always)]
    pub fn write_f64(&mut self, val: f64) -> Result<(), InternalError> {
        self.write_u64(val.to_bits())
    }

    #[inline(always)]
    pub fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), InternalError> {
        self.buffer.extend_from_slice(bytes);
        Ok(())
    }

    pub fn write_string(&mut self, s: &str) -> Result<(), InternalError> {
        if s.len() > MAX_STRING_BYTES {
            return Err(InternalError::LimitExceeded);
        }

        self.write_u32(s.len() as u32)?;
        self.write_bytes(s.as_bytes())
    }

    pub fn write_type_value(&mut self, tv: &TypeValue) -> Result<(), InternalError> {
        if tv.contained.len() > MAX_TYPE_CHILDREN {
            return Err(InternalError::LimitExceeded);
        }

        self.write_op(ApicaBytecode::BuildType)?;
        self.write_u8(tv.kind as u8)?;
        self.write_bool(tv.is_nullable)?;
        self.write_u8(tv.contained.len() as u8)?;
        for child in &tv.contained {
            self.write_type_value(child)?;
        }
        if tv.kind == TypeBytecode::Struct {
            self.write_string(tv.struct_name.as_deref().unwrap_or_default())?;
        }
        Ok(())
    }

    pub fn write_value(&mut self, val: &Value) -> Result<(), InternalError> {
        if let Some((ty, small)) = small_number(val) {
            self.write_op(ApicaBytecode::LoadSmall)?;
            self.write_u8(ty as u8)?;
            return self.write_u16(small as u16);
        }
        match val {
            Value::Null => self.write_op(ApicaBytecode::LoadNull),
            Value::Boolean(Some(b)) => self.write_op(if *b {
                ApicaBytecode::LoadTrue
            } else {
                ApicaBytecode::LoadFalse
            }),
            Value::Boolean(None) => self.write_op(ApicaBytecode::LoadNull),
            Value::Integer(Some(v)) => {
                self.write_op(ApicaBytecode::LoadConst)?;
                self.write_u8(TypeBytecode::Int as u8)?;
                self.write_u64(*v as u64)
            }
            Value::Integer(None) => self.write_op(ApicaBytecode::LoadNull),
            Value::UnsignedInteger(Some(v)) => {
                self.write_op(ApicaBytecode::LoadConst)?;
                self.write_u8(TypeBytecode::UnsignedInt as u8)?;
                self.write_u64(*v)
            }
            Value::UnsignedInteger(None) => self.write_op(ApicaBytecode::LoadNull),
            Value::Float(Some(v)) => {
                self.write_op(ApicaBytecode::LoadConst)?;
                self.write_u8(TypeBytecode::Float as u8)?;
                self.write_f64(*v)
            }
            Value::Float(None) => self.write_op(ApicaBytecode::LoadNull),
            Value::Character(Some(v)) => {
                self.write_op(ApicaBytecode::LoadConst)?;
                self.write_u8(TypeBytecode::Char as u8)?;
                self.write_u32(*v)
            }
            Value::Character(None) => self.write_op(ApicaBytecode::LoadNull),
            Value::String(Some(v)) if let Some(index) = self.intern(v) => {
                self.write_op(ApicaBytecode::LoadText)?;
                self.write_u16(index)
            }
            Value::String(Some(v)) => {
                self.write_op(ApicaBytecode::LoadConst)?;
                self.write_u8(TypeBytecode::String as u8)?;
                self.write_string(v)
            }
            Value::String(None) => self.write_op(ApicaBytecode::LoadNull),
            Value::Type(tv) => self.write_type_value(tv),
            // A list of constants (`Enum.values()`).
            Value::List(list) if let Some(items) = &list.items => {
                for item in items {
                    self.write_value(item)?;
                }
                self.write_op(ApicaBytecode::BuildList)?;
                self.write_u32(items.len() as u32)?;
                self.write_type_value(&list.r#type)
            }
            _ => self.write_op(ApicaBytecode::LoadNull),
        }
    }

    /// Writes the distance of a forward jump, patched by [`Self::patch_jump`].
    #[inline]
    pub fn emit_jump_placeholder(&mut self) -> Result<u64, InternalError> {
        let offset = self.current_offset();
        let is_unconditional = self.last_op == (offset.wrapping_sub(1), ApicaBytecode::Jump as u8);
        self.jump_sites.push((offset, is_unconditional));
        self.write_u32(0xFFFF_FFFF)?;
        Ok(offset)
    }

    /// Writes a length or a distance that is not a jump (`TryBegin`, `Lambda`, an
    /// entrypoint…), patched by [`Self::patch_jump`].
    #[inline]
    pub fn emit_length_placeholder(&mut self) -> Result<u64, InternalError> {
        let offset = self.current_offset();
        self.write_u32(0xFFFF_FFFF)?;
        Ok(offset)
    }

    fn read_u32_at(&self, offset: u64) -> Option<u64> {
        let offset = offset as usize;
        let bytes = self.buffer.get(offset..offset + 4)?;
        Some(u64::from(u32::from_le_bytes(bytes.try_into().ok()?)))
    }

    /// Sends the jumps that land on a `Jump` straight to where it goes, and turns a `Jump` that
    /// lands on a `LoopBack` into that `LoopBack`. Called before anything moves the code.
    pub(super) fn thread_jumps(&mut self) {
        const JUMP: u8 = ApicaBytecode::Jump as u8;
        const LOOP_BACK: u8 = ApicaBytecode::LoopBack as u8;
        for (site, is_unconditional) in std::mem::take(&mut self.jump_sites) {
            let Some(distance) = self.read_u32_at(site) else { continue };
            let mut target = site + 4 + distance;
            // A chain of jumps is short; the bound guards against a loop of jumps.
            for _ in 0..16 {
                match self.buffer.get(target as usize) {
                    Some(&JUMP) => match self.read_u32_at(target + 1) {
                        Some(next) if target + 5 + next != target => target = target + 5 + next,
                        _ => break,
                    },
                    Some(&LOOP_BACK) if is_unconditional => {
                        let Some(back) = self.read_u32_at(target + 1) else { break };
                        let destination = target + 5 - back;
                        self.buffer[site as usize - 1] = LOOP_BACK;
                        let distance = (site + 4 - destination) as u32;
                        self.buffer[site as usize..site as usize + 4].copy_from_slice(&distance.to_le_bytes());
                        target = u64::MAX;
                        break;
                    }
                    _ => break,
                }
            }
            if target != site + 4 + distance {
                self.threaded_jumps += 1;
            }
            if target != u64::MAX {
                let distance = (target - (site + 4)) as u32;
                self.buffer[site as usize..site as usize + 4].copy_from_slice(&distance.to_le_bytes());
            }
        }
    }

    #[inline]
    pub fn patch_jump(&mut self, patch_offset: u64) -> Result<(), InternalError> {
        let end_offset = self.current_offset();
        let jump_distance = (end_offset - (patch_offset + 4)) as u32;
        let idx = patch_offset as usize;
        self.buffer[idx..idx + 4].copy_from_slice(&jump_distance.to_le_bytes());
        self.last_landing = end_offset;
        Ok(())
    }
}
