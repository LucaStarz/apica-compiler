use std::collections::HashMap;
use apica_common::values::u32::ValueU32;
use apica_common::values::value::Value;

pub fn constants() -> HashMap<&'static str, Value> {
    HashMap::from([
        ("KEY_Q", Value::U32(ValueU32::with_value(16))),
        ("KEY_W", Value::U32(ValueU32::with_value(17))),
        ("KEY_E", Value::U32(ValueU32::with_value(18))),
        ("KEY_R", Value::U32(ValueU32::with_value(19))),
        ("KEY_T", Value::U32(ValueU32::with_value(20))),
        ("KEY_Y", Value::U32(ValueU32::with_value(21))),
        ("KEY_U", Value::U32(ValueU32::with_value(22))),
        ("KEY_I", Value::U32(ValueU32::with_value(23))),
        ("KEY_O", Value::U32(ValueU32::with_value(24))),
        ("KEY_P", Value::U32(ValueU32::with_value(25))),

        ("KEY_A", Value::U32(ValueU32::with_value(30))),
        ("KEY_S", Value::U32(ValueU32::with_value(31))),
        ("KEY_D", Value::U32(ValueU32::with_value(32))),
        ("KEY_F", Value::U32(ValueU32::with_value(33))),
        ("KEY_G", Value::U32(ValueU32::with_value(34))),
        ("KEY_H", Value::U32(ValueU32::with_value(35))),
        ("KEY_J", Value::U32(ValueU32::with_value(36))),
        ("KEY_K", Value::U32(ValueU32::with_value(37))),
        ("KEY_L", Value::U32(ValueU32::with_value(38))),

        ("KEY_Z", Value::U32(ValueU32::with_value(44))),
        ("KEY_X", Value::U32(ValueU32::with_value(45))),
        ("KEY_C", Value::U32(ValueU32::with_value(46))),
        ("KEY_V", Value::U32(ValueU32::with_value(47))),
        ("KEY_B", Value::U32(ValueU32::with_value(48))),
        ("KEY_N", Value::U32(ValueU32::with_value(49))),
        ("KEY_M", Value::U32(ValueU32::with_value(50))),
    ])
}