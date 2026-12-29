//! 平台 SCADA ↔ EdgeCtrl 的规范枚举、地址与数量映射（纯函数 + 单测）。

/// 点位采集/换算类型字典（与契约 §5 一致）
pub const DATA_TYPES: &[&str] = &[
    "bool", "int16", "uint16", "int32", "uint32", "int64", "float32", "float64", "string",
];

/// 协议/总线类型字典
pub const PROTOCOLS: &[&str] = &[
    "modbus_tcp",
    "modbus_rtu",
    "ethercat",
    "opc_ua",
    "mqtt",
    "s7",
    "iec104",
    "dlt645",
    "http_webhook",
    "simulator",
];

pub const QUALITIES: &[&str] = &["good", "uncertain", "bad", "stale", "unknown"];
pub const ACCESS_MODES: &[&str] = &["r", "rw", "w"];
pub const TASK_STATUSES: &[&str] = &[
    "queued",
    "running",
    "success",
    "failed",
    "cancelled",
    "timeout",
];

pub fn is_valid_data_type(v: &str) -> bool {
    DATA_TYPES.contains(&v)
}

pub fn is_valid_protocol(v: &str) -> bool {
    PROTOCOLS.contains(&v)
}

pub fn is_valid_quality(v: &str) -> bool {
    QUALITIES.contains(&v)
}

pub fn is_valid_access(v: &str) -> bool {
    ACCESS_MODES.contains(&v)
}

/// 按数据类型推导寄存器数量（允许 address_meta.wordCount / string 长度覆盖）
pub fn quantity_for_data_type(
    data_type: &str,
    word_count: Option<i32>,
    string_length: Option<i32>,
) -> Result<i16, String> {
    if let Some(wc) = word_count {
        if wc <= 0 || wc > 128 {
            return Err("wordCount 必须在 1..=128 之间".to_string());
        }
        return Ok(wc as i16);
    }
    let q = match data_type {
        "bool" | "int16" | "uint16" => 1,
        "int32" | "uint32" | "float32" => 2,
        "int64" | "float64" => 4,
        "string" => {
            let len = string_length.unwrap_or(32);
            if len <= 0 || len > 256 {
                return Err("string 长度必须在 1..=256 之间".to_string());
            }
            ((len + 1) / 2).max(1) as i16
        }
        other => return Err(format!("不支持的数据类型: {}", other)),
    };
    Ok(q)
}

/// 平台地址 → EdgeCtrl 规范地址（Modbus 等）；非 Modbus 原样透传。
/// 例：`4x:40001` → `holding:0`；`3x:30001` → `input:0`；`0x:00001` → `coil:0`；`1x:10001` → `discrete:0`
pub fn convert_address(protocol: &str, address: &str) -> Result<String, String> {
    let addr = address.trim();
    if addr.is_empty() {
        return Err("address 不能为空".to_string());
    }
    if !matches!(protocol, "modbus_tcp" | "modbus_rtu") {
        return Ok(addr.to_string());
    }
    // 已是 EdgeCtrl 规范格式则透传
    if let Some((kind, rest)) = addr.split_once(':') {
        if matches!(kind, "holding" | "input" | "coil" | "discrete") {
            if rest.parse::<u32>().is_ok() {
                return Ok(addr.to_string());
            }
            return Err(format!("非法 Modbus 偏移地址: {}", addr));
        }
    }
    let (prefix, num_str) = addr
        .split_once(':')
        .ok_or_else(|| format!("Modbus 地址应为 <区>:<地址> 形式: {}", addr))?;
    let num: u32 = num_str
        .parse()
        .map_err(|_| format!("Modbus 地址数字非法: {}", addr))?;
    let (edge_kind, base) = match prefix {
        "4x" => ("holding", 40001u32),
        "3x" => ("input", 30001u32),
        "1x" => ("discrete", 10001u32),
        "0x" => ("coil", 1u32),
        _ => return Err(format!("不支持的 Modbus 地址区: {}", prefix)),
    };
    if num < base || num > base + 9999 {
        return Err(format!("Modbus 地址超出范围: {}", addr));
    }
    Ok(format!("{}:{}", edge_kind, num - base))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_type_quantity_mapping() {
        assert_eq!(quantity_for_data_type("bool", None, None).unwrap(), 1);
        assert_eq!(quantity_for_data_type("float32", None, None).unwrap(), 2);
        assert_eq!(quantity_for_data_type("float64", None, None).unwrap(), 4);
        assert_eq!(quantity_for_data_type("string", None, Some(10)).unwrap(), 5);
        assert_eq!(quantity_for_data_type("int16", Some(3), None).unwrap(), 3);
        assert!(quantity_for_data_type("unknown", None, None).is_err());
    }

    #[test]
    fn modbus_address_conversion() {
        assert_eq!(convert_address("modbus_tcp", "4x:40001").unwrap(), "holding:0");
        assert_eq!(convert_address("modbus_tcp", "4x:40010").unwrap(), "holding:9");
        assert_eq!(convert_address("modbus_rtu", "3x:30001").unwrap(), "input:0");
        assert_eq!(convert_address("modbus_tcp", "0x:00001").unwrap(), "coil:0");
        assert_eq!(convert_address("modbus_tcp", "1x:10001").unwrap(), "discrete:0");
        assert_eq!(convert_address("modbus_tcp", "holding:5").unwrap(), "holding:5");
        assert!(convert_address("modbus_tcp", "4x:10").is_err());
        assert!(convert_address("modbus_tcp", "bad").is_err());
        assert_eq!(convert_address("opc_ua", "ns=2;s=Line1.Pump1.Speed").unwrap(), "ns=2;s=Line1.Pump1.Speed");
    }

    #[test]
    fn dictionary_checks() {
        assert!(is_valid_data_type("float32"));
        assert!(!is_valid_data_type("float"));
        assert!(is_valid_protocol("modbus_tcp"));
        assert!(!is_valid_protocol("can"));
        assert!(is_valid_quality("good"));
        assert!(is_valid_access("rw"));
        assert!(TASK_STATUSES.contains(&"timeout"));
    }
}