use anyhow::{bail, Result};
use std::collections::HashMap;

/// Parses a GNU `.mo` binary file and extracts `IDS_*` ship localization strings.
///
/// Replaces `'˙'` (`\u{02d9}`) with `'·'` (`\u{00b7}`) to match the existing pipeline,
/// and omits empty translations so missing-language fallback can apply.
pub fn parse_mo_ship_strings(data: &[u8]) -> Result<HashMap<String, String>> {
    if data.len() < 28 {
        bail!("MO file too short ({} bytes)", data.len());
    }

    let le_magic = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let is_le = match le_magic {
        0x9504_12de => true,
        0xde12_0495 => false,
        other => bail!("Invalid MO magic: 0x{other:08x}"),
    };

    let read_u32 = |offset: usize| -> u32 {
        let bytes: [u8; 4] = data[offset..offset + 4].try_into().unwrap();
        if is_le {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        }
    };

    let num_strings = read_u32(8) as usize;
    let orig_table_offset = read_u32(12) as usize;
    let trans_table_offset = read_u32(16) as usize;

    let table_bytes = num_strings
        .checked_mul(8)
        .ok_or_else(|| anyhow::anyhow!("MO string count overflow"))?;
    if orig_table_offset + table_bytes > data.len() || trans_table_offset + table_bytes > data.len()
    {
        bail!("MO string table out of bounds");
    }

    let mut result = HashMap::new();
    for i in 0..num_strings {
        let orig_len = read_u32(orig_table_offset + i * 8) as usize;
        let orig_off = read_u32(orig_table_offset + i * 8 + 4) as usize;
        let trans_len = read_u32(trans_table_offset + i * 8) as usize;
        let trans_off = read_u32(trans_table_offset + i * 8 + 4) as usize;

        if orig_off + orig_len > data.len() || trans_off + trans_len > data.len() {
            continue;
        }

        let msgid = std::str::from_utf8(&data[orig_off..orig_off + orig_len]).unwrap_or("");
        if !msgid.starts_with("IDS_") {
            continue;
        }

        let msgstr = std::str::from_utf8(&data[trans_off..trans_off + trans_len]).unwrap_or("");
        let normalized = msgstr.replace('\u{02d9}', "\u{00b7}");
        let trimmed = normalized.trim();
        if !trimmed.is_empty() {
            result.insert(msgid.to_string(), trimmed.to_string());
        }
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_little_endian_mo() {
        // Build minimal LE .mo with 2 entries: "IDS_PZSC719" -> "天津", "UI_FOO" -> "Bar"
        let origs = [b"IDS_PZSC719".as_slice(), b"UI_FOO".as_slice()];
        let trans = ["天\u{02d9}津".as_bytes(), b"Bar".as_slice()];

        let num = 2u32;
        let orig_table_off = 28u32;
        let trans_table_off = orig_table_off + num * 8;
        let mut buf = vec![0u8; trans_table_off as usize + (num as usize) * 8];

        buf[0..4].copy_from_slice(&0x9504_12deu32.to_le_bytes());
        buf[8..12].copy_from_slice(&num.to_le_bytes());
        buf[12..16].copy_from_slice(&orig_table_off.to_le_bytes());
        buf[16..20].copy_from_slice(&trans_table_off.to_le_bytes());

        for i in 0..2 {
            let off = buf.len() as u32;
            buf.extend_from_slice(origs[i]);
            buf.push(0);
            let t_off = orig_table_off as usize + i * 8;
            buf[t_off..t_off + 4].copy_from_slice(&(origs[i].len() as u32).to_le_bytes());
            buf[t_off + 4..t_off + 8].copy_from_slice(&off.to_le_bytes());

            let off2 = buf.len() as u32;
            buf.extend_from_slice(trans[i]);
            buf.push(0);
            let t_off2 = trans_table_off as usize + i * 8;
            buf[t_off2..t_off2 + 4].copy_from_slice(&(trans[i].len() as u32).to_le_bytes());
            buf[t_off2 + 4..t_off2 + 8].copy_from_slice(&off2.to_le_bytes());
        }

        let map = parse_mo_ship_strings(&buf).unwrap();
        assert_eq!(map.get("IDS_PZSC719").map(String::as_str), Some("天·津"));
        assert!(!map.contains_key("UI_FOO"));
    }
}
