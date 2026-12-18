use anyhow::{bail, Context, Result};
use std::collections::HashMap;

pub type ValueId = usize;

#[derive(Debug, Clone)]
pub enum PickleValue {
    None,
    Bool(bool),
    Int(i64),
    #[allow(dead_code)]
    Float(f64),
    String(String),
    Bytes(Vec<u8>),
    List(Vec<ValueId>),
    Dict(HashMap<String, ValueId>),
    Global(String, String),
}

pub struct PickleArena {
    values: Vec<PickleValue>,
}

impl PickleArena {
    pub fn new() -> Self {
        Self {
            values: Vec::with_capacity(65536),
        }
    }

    pub fn alloc(&mut self, val: PickleValue) -> ValueId {
        let id = self.values.len();
        self.values.push(val);
        id
    }

    pub fn get(&self, id: ValueId) -> &PickleValue {
        &self.values[id]
    }

    pub fn get_mut(&mut self, id: ValueId) -> &mut PickleValue {
        &mut self.values[id]
    }

    pub fn as_str(&self, id: ValueId) -> Option<&str> {
        match self.get(id) {
            PickleValue::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_i64(&self, id: ValueId) -> Option<i64> {
        match self.get(id) {
            PickleValue::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_dict(&self, id: ValueId) -> Option<&HashMap<String, ValueId>> {
        match self.get(id) {
            PickleValue::Dict(d) => Some(d),
            _ => None,
        }
    }
}

fn decode_latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

fn decode_key(val: &PickleValue) -> String {
    match val {
        PickleValue::String(s) => s.clone(),
        PickleValue::Int(i) => i.to_string(),
        PickleValue::Bool(b) => b.to_string(),
        PickleValue::Bytes(b) => decode_latin1(b),
        _ => String::new(),
    }
}

/// Parses a Python pickle stream (protocols 0..=5) into a `PickleArena`.
///
/// Custom class instances (`REDUCE`, `NEWOBJ`, `NEWOBJ_EX`, `INST`, `OBJ` + `BUILD`)
/// are represented as `PickleValue::Dict`, matching `o.__dict__`.
pub fn parse_pickle(data: &[u8]) -> Result<(PickleArena, ValueId)> {
    let mut vm = PickleVm {
        data,
        pos: 0,
        arena: PickleArena::new(),
        stack: Vec::with_capacity(256),
        marks: Vec::with_capacity(64),
        memo: HashMap::with_capacity(4096),
    };
    let root = vm.run()?;
    Ok((vm.arena, root))
}

struct PickleVm<'a> {
    data: &'a [u8],
    pos: usize,
    arena: PickleArena,
    stack: Vec<ValueId>,
    marks: Vec<usize>,
    memo: HashMap<u32, ValueId>,
}

const IGNORED_ATTRS: &[&str] = &[
    "Cameras",
    "DockCamera",
    "damageDistribution",
    "salvoParams",
];

impl<'a> PickleVm<'a> {
    fn read_u8(&mut self) -> Result<u8> {
        if self.pos >= self.data.len() {
            bail!("Unexpected EOF in pickle at {}", self.pos);
        }
        let b = self.data[self.pos];
        self.pos += 1;
        Ok(b)
    }

    fn read_bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.pos + n > self.data.len() {
            bail!("Unexpected EOF reading {} bytes at {}", n, self.pos);
        }
        let slice = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    fn read_line(&mut self) -> Result<&'a [u8]> {
        let start = self.pos;
        while self.pos < self.data.len() {
            if self.data[self.pos] == b'\n' {
                let line = &self.data[start..self.pos];
                self.pos += 1;
                return Ok(line);
            }
            self.pos += 1;
        }
        bail!("Unexpected EOF reading line from {}", start);
    }

    fn read_u16_le(&mut self) -> Result<u16> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn read_u32_le(&mut self) -> Result<u32> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32_le(&mut self) -> Result<i32> {
        let b = self.read_bytes(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_u64_le(&mut self) -> Result<u64> {
        let b = self.read_bytes(8)?;
        Ok(u64::from_le_bytes(b.try_into().unwrap()))
    }

    fn read_f64_be(&mut self) -> Result<f64> {
        let b = self.read_bytes(8)?;
        Ok(f64::from_be_bytes(b.try_into().unwrap()))
    }

    fn pop(&mut self) -> Result<ValueId> {
        self.stack
            .pop()
            .context("Pickle stack underflow")
    }

    fn pop_mark(&mut self) -> Result<Vec<ValueId>> {
        let mark = self.marks.pop().context("Pickle mark stack underflow")?;
        if mark > self.stack.len() {
            bail!("Invalid pickle mark position");
        }
        Ok(self.stack.drain(mark..).collect())
    }

    fn set_items(&mut self, dict_id: ValueId, items: Vec<ValueId>) -> Result<()> {
        if items.len() % 2 != 0 {
            bail!("Odd number of items for DICT/SETITEMS");
        }
        let mut pairs = Vec::with_capacity(items.len() / 2);
        for chunk in items.chunks_exact(2) {
            let key = decode_key(self.arena.get(chunk[0]));
            pairs.push((key, chunk[1]));
        }
        if let PickleValue::Dict(map) = self.arena.get_mut(dict_id) {
            for (k, v) in pairs {
                map.insert(k, v);
            }
        }
        Ok(())
    }

    fn apply_build(&mut self, inst_id: ValueId, state_id: ValueId) {
        let state_clone = self.arena.get(state_id).clone();
        match state_clone {
            PickleValue::Dict(state_map) => {
                if let PickleValue::Dict(inst_map) = self.arena.get_mut(inst_id) {
                    for (k, v) in state_map {
                        if !IGNORED_ATTRS.contains(&k.as_str()) {
                            inst_map.insert(k, v);
                        }
                    }
                }
            }
            PickleValue::List(tuple_items) => {
                for item_id in tuple_items {
                    if let PickleValue::Dict(sub_map) = self.arena.get(item_id).clone() {
                        if let PickleValue::Dict(inst_map) = self.arena.get_mut(inst_id) {
                            for (k, v) in sub_map {
                                if !IGNORED_ATTRS.contains(&k.as_str()) {
                                    inst_map.insert(k, v);
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn run(&mut self) -> Result<ValueId> {
        loop {
            let op = self.read_u8()?;
            match op {
                // PROTO
                0x80 => {
                    let _proto = self.read_u8()?;
                }
                // FRAME
                0x95 => {
                    let _len = self.read_u64_le()?;
                }
                // STOP '.'
                b'.' => {
                    return self.pop();
                }
                // MARK '('
                b'(' => {
                    self.marks.push(self.stack.len());
                }
                // POP '0'
                b'0' => {
                    self.pop()?;
                }
                // POP_MARK '1'
                b'1' => {
                    self.pop_mark()?;
                }
                // DUP '2'
                b'2' => {
                    let top = *self.stack.last().context("DUP on empty stack")?;
                    self.stack.push(top);
                }
                // NONE 'N'
                b'N' => {
                    let id = self.arena.alloc(PickleValue::None);
                    self.stack.push(id);
                }
                // NEWTRUE 0x88
                0x88 => {
                    let id = self.arena.alloc(PickleValue::Bool(true));
                    self.stack.push(id);
                }
                // NEWFALSE 0x89
                0x89 => {
                    let id = self.arena.alloc(PickleValue::Bool(false));
                    self.stack.push(id);
                }
                // INT 'I'
                b'I' => {
                    let line = std::str::from_utf8(self.read_line()?)?;
                    let id = match line {
                        "00" => self.arena.alloc(PickleValue::Bool(false)),
                        "01" => self.arena.alloc(PickleValue::Bool(true)),
                        s => {
                            let val: i64 = s.parse().context("Invalid INT literal")?;
                            self.arena.alloc(PickleValue::Int(val))
                        }
                    };
                    self.stack.push(id);
                }
                // BININT 'J'
                b'J' => {
                    let val = self.read_i32_le()? as i64;
                    let id = self.arena.alloc(PickleValue::Int(val));
                    self.stack.push(id);
                }
                // BININT1 'K'
                b'K' => {
                    let val = self.read_u8()? as i64;
                    let id = self.arena.alloc(PickleValue::Int(val));
                    self.stack.push(id);
                }
                // BININT2 'M'
                b'M' => {
                    let val = self.read_u16_le()? as i64;
                    let id = self.arena.alloc(PickleValue::Int(val));
                    self.stack.push(id);
                }
                // LONG 'L'
                b'L' => {
                    let line = std::str::from_utf8(self.read_line()?)?;
                    let trimmed = line.strip_suffix('L').unwrap_or(line);
                    let val: i64 = trimmed.parse().unwrap_or(0);
                    let id = self.arena.alloc(PickleValue::Int(val));
                    self.stack.push(id);
                }
                // LONG1 0x8a
                0x8a => {
                    let n = self.read_u8()? as usize;
                    let bytes = self.read_bytes(n)?;
                    let val = decode_long_le(bytes);
                    let id = self.arena.alloc(PickleValue::Int(val));
                    self.stack.push(id);
                }
                // LONG4 0x8b
                0x8b => {
                    let n = self.read_i32_le()? as usize;
                    let bytes = self.read_bytes(n)?;
                    let val = decode_long_le(bytes);
                    let id = self.arena.alloc(PickleValue::Int(val));
                    self.stack.push(id);
                }
                // FLOAT 'F'
                b'F' => {
                    let line = std::str::from_utf8(self.read_line()?)?;
                    let val: f64 = line.parse().unwrap_or(0.0);
                    let id = self.arena.alloc(PickleValue::Float(val));
                    self.stack.push(id);
                }
                // BINFLOAT 'G'
                b'G' => {
                    let val = self.read_f64_be()?;
                    let id = self.arena.alloc(PickleValue::Float(val));
                    self.stack.push(id);
                }
                // STRING 'S'
                b'S' => {
                    let line = self.read_line()?;
                    let s = unquote_python_string(line);
                    let id = self.arena.alloc(PickleValue::String(s));
                    self.stack.push(id);
                }
                // BINSTRING 'T'
                b'T' => {
                    let len = self.read_i32_le()? as usize;
                    let bytes = self.read_bytes(len)?;
                    let s = decode_latin1(bytes);
                    let id = self.arena.alloc(PickleValue::String(s));
                    self.stack.push(id);
                }
                // SHORT_BINSTRING 'U'
                b'U' => {
                    let len = self.read_u8()? as usize;
                    let bytes = self.read_bytes(len)?;
                    let s = decode_latin1(bytes);
                    let id = self.arena.alloc(PickleValue::String(s));
                    self.stack.push(id);
                }
                // UNICODE 'V'
                b'V' => {
                    let line = std::str::from_utf8(self.read_line()?)?;
                    let id = self.arena.alloc(PickleValue::String(line.to_string()));
                    self.stack.push(id);
                }
                // BINUNICODE 'X'
                b'X' => {
                    let len = self.read_u32_le()? as usize;
                    let bytes = self.read_bytes(len)?;
                    let s = String::from_utf8_lossy(bytes).into_owned();
                    let id = self.arena.alloc(PickleValue::String(s));
                    self.stack.push(id);
                }
                // SHORT_BINUNICODE 0x8c
                0x8c => {
                    let len = self.read_u8()? as usize;
                    let bytes = self.read_bytes(len)?;
                    let s = String::from_utf8_lossy(bytes).into_owned();
                    let id = self.arena.alloc(PickleValue::String(s));
                    self.stack.push(id);
                }
                // BINUNICODE8 0x8d
                0x8d => {
                    let len = self.read_u64_le()? as usize;
                    let bytes = self.read_bytes(len)?;
                    let s = String::from_utf8_lossy(bytes).into_owned();
                    let id = self.arena.alloc(PickleValue::String(s));
                    self.stack.push(id);
                }
                // BINBYTES 'B'
                b'B' => {
                    let len = self.read_u32_le()? as usize;
                    let bytes = self.read_bytes(len)?.to_vec();
                    let id = self.arena.alloc(PickleValue::Bytes(bytes));
                    self.stack.push(id);
                }
                // SHORT_BINBYTES 'C'
                b'C' => {
                    let len = self.read_u8()? as usize;
                    let bytes = self.read_bytes(len)?.to_vec();
                    let id = self.arena.alloc(PickleValue::Bytes(bytes));
                    self.stack.push(id);
                }
                // BINBYTES8 0x8e | BYTEARRAY8 0x96
                0x8e | 0x96 => {
                    let len = self.read_u64_le()? as usize;
                    let bytes = self.read_bytes(len)?.to_vec();
                    let id = self.arena.alloc(PickleValue::Bytes(bytes));
                    self.stack.push(id);
                }
                // EMPTY_LIST ']'
                b']' => {
                    let id = self.arena.alloc(PickleValue::List(Vec::new()));
                    self.stack.push(id);
                }
                // LIST 'l'
                b'l' => {
                    let items = self.pop_mark()?;
                    let id = self.arena.alloc(PickleValue::List(items));
                    self.stack.push(id);
                }
                // APPEND 'a'
                b'a' => {
                    let val = self.pop()?;
                    let list_id = *self.stack.last().context("APPEND on empty stack")?;
                    if let PickleValue::List(list) = self.arena.get_mut(list_id) {
                        list.push(val);
                    }
                }
                // APPENDS 'e'
                b'e' => {
                    let items = self.pop_mark()?;
                    let list_id = *self.stack.last().context("APPENDS on empty stack")?;
                    if let PickleValue::List(list) = self.arena.get_mut(list_id) {
                        list.extend(items);
                    }
                }
                // EMPTY_TUPLE ')'
                b')' => {
                    let id = self.arena.alloc(PickleValue::List(Vec::new()));
                    self.stack.push(id);
                }
                // TUPLE 't'
                b't' => {
                    let items = self.pop_mark()?;
                    let id = self.arena.alloc(PickleValue::List(items));
                    self.stack.push(id);
                }
                // TUPLE1 0x85
                0x85 => {
                    let a = self.pop()?;
                    let id = self.arena.alloc(PickleValue::List(vec![a]));
                    self.stack.push(id);
                }
                // TUPLE2 0x86
                0x86 => {
                    let b = self.pop()?;
                    let a = self.pop()?;
                    let id = self.arena.alloc(PickleValue::List(vec![a, b]));
                    self.stack.push(id);
                }
                // TUPLE3 0x87
                0x87 => {
                    let c = self.pop()?;
                    let b = self.pop()?;
                    let a = self.pop()?;
                    let id = self.arena.alloc(PickleValue::List(vec![a, b, c]));
                    self.stack.push(id);
                }
                // EMPTY_DICT '}'
                b'}' => {
                    let id = self.arena.alloc(PickleValue::Dict(HashMap::new()));
                    self.stack.push(id);
                }
                // DICT 'd'
                b'd' => {
                    let items = self.pop_mark()?;
                    let id = self.arena.alloc(PickleValue::Dict(HashMap::new()));
                    self.set_items(id, items)?;
                    self.stack.push(id);
                }
                // SETITEM 's'
                b's' => {
                    let val = self.pop()?;
                    let key_id = self.pop()?;
                    let dict_id = *self.stack.last().context("SETITEM on empty stack")?;
                    let key = decode_key(self.arena.get(key_id));
                    if let PickleValue::Dict(map) = self.arena.get_mut(dict_id) {
                        map.insert(key, val);
                    }
                }
                // SETITEMS 'u'
                b'u' => {
                    let items = self.pop_mark()?;
                    let dict_id = *self.stack.last().context("SETITEMS on empty stack")?;
                    self.set_items(dict_id, items)?;
                }
                // EMPTY_SET 0x8f
                0x8f => {
                    let id = self.arena.alloc(PickleValue::List(Vec::new()));
                    self.stack.push(id);
                }
                // ADDITEMS 0x90
                0x90 => {
                    let items = self.pop_mark()?;
                    let set_id = *self.stack.last().context("ADDITEMS on empty stack")?;
                    if let PickleValue::List(list) = self.arena.get_mut(set_id) {
                        list.extend(items);
                    }
                }
                // FROZENSET 0x91
                0x91 => {
                    let items = self.pop_mark()?;
                    let id = self.arena.alloc(PickleValue::List(items));
                    self.stack.push(id);
                }
                // GET 'g'
                b'g' => {
                    let line = std::str::from_utf8(self.read_line()?)?;
                    let idx: u32 = line.parse().context("Invalid GET index")?;
                    let id = *self.memo.get(&idx).context("Missing GET memo entry")?;
                    self.stack.push(id);
                }
                // BINGET 'h'
                b'h' => {
                    let idx = self.read_u8()? as u32;
                    let id = *self.memo.get(&idx).context("Missing BINGET memo entry")?;
                    self.stack.push(id);
                }
                // LONG_BINGET 'j'
                b'j' => {
                    let idx = self.read_u32_le()?;
                    let id = *self
                        .memo
                        .get(&idx)
                        .context("Missing LONG_BINGET memo entry")?;
                    self.stack.push(id);
                }
                // PUT 'p'
                b'p' => {
                    let line = std::str::from_utf8(self.read_line()?)?;
                    let idx: u32 = line.parse().context("Invalid PUT index")?;
                    let top = *self.stack.last().context("PUT on empty stack")?;
                    self.memo.insert(idx, top);
                }
                // BINPUT 'q'
                b'q' => {
                    let idx = self.read_u8()? as u32;
                    let top = *self.stack.last().context("BINPUT on empty stack")?;
                    self.memo.insert(idx, top);
                }
                // LONG_BINPUT 'r'
                b'r' => {
                    let idx = self.read_u32_le()?;
                    let top = *self.stack.last().context("LONG_BINPUT on empty stack")?;
                    self.memo.insert(idx, top);
                }
                // MEMOIZE 0x94
                0x94 => {
                    let idx = self.memo.len() as u32;
                    let top = *self.stack.last().context("MEMOIZE on empty stack")?;
                    self.memo.insert(idx, top);
                }
                // GLOBAL 'c'
                b'c' => {
                    let module = std::str::from_utf8(self.read_line()?)?.to_string();
                    let name = std::str::from_utf8(self.read_line()?)?.to_string();
                    let id = self.arena.alloc(PickleValue::Global(module, name));
                    self.stack.push(id);
                }
                // STACK_GLOBAL 0x93
                0x93 => {
                    let name_id = self.pop()?;
                    let mod_id = self.pop()?;
                    let name = self.arena.as_str(name_id).unwrap_or("").to_string();
                    let module = self.arena.as_str(mod_id).unwrap_or("").to_string();
                    let id = self.arena.alloc(PickleValue::Global(module, name));
                    self.stack.push(id);
                }
                // INST 'i'
                b'i' => {
                    let _module = self.read_line()?;
                    let _name = self.read_line()?;
                    let _args = self.pop_mark()?;
                    let id = self.arena.alloc(PickleValue::Dict(HashMap::new()));
                    self.stack.push(id);
                }
                // OBJ 'o'
                b'o' => {
                    let _items = self.pop_mark()?;
                    let id = self.arena.alloc(PickleValue::Dict(HashMap::new()));
                    self.stack.push(id);
                }
                // NEWOBJ 0x81
                0x81 => {
                    let _args = self.pop()?;
                    let _cls = self.pop()?;
                    let id = self.arena.alloc(PickleValue::Dict(HashMap::new()));
                    self.stack.push(id);
                }
                // NEWOBJ_EX 0x92
                0x92 => {
                    let _kwargs = self.pop()?;
                    let _args = self.pop()?;
                    let _cls = self.pop()?;
                    let id = self.arena.alloc(PickleValue::Dict(HashMap::new()));
                    self.stack.push(id);
                }
                // REDUCE 'R'
                b'R' => {
                    let args_id = self.pop()?;
                    let func_id = self.pop()?;
                    let result_id = self.handle_reduce(func_id, args_id);
                    self.stack.push(result_id);
                }
                // BUILD 'b'
                b'b' => {
                    let state_id = self.pop()?;
                    let inst_id = *self.stack.last().context("BUILD on empty stack")?;
                    self.apply_build(inst_id, state_id);
                }
                other => {
                    bail!("Unsupported pickle opcode 0x{:02x} at offset {}", other, self.pos - 1);
                }
            }
        }
    }

    fn handle_reduce(&mut self, func_id: ValueId, args_id: ValueId) -> ValueId {
        if let PickleValue::Global(module, name) = self.arena.get(func_id).clone() {
            if module == "_codecs" && name == "encode" {
                if let PickleValue::List(args) = self.arena.get(args_id) {
                    if let Some(&first) = args.first() {
                        if let PickleValue::String(s) = self.arena.get(first) {
                            let bytes: Vec<u8> = s.chars().map(|c| c as u8).collect();
                            return self.arena.alloc(PickleValue::Bytes(bytes));
                        }
                    }
                }
            } else if (module == "builtins" || module == "__builtin__") && name == "set" {
                if let PickleValue::List(args) = self.arena.get(args_id) {
                    if let Some(&first) = args.first() {
                        return first;
                    }
                }
            }
        }
        self.arena.alloc(PickleValue::Dict(HashMap::new()))
    }
}

fn decode_long_le(bytes: &[u8]) -> i64 {
    if bytes.is_empty() {
        return 0;
    }
    let sign = if bytes[bytes.len() - 1] & 0x80 != 0 {
        0xffu8
    } else {
        0x00u8
    };
    let mut buf = [sign; 8];
    let n = bytes.len().min(8);
    buf[..n].copy_from_slice(&bytes[..n]);
    i64::from_le_bytes(buf)
}

fn unquote_python_string(line: &[u8]) -> String {
    let inner = if line.len() >= 2
        && ((line[0] == b'\'' && line[line.len() - 1] == b'\'')
            || (line[0] == b'"' && line[line.len() - 1] == b'"'))
    {
        &line[1..line.len() - 1]
    } else {
        line
    };
    decode_latin1(inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_protocol2_object_with_build() {
        // Protocol 2: \x80\x02
        // GLOBAL 'GameParams\nGPData\n'
        // EMPTY_TUPLE ')'
        // NEWOBJ '\x81'
        // EMPTY_DICT '}'
        // SHORT_BINUNICODE 'id'
        // BININT 12345
        // SETITEM 's'
        // BUILD 'b'
        // STOP '.'
        let mut p = vec![0x80, 0x02, b'c'];
        p.extend_from_slice(b"GameParams\nGPData\n");
        p.extend_from_slice(&[b')', 0x81, b'}', 0x8c, 2, b'i', b'd', b'J']);
        p.extend_from_slice(&12345i32.to_le_bytes());
        p.extend_from_slice(&[b's', b'b', b'.']);

        let (arena, root) = parse_pickle(&p).unwrap();
        let dict = arena.as_dict(root).unwrap();
        assert_eq!(arena.as_i64(dict["id"]), Some(12345));
    }
}
