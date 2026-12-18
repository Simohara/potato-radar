use anyhow::{bail, Context, Result};
use flate2::read::ZlibDecoder;
use std::io::Read;

use crate::pickle::{PickleArena, PickleValue, ValueId};

/// Decrypts `GameParams*.data` by reversing byte order and zlib-decompressing.
pub fn decompress_game_params(raw: &[u8]) -> Result<Vec<u8>> {
    let reversed: Vec<u8> = raw.iter().copied().rev().collect();
    let mut decoder = ZlibDecoder::new(&reversed[..]);
    let mut decompressed = Vec::new();
    decoder
        .read_to_end(&mut decompressed)
        .context("Failed to zlib-decompress GameParams data")?;
    Ok(decompressed)
}

/// Extracts the root layer dictionary from a parsed `GameParams` pickle payload.
///
/// Matches the Python `get_root_layer` logic:
/// - If root is a list/tuple: looks for an element that is a dict containing `""` (WG),
///   otherwise returns index 0 (Lesta).
/// - If root is a dict: if it contains `""` as a dict, returns that sub-dict, else itself.
pub fn extract_root_layer<'a>(arena: &'a PickleArena, root: ValueId) -> Result<ValueId> {
    match arena.get(root) {
        PickleValue::List(items) => {
            for &elem in items {
                if let PickleValue::Dict(map) = arena.get(elem) {
                    if let Some(&inner) = map.get("") {
                        if matches!(arena.get(inner), PickleValue::Dict(_)) {
                            return Ok(inner);
                        }
                    }
                }
            }
            items
                .first()
                .copied()
                .ok_or_else(|| anyhow::anyhow!("GameParams root list is empty"))
        }
        PickleValue::Dict(map) => {
            if let Some(&inner) = map.get("") {
                if matches!(arena.get(inner), PickleValue::Dict(_)) {
                    return Ok(inner);
                }
            }
            Ok(root)
        }
        _ => bail!("Unexpected GameParams root type"),
    }
}
