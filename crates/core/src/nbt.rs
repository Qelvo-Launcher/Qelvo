//! NBT (Named Binary Tag) parsing and writing, with gzip/zlib support and
//! helpers for `.schem`, `.litematic`, `level.dat` and world metadata.

use anyhow::{Context, Result, bail};
use flate2::Compression;
use flate2::read::{GzDecoder, ZlibDecoder};
use flate2::write::{GzEncoder, ZlibEncoder};
use std::collections::BTreeMap;
use std::io::{Read, Write};

#[derive(Clone, Debug, PartialEq)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(String),
    List { element_type: u8, items: Vec<Tag> },
    Compound(BTreeMap<String, Tag>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Tag::Byte(v) => Some(*v as i64),
            Tag::Short(v) => Some(*v as i64),
            Tag::Int(v) => Some(*v as i64),
            Tag::Long(v) => Some(*v),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Tag::Float(v) => Some(*v as f64),
            Tag::Double(v) => Some(*v),
            _ => self.as_i64().map(|v| v as f64),
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Tag::String(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_compound(&self) -> Option<&BTreeMap<String, Tag>> {
        match self {
            Tag::Compound(map) => Some(map),
            _ => None,
        }
    }
    pub fn as_compound_mut(&mut self) -> Option<&mut BTreeMap<String, Tag>> {
        match self {
            Tag::Compound(map) => Some(map),
            _ => None,
        }
    }
    pub fn get(&self, key: &str) -> Option<&Tag> {
        self.as_compound()?.get(key)
    }
    pub fn get_path(&self, path: &str) -> Option<&Tag> {
        let mut current = self;
        for part in path.split('.') {
            current = current.get(part)?;
        }
        Some(current)
    }
    pub fn list_items(&self) -> &[Tag] {
        match self {
            Tag::List { items, .. } => items,
            _ => &[],
        }
    }
    pub fn type_id(&self) -> u8 {
        match self {
            Tag::Byte(_) => 1,
            Tag::Short(_) => 2,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
            Tag::Float(_) => 5,
            Tag::Double(_) => 6,
            Tag::ByteArray(_) => 7,
            Tag::String(_) => 8,
            Tag::List { .. } => 9,
            Tag::Compound(_) => 10,
            Tag::IntArray(_) => 11,
            Tag::LongArray(_) => 12,
        }
    }
    pub fn type_name(&self) -> &'static str {
        match self.type_id() {
            1 => "Byte",
            2 => "Short",
            3 => "Int",
            4 => "Long",
            5 => "Float",
            6 => "Double",
            7 => "ByteArray",
            8 => "String",
            9 => "List",
            10 => "Compound",
            11 => "IntArray",
            12 => "LongArray",
            _ => "Unknown",
        }
    }
}

/// Guard against malformed NBT claiming enormous allocations.
const MAX_DEPTH: usize = 512;
const MAX_ELEMENTS: usize = 16_000_000;

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn read_u8(&mut self) -> Result<u8> {
        let byte = *self
            .data
            .get(self.pos)
            .context(t!("core.nbt.unexpected_end_of_nbt_data"))?;
        self.pos += 1;
        Ok(byte)
    }
    fn read_exact(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(len)
            .context(t!("core.nbt.nbt_length_overflow"))?;
        let slice = self
            .data
            .get(self.pos..end)
            .context(t!("core.nbt.unexpected_end_of_nbt_data"))?;
        self.pos = end;
        Ok(slice)
    }
    fn read_u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.read_exact(2)?.try_into().unwrap()))
    }
    fn read_i32(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.read_exact(4)?.try_into().unwrap()))
    }
    fn read_i64(&mut self) -> Result<i64> {
        Ok(i64::from_be_bytes(self.read_exact(8)?.try_into().unwrap()))
    }
    fn read_len(&mut self) -> Result<usize> {
        let len = self.read_i32()?;
        if len < 0 || len as usize > MAX_ELEMENTS {
            bail!("{}", t!("core.nbt.invalid_nbt_length", len = (len)));
        }
        Ok(len as usize)
    }
    fn read_string(&mut self) -> Result<String> {
        let len = self.read_u16()? as usize;
        let bytes = self.read_exact(len)?;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }
    fn read_payload(&mut self, tag_type: u8, depth: usize) -> Result<Tag> {
        if depth > MAX_DEPTH {
            bail!("{}", t!("core.nbt.nbt_nesting_too_deep"));
        }
        Ok(match tag_type {
            1 => Tag::Byte(self.read_u8()? as i8),
            2 => Tag::Short(self.read_u16()? as i16),
            3 => Tag::Int(self.read_i32()?),
            4 => Tag::Long(self.read_i64()?),
            5 => Tag::Float(f32::from_be_bytes(self.read_exact(4)?.try_into().unwrap())),
            6 => Tag::Double(f64::from_be_bytes(self.read_exact(8)?.try_into().unwrap())),
            7 => {
                let len = self.read_len()?;
                let bytes = self.read_exact(len)?;
                Tag::ByteArray(bytes.iter().map(|b| *b as i8).collect())
            }
            8 => Tag::String(self.read_string()?),
            9 => {
                let element_type = self.read_u8()?;
                let len = self.read_len()?;
                let mut items = Vec::with_capacity(len.min(4096));
                for _ in 0..len {
                    items.push(self.read_payload(element_type, depth + 1)?);
                }
                Tag::List {
                    element_type,
                    items,
                }
            }
            10 => {
                let mut map = BTreeMap::new();
                loop {
                    let kind = self.read_u8()?;
                    if kind == 0 {
                        break;
                    }
                    let name = self.read_string()?;
                    let value = self.read_payload(kind, depth + 1)?;
                    map.insert(name, value);
                }
                Tag::Compound(map)
            }
            11 => {
                let len = self.read_len()?;
                let mut items = Vec::with_capacity(len.min(4096));
                for _ in 0..len {
                    items.push(self.read_i32()?);
                }
                Tag::IntArray(items)
            }
            12 => {
                let len = self.read_len()?;
                let mut items = Vec::with_capacity(len.min(4096));
                for _ in 0..len {
                    items.push(self.read_i64()?);
                }
                Tag::LongArray(items)
            }
            other => bail!("{}", t!("core.nbt.unknown_nbt_tag_type", other = (other))),
        })
    }
}

/// Parse uncompressed NBT bytes into a root compound. A root tag id of 0 with
/// no payload yields an empty compound.
pub fn parse_nbt(data: &[u8]) -> Result<Tag> {
    let mut reader = Reader::new(data);
    let root_type = reader.read_u8()?;
    if root_type == 0 {
        return Ok(Tag::Compound(BTreeMap::new()));
    }
    let _root_name = reader.read_string()?;
    reader.read_payload(root_type, 0)
}

/// Parse NBT from a file, automatically detecting gzip (1f 8b), zlib (78 xx)
/// or raw uncompressed bytes.
pub fn read_nbt_file(path: &std::path::Path) -> Result<Tag> {
    let raw = std::fs::read(path)
        .with_context(|| t!("core.nbt.could_not_read_nbt_file", arg0 = (path.display())))?;
    decode_nbt_bytes(&raw)
}

pub fn decode_nbt_bytes(raw: &[u8]) -> Result<Tag> {
    if raw.starts_with(&[0x1f, 0x8b]) {
        let mut decoder = GzDecoder::new(raw);
        let mut out = Vec::new();
        decoder
            .read_to_end(&mut out)
            .context(t!("core.nbt.nbt_gzip_decompression_failed"))?;
        parse_nbt(&out)
    } else if raw.len() >= 2 && raw[0] == 0x78 && matches!(raw[1], 0x01 | 0x5e | 0x9c | 0xda) {
        let mut decoder = ZlibDecoder::new(raw);
        let mut out = Vec::new();
        decoder
            .read_to_end(&mut out)
            .context(t!("core.nbt.nbt_zlib_decompression_failed"))?;
        parse_nbt(&out)
    } else {
        parse_nbt(raw)
    }
}

struct Writer {
    out: Vec<u8>,
}

impl Writer {
    fn new() -> Self {
        Self { out: Vec::new() }
    }
    fn write_payload(&mut self, tag: &Tag) {
        match tag {
            Tag::Byte(v) => self.out.push(*v as u8),
            Tag::Short(v) => self.out.extend_from_slice(&v.to_be_bytes()),
            Tag::Int(v) => self.out.extend_from_slice(&v.to_be_bytes()),
            Tag::Long(v) => self.out.extend_from_slice(&v.to_be_bytes()),
            Tag::Float(v) => self.out.extend_from_slice(&v.to_be_bytes()),
            Tag::Double(v) => self.out.extend_from_slice(&v.to_be_bytes()),
            Tag::ByteArray(items) => {
                self.out
                    .extend_from_slice(&(items.len() as i32).to_be_bytes());
                self.out.extend(items.iter().map(|b| *b as u8));
            }
            Tag::String(s) => {
                let bytes = s.as_bytes();
                self.out
                    .extend_from_slice(&(bytes.len().min(u16::MAX as usize) as u16).to_be_bytes());
                self.out
                    .extend_from_slice(&bytes[..bytes.len().min(u16::MAX as usize)]);
            }
            Tag::List {
                element_type,
                items,
            } => {
                let element_type = if items.is_empty() { 0 } else { *element_type };
                self.out.push(element_type);
                self.out
                    .extend_from_slice(&(items.len() as i32).to_be_bytes());
                for item in items {
                    self.write_payload(item);
                }
            }
            Tag::Compound(map) => {
                for (name, value) in map {
                    self.out.push(value.type_id());
                    let bytes = name.as_bytes();
                    self.out.extend_from_slice(
                        &(bytes.len().min(u16::MAX as usize) as u16).to_be_bytes(),
                    );
                    self.out
                        .extend_from_slice(&bytes[..bytes.len().min(u16::MAX as usize)]);
                    self.write_payload(value);
                }
                self.out.push(0);
            }
            Tag::IntArray(items) => {
                self.out
                    .extend_from_slice(&(items.len() as i32).to_be_bytes());
                for v in items {
                    self.out.extend_from_slice(&v.to_be_bytes());
                }
            }
            Tag::LongArray(items) => {
                self.out
                    .extend_from_slice(&(items.len() as i32).to_be_bytes());
                for v in items {
                    self.out.extend_from_slice(&v.to_be_bytes());
                }
            }
        }
    }
}

pub fn to_nbt_bytes(root: &Tag) -> Result<Vec<u8>> {
    if !matches!(root, Tag::Compound(_)) {
        bail!("{}", t!("core.nbt.nbt_root_tag_must_be_a"));
    }
    let mut writer = Writer::new();
    writer.out.push(root.type_id());
    writer.out.extend_from_slice(&0u16.to_be_bytes());
    writer.write_payload(root);
    Ok(writer.out)
}

pub fn write_nbt_file(
    path: &std::path::Path,
    root: &Tag,
    compression: CompressionKind,
) -> Result<()> {
    let raw = to_nbt_bytes(root)?;
    let encoded = match compression {
        CompressionKind::None => raw,
        CompressionKind::Gzip => {
            let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(&raw)?;
            encoder.finish()?
        }
        CompressionKind::Zlib => {
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(&raw)?;
            encoder.finish()?
        }
    };
    crate::hash::atomic_write(path, &encoded)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompressionKind {
    None,
    Gzip,
    Zlib,
}

/// Minimal editable representation for the NBT editor UI.
#[derive(Clone, Debug, PartialEq)]
pub enum EditableTag {
    Text(String),
    Int(i64),
    Float(f64),
    Bool(bool),
}

pub fn editable_from_tag(tag: &Tag) -> Option<EditableTag> {
    match tag {
        Tag::Byte(v) => Some(EditableTag::Bool(*v != 0)),
        Tag::Short(v) => Some(EditableTag::Int(*v as i64)),
        Tag::Int(v) => Some(EditableTag::Int(*v as i64)),
        Tag::Long(v) => Some(EditableTag::Int(*v)),
        Tag::Float(v) => Some(EditableTag::Float(*v as f64)),
        Tag::Double(v) => Some(EditableTag::Float(*v)),
        Tag::String(s) => Some(EditableTag::Text(s.clone())),
        _ => None,
    }
}

/// Apply an edit while preserving the original tag type where possible.
pub fn apply_editable(tag: &Tag, value: &EditableTag) -> Result<Tag> {
    Ok(match (tag, value) {
        (Tag::Byte(_), EditableTag::Bool(v)) => Tag::Byte(*v as i8),
        (Tag::Byte(_), EditableTag::Int(v)) => Tag::Byte(*v as i8),
        (Tag::Short(_), EditableTag::Int(v)) => Tag::Short(*v as i16),
        (Tag::Int(_), EditableTag::Int(v)) => Tag::Int(*v as i32),
        (Tag::Long(_), EditableTag::Int(v)) => Tag::Long(*v),
        (Tag::Float(_), EditableTag::Float(v)) => Tag::Float(*v as f32),
        (Tag::Float(_), EditableTag::Int(v)) => Tag::Float(*v as f32),
        (Tag::Double(_), EditableTag::Float(v)) => Tag::Double(*v),
        (Tag::Double(_), EditableTag::Int(v)) => Tag::Double(*v as f64),
        (Tag::String(_), EditableTag::Text(v)) => Tag::String(v.clone()),
        (Tag::String(_), EditableTag::Int(v)) => Tag::String(v.to_string()),
        (Tag::Byte(_), EditableTag::Text(v)) => Tag::Byte(
            v.trim()
                .parse::<i8>()
                .context(t!("core.nbt.not_a_valid_byte_value"))?,
        ),
        (Tag::Short(_), EditableTag::Text(v)) => Tag::Short(
            v.trim()
                .parse::<i16>()
                .context(t!("core.nbt.not_a_valid_short_value"))?,
        ),
        (Tag::Int(_), EditableTag::Text(v)) => Tag::Int(
            v.trim()
                .parse::<i32>()
                .context(t!("core.nbt.not_a_valid_integer_value"))?,
        ),
        (Tag::Long(_), EditableTag::Text(v)) => Tag::Long(
            v.trim()
                .parse::<i64>()
                .context(t!("core.nbt.not_a_valid_long_value"))?,
        ),
        (Tag::Float(_), EditableTag::Text(v)) => Tag::Float(
            v.trim()
                .parse::<f32>()
                .context(t!("core.nbt.not_a_valid_float_value"))?,
        ),
        (Tag::Double(_), EditableTag::Text(v)) => Tag::Double(
            v.trim()
                .parse::<f64>()
                .context(t!("core.nbt.not_a_valid_double_value"))?,
        ),
        _ => bail!("{}", t!("core.nbt.this_tag_type_does_not_support")),
    })
}

/// Set a dotted path to a tag, creating intermediate compounds if needed.
pub fn set_path(root: &mut Tag, path: &str, value: Tag) -> Result<()> {
    let parts: Vec<&str> = path.split('.').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        bail!("{}", t!("core.nbt.path_cannot_be_empty"));
    }
    let mut current = root;
    for part in &parts[..parts.len() - 1] {
        let map = current
            .as_compound_mut()
            .context(t!("core.nbt.parent_node_in_the_path_is"))?;
        current = map
            .entry((*part).to_string())
            .or_insert_with(|| Tag::Compound(BTreeMap::new()));
    }
    let map = current
        .as_compound_mut()
        .context(t!("core.nbt.parent_node_in_the_path_is"))?;
    map.insert(parts[parts.len() - 1].to_string(), value);
    Ok(())
}

/// Remove a dotted path; returns true if it existed.
pub fn remove_path(root: &mut Tag, path: &str) -> bool {
    let parts: Vec<&str> = path.split('.').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return false;
    }
    let mut current = root;
    for part in &parts[..parts.len() - 1] {
        let Some(map) = current.as_compound_mut() else {
            return false;
        };
        let Some(next) = map.get_mut(*part) else {
            return false;
        };
        current = next;
    }
    current
        .as_compound_mut()
        .map(|map| map.remove(parts[parts.len() - 1]).is_some())
        .unwrap_or(false)
}

#[derive(Clone, Debug, PartialEq)]
pub struct SchematicInfo {
    pub format: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub length: Option<u32>,
    pub palette_size: Option<usize>,
    pub blocks_count: Option<u32>,
    pub region_count: Option<usize>,
}

pub fn read_schematic_info(path: &std::path::Path) -> Result<SchematicInfo> {
    let root = read_nbt_file(path)?;
    let nested = root.get("Schematic");
    let get = |key: &str| root.get(key).or_else(|| nested.and_then(|s| s.get(key)));
    let format = root
        .get("Schematic")
        .and_then(|s| s.get("Version"))
        .or_else(|| root.get("Version"))
        .and_then(Tag::as_i64)
        .map(|v| format!("Sponge/WorldEdit v{v}"))
        .unwrap_or_else(|| t!("core.nbt.unknown_format"));
    let width = get("Width").and_then(Tag::as_i64).map(|v| v as u32);
    let height = get("Height").and_then(Tag::as_i64).map(|v| v as u32);
    let length = get("Length").and_then(Tag::as_i64).map(|v| v as u32);
    let palette_size = get("Palette")
        .and_then(Tag::as_compound)
        .map(|p| p.len())
        .or_else(|| get("BlockStatePalette").map(|t| t.list_items().len()));
    let blocks_count = get("Blocks").and_then(Tag::as_i64).map(|v| v as u32);
    let region_count = root
        .get("Regions")
        .and_then(Tag::as_compound)
        .map(|r| r.len());
    Ok(SchematicInfo {
        format,
        width,
        height,
        length,
        palette_size,
        blocks_count,
        region_count,
    })
}

/// Extract world info from a `level.dat` file (may be missing in old worlds).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorldInfo {
    pub level_name: String,
    pub version_name: Option<String>,
    pub game_mode: String,
    pub difficulty: String,
    pub seed: Option<i64>,
    pub last_played: Option<i64>,
    pub hardcore: bool,
    pub allow_commands: Option<bool>,
    pub data_packs: Vec<String>,
}

pub fn read_world_info(level_dat: &std::path::Path) -> Result<WorldInfo> {
    let root = read_nbt_file(level_dat)?;
    let data = root.get("Data").unwrap_or(&root);
    let level_name = data
        .get("LevelName")
        .and_then(Tag::as_str)
        .map(str::to_owned)
        .unwrap_or(t!("core.nbt.unnamed_world"));
    let game_mode = match data.get("GameType").and_then(Tag::as_i64).unwrap_or(0) {
        0 => t!("core.nbt.survival_mode"),
        1 => t!("core.nbt.creative_mode"),
        2 => t!("core.nbt.adventure_mode"),
        3 => t!("core.nbt.spectator_mode"),
        _ => t!("core.nbt.unknown_mode"),
    }
    .to_string();
    let difficulty = match data.get("Difficulty").and_then(Tag::as_i64).unwrap_or(2) {
        0 => t!("core.nbt.peaceful"),
        1 => t!("core.nbt.easy"),
        2 => t!("core.nbt.normal"),
        3 => t!("core.nbt.hard"),
        _ => t!("manage.unknown"),
    }
    .to_string();
    let version_name = data
        .get("Version")
        .and_then(|v| v.get("Name"))
        .and_then(Tag::as_str)
        .map(|s| s.to_string());
    let data_packs = data
        .get("DataPacks")
        .and_then(|d| d.get("Enabled"))
        .map(|list| {
            list.list_items()
                .iter()
                .filter_map(|t| t.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    Ok(WorldInfo {
        level_name,
        version_name,
        game_mode,
        difficulty,
        seed: data.get("RandomSeed").and_then(Tag::as_i64),
        last_played: data.get("LastPlayed").and_then(Tag::as_i64),
        hardcore: data.get("hardcore").and_then(Tag::as_i64).unwrap_or(0) != 0,
        allow_commands: data
            .get("allowCommands")
            .and_then(Tag::as_i64)
            .map(|v| v != 0),
        data_packs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Tag {
        let mut root = BTreeMap::new();
        root.insert(
            "Data".into(),
            Tag::Compound({
                let mut data = BTreeMap::new();
                data.insert("LevelName".into(), Tag::String("我的世界".into()));
                data.insert("GameType".into(), Tag::Int(1));
                data.insert("Difficulty".into(), Tag::Byte(2));
                data.insert("RandomSeed".into(), Tag::Long(424242));
                data.insert("hardcore".into(), Tag::Byte(0));
                data.insert(
                    "Version".into(),
                    Tag::Compound(BTreeMap::from([(
                        "Name".into(),
                        Tag::String("1.21".into()),
                    )])),
                );
                data.insert(
                    "DataPacks".into(),
                    Tag::Compound(BTreeMap::from([(
                        "Enabled".into(),
                        Tag::List {
                            element_type: 8,
                            items: vec![
                                Tag::String("vanilla".into()),
                                Tag::String("file/测试".into()),
                            ],
                        },
                    )])),
                );
                data
            }),
        );
        root.insert(
            "Schematic".into(),
            Tag::Compound(BTreeMap::from([
                ("Version".into(), Tag::Int(2)),
                ("Width".into(), Tag::Short(10)),
                ("Height".into(), Tag::Short(5)),
                ("Length".into(), Tag::Short(8)),
                (
                    "Palette".into(),
                    Tag::Compound(BTreeMap::from([
                        ("minecraft:stone".into(), Tag::Int(0)),
                        ("minecraft:air".into(), Tag::Int(1)),
                    ])),
                ),
                ("Blocks".into(), Tag::ByteArray(vec![0, 1, 0, 1])),
            ])),
        );
        Tag::Compound(root)
    }

    #[test]
    fn roundtrip_all_tag_types_and_compressions() {
        let root = sample();
        let bytes = to_nbt_bytes(&root).unwrap();
        assert_eq!(parse_nbt(&bytes).unwrap(), root);
        let gz = {
            let mut e = GzEncoder::new(Vec::new(), Compression::default());
            e.write_all(&bytes).unwrap();
            e.finish().unwrap()
        };
        assert_eq!(decode_nbt_bytes(&gz).unwrap(), root);
        let dir = std::env::temp_dir().join(format!("qelvo-nbt-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("level.dat");
        write_nbt_file(&path, &root, CompressionKind::Gzip).unwrap();
        assert_eq!(read_nbt_file(&path).unwrap(), root);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_world_info_and_schematic_info() {
        let root = sample();
        let data = root.get("Data").unwrap();
        assert_eq!(
            data.get("LevelName").and_then(Tag::as_str),
            Some("我的世界")
        );
        assert_eq!(
            root.get_path("Schematic.Width").and_then(Tag::as_i64),
            Some(10)
        );
        // Roundtrip through a file to exercise the public helpers.
        let dir = std::env::temp_dir().join(format!("qelvo-nbt-info-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let level = dir.join("level.dat");
        write_nbt_file(&level, &root, CompressionKind::Gzip).unwrap();
        let info = read_world_info(&level).unwrap();
        assert_eq!(info.level_name, "我的世界");
        assert_eq!(info.game_mode, "Creative Mode");
        assert_eq!(info.difficulty, "Normal");
        assert_eq!(info.seed, Some(424242));
        assert_eq!(info.version_name.as_deref(), Some("1.21"));
        assert_eq!(
            info.data_packs,
            vec!["vanilla".to_string(), "file/测试".to_string()]
        );
        let schem = dir.join("test.schem");
        write_nbt_file(&schem, &root, CompressionKind::Gzip).unwrap();
        let sinfo = read_schematic_info(&schem).unwrap();
        assert_eq!(sinfo.width, Some(10));
        assert_eq!(sinfo.height, Some(5));
        assert_eq!(sinfo.length, Some(8));
        assert_eq!(sinfo.palette_size, Some(2));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn edits_preserve_types_and_validate_numbers() {
        let mut root = sample();
        let tag = root.get_path("Data.GameType").unwrap().clone();
        let updated = apply_editable(&tag, &EditableTag::Text("2".into())).unwrap();
        assert_eq!(updated, Tag::Int(2));
        assert!(apply_editable(&tag, &EditableTag::Text("abc".into())).is_err());
        set_path(&mut root, "Data.Custom.NewKey", Tag::String("值".into())).unwrap();
        assert_eq!(
            root.get_path("Data.Custom.NewKey").and_then(Tag::as_str),
            Some("值")
        );
        assert!(remove_path(&mut root, "Data.Custom.NewKey"));
        assert!(!remove_path(&mut root, "Data.Custom.NewKey"));
    }

    #[test]
    fn rejects_depth_bomb_and_trailing_truncation() {
        let bytes = to_nbt_bytes(&sample()).unwrap();
        assert!(parse_nbt(&bytes[..bytes.len() - 3]).is_err());
        let mut deep = Vec::new();
        for _ in 0..600 {
            deep.push(10u8);
            deep.extend_from_slice(&0u16.to_be_bytes());
        }
        deep.push(0);
        assert!(parse_nbt(&deep).is_err());
    }
}
