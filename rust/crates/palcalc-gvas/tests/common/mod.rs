//! Shared by the tests: the event lines (the same text as `GvasEvents.cs` in
//! rust/parity/PalCalc.ParityDump writes for C#), a writer for made-up saves, and the
//! made-up saves themselves.

#![allow(dead_code)]

pub mod sample;
pub mod writer;

use std::collections::HashMap;

use palcalc_gvas::{Event, Guid, Handler, Header, Quat, Transform, Vector};

pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn f(v: f32) -> String {
    format!("{:08x}", v.to_bits())
}

fn d(v: f64) -> String {
    format!("{:016x}", v.to_bits())
}

fn g(id: Option<Guid>) -> String {
    id.map_or("-".into(), |g| g.to_string())
}

fn b(v: bool) -> &'static str {
    if v { "1" } else { "0" }
}

pub fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

fn opt_esc(s: Option<&str>) -> String {
    s.map_or("-".into(), esc)
}

fn opt<T>(v: Option<T>, f: impl Fn(T) -> String) -> String {
    v.map_or("-".into(), f)
}

fn list<T>(items: Option<&[T]>, f: impl Fn(&T) -> String) -> String {
    items.map_or("-".into(), |items| {
        items.iter().map(f).collect::<Vec<_>>().join(";")
    })
}

fn bytes(v: &[u8]) -> String {
    format!("{}\t{:016x}", v.len(), fnv1a64(v))
}

fn vec3(v: &Vector) -> String {
    format!("{},{},{}", d(v.x), d(v.y), d(v.z))
}

fn quat(q: &Quat) -> String {
    format!("{},{},{},{}", d(q.x), d(q.y), d(q.z), d(q.w))
}

fn transform(t: &Transform) -> String {
    format!(
        "{},{},{}",
        quat(&t.rotation),
        vec3(&t.translation),
        vec3(&t.scale)
    )
}

pub fn header_line(h: &Header) -> String {
    [
        "header".to_string(),
        h.save_game_version.to_string(),
        h.package_file_version_ue4.to_string(),
        h.package_file_version_ue5.to_string(),
        format!(
            "{}.{}.{}",
            h.engine_version_major, h.engine_version_minor, h.engine_version_patch
        ),
        h.engine_version_changelist.to_string(),
        esc(&h.engine_version_branch),
        h.custom_version_format.to_string(),
        h.custom_versions
            .iter()
            .map(|(id, v)| format!("{id}={v}"))
            .collect::<Vec<_>>()
            .join(";"),
        esc(&h.save_game_class_name),
    ]
    .join("\t")
}

/// One event as a line: the path, the event's name, then its values.
pub fn event_line(path: &str, event: &Event<'_>) -> String {
    let (name, values): (&str, Vec<String>) = match event {
        Event::Byte(v) => ("Byte", vec![v.to_string()]),
        Event::Int(v) => ("Int", vec![v.to_string()]),
        Event::UInt16(v) => ("UInt16", vec![v.to_string()]),
        Event::UInt32(v) => ("UInt32", vec![v.to_string()]),
        Event::Int64(v) => ("Int64", vec![v.to_string()]),
        Event::UInt64(v) => ("UInt64", vec![v.to_string()]),
        Event::FixedPoint64(v) => ("FixedPoint64", vec![v.to_string()]),
        Event::Float(v) => ("Float", vec![f(*v)]),
        Event::Str(v) => ("Str", vec![esc(v)]),
        Event::Bool(v) => ("Bool", vec![b(*v).into()]),
        Event::Guid(v) => ("Guid", vec![v.to_string()]),
        Event::DateTime(v) => ("DateTime", vec![v.to_string()]),
        Event::Vector(v) => ("Vector", vec![vec3(v)]),
        Event::Quat(v) => ("Quat", vec![quat(v)]),
        Event::LinearColor(c) => (
            "LinearColor",
            vec![format!("{},{},{},{}", f(c.r), f(c.g), f(c.b), f(c.a))],
        ),
        Event::Color(c) => ("Color", vec![format!("{},{},{},{}", c.b, c.g, c.r, c.a)]),
        Event::ByteArray(v) => ("ByteArray", vec![bytes(v)]),
        Event::EnumBegin(m) => ("EnumBegin", vec![esc(&m.enum_type), g(m.id)]),
        Event::EnumEnd(_) => ("EnumEnd", vec![]),
        Event::StructBegin(m) => (
            "StructBegin",
            vec![esc(&m.struct_type), m.struct_type_id.to_string(), g(m.id)],
        ),
        Event::StructEnd(_) => ("StructEnd", vec![]),
        Event::ArrayBegin(m) => (
            "ArrayBegin",
            match &m.structs {
                // C# puts the content ID in place of the list's own.
                Some(s) => vec![
                    esc(&m.array_type),
                    s.content_id.to_string(),
                    esc(&s.prop_name),
                    esc(&s.prop_type),
                    esc(&s.type_name),
                ],
                None => vec![
                    esc(&m.array_type),
                    g(m.id),
                    "-".into(),
                    "-".into(),
                    "-".into(),
                ],
            },
        ),
        Event::ArrayEnd(_) => ("ArrayEnd", vec![]),
        Event::ArrayEntryBegin(i) => ("ArrayEntryBegin", vec![i.to_string()]),
        Event::ArrayEntryEnd(i) => ("ArrayEntryEnd", vec![i.to_string()]),
        Event::MapBegin(m) => (
            "MapBegin",
            vec![
                esc(&m.key_type),
                esc(&m.value_type),
                opt_esc(m.key_struct_type),
                opt_esc(m.value_struct_type),
                g(m.id),
            ],
        ),
        Event::MapEnd(_) => ("MapEnd", vec![]),
        Event::MapEntryBegin(i) => ("MapEntryBegin", vec![i.to_string()]),
        Event::MapEntryEnd(i) => ("MapEntryEnd", vec![i.to_string()]),
        Event::SetBegin(m) => (
            "SetBegin",
            vec![esc(&m.set_type), opt_esc(m.struct_type), g(m.id)],
        ),
        Event::SetEnd(_) => ("SetEnd", vec![]),
        Event::SetEntryBegin(i) => ("SetEntryBegin", vec![i.to_string()]),
        Event::SetEntryEnd(i) => ("SetEntryEnd", vec![i.to_string()]),
        Event::CharacterBegin => ("CharacterBegin", vec![]),
        Event::CharacterEnd { group_id } => ("CharacterEnd", vec![group_id.to_string()]),
        Event::CharacterContainer(c) => (
            "CharacterContainer",
            vec![
                c.player_uid.to_string(),
                c.instance_id.to_string(),
                c.permission_tribe_id.to_string(),
            ],
        ),
        Event::BaseCamp(c) => (
            "BaseCamp",
            vec![
                c.id.to_string(),
                esc(&c.name),
                c.state.to_string(),
                transform(&c.transform),
                f(c.area_range),
                c.group_id_belong_to.to_string(),
                transform(&c.fast_travel_local_transform),
                c.owner_map_object_instance_id.to_string(),
            ],
        ),
        Event::WorkerDirector(w) => (
            "WorkerDirector",
            vec![
                w.id.to_string(),
                transform(&w.spawn_transform),
                w.current_order_type.to_string(),
                w.current_battle_type.to_string(),
                w.container_id.to_string(),
            ],
        ),
        Event::MapModel(m) => (
            "MapModel",
            vec![
                m.id.to_string(),
                m.concrete_model_instance_id.to_string(),
                m.base_camp_id_belong_to.to_string(),
                m.group_id_belong_to.to_string(),
                m.current_hp.to_string(),
                m.max_hp.to_string(),
                transform(&m.initial_transform_cache),
                m.repair_work_id.to_string(),
                m.owner_spawner_level_object_instance_id.to_string(),
                m.owner_instance_id.to_string(),
                m.build_player_uid.to_string(),
                m.interact_restrict_type.to_string(),
                m.stage_instance_id_belong_to.to_string(),
                b(m.stage_instance_id_belong_to_valid).into(),
                m.created_at.to_string(),
            ],
        ),
        Event::Group(gr) => (
            "Group",
            vec![
                format!("{:?}", gr.group_type),
                gr.id.to_string(),
                esc(&gr.group_name),
                list(Some(&gr.character_handle_ids), |h| {
                    format!("{}/{}", h.guid, h.instance_id)
                }),
                opt(gr.org_type, |v| v.to_string()),
                list(gr.base_ids.as_deref(), |x| x.to_string()),
                opt(gr.base_camp_level, |v| v.to_string()),
                list(gr.map_object_base_point_instance_ids.as_deref(), |x| {
                    x.to_string()
                }),
                opt_esc(gr.guild_name.as_deref()),
                g(gr.player_uid),
                opt_esc(gr.guild_name_2.as_deref()),
                opt(gr.player_last_online_real_time, |v| v.to_string()),
                opt_esc(gr.player_name.as_deref()),
                g(gr.admin_player_uid),
                list(gr.members.as_deref(), |m| {
                    format!(
                        "{}/{}/{}",
                        m.player_uid,
                        m.last_online_real_time,
                        esc(&m.player_name)
                    )
                }),
                list(gr.guild_markers.as_deref(), |m| {
                    m.iter().map(|b| format!("{b:02x}")).collect()
                }),
                list(gr.guild_chest_roles.as_deref(), |r| r.to_string()),
                list(gr.role_permissions.as_deref(), |r| {
                    format!(
                        "{}:{}",
                        r.role,
                        r.permissions
                            .iter()
                            .map(|p| p.to_string())
                            .collect::<Vec<_>>()
                            .join(",")
                    )
                }),
            ],
        ),
    };
    let mut line = format!("{}\t{name}", esc(path));
    for v in values {
        line.push('\t');
        line.push_str(&v);
    }
    line
}

/// The group a path belongs to: its first two names (`.worldSaveData.GroupSaveDataMap`).
pub fn group_key(path: &str) -> &str {
    match path.match_indices('.').nth(2) {
        Some((i, _)) => &path[..i],
        None => path,
    }
}

/// One group's line count and hash, as `GvasEvents.cs` writes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub key: String,
    pub count: u64,
    pub hash: u64,
}

/// What a save gave: the groups, the lines (when kept), and the error if it failed.
#[derive(Debug, Default)]
pub struct Dump {
    pub groups: Vec<Group>,
    pub index: HashMap<String, usize>,
    pub lines: Option<Vec<String>>,
    pub error: Option<String>,
}

impl Dump {
    pub fn new(with_lines: bool) -> Self {
        Dump {
            lines: with_lines.then(Vec::new),
            ..Dump::default()
        }
    }

    pub fn add(&mut self, key: &str, line: String) {
        let i = match self.index.get(key) {
            Some(&i) => i,
            None => {
                self.groups.push(Group {
                    key: key.to_owned(),
                    count: 0,
                    hash: 0xcbf29ce484222325,
                });
                self.index.insert(key.to_owned(), self.groups.len() - 1);
                self.groups.len() - 1
            }
        };
        let group = &mut self.groups[i];
        group.count += 1;
        for &byte in line.as_bytes().iter().chain(b"\n") {
            group.hash ^= byte as u64;
            group.hash = group.hash.wrapping_mul(0x100000001b3);
        }
        if let Some(lines) = &mut self.lines {
            lines.push(line);
        }
    }
}

impl Handler for Dump {
    fn event(&mut self, path: &str, event: &Event<'_>) {
        let line = event_line(path, event);
        self.add(group_key(path), line);
    }
}

/// Every event in unpacked save data, like `GvasEvents.cs` (the header line first).
pub fn dump(data: &[u8], with_lines: bool) -> Dump {
    let mut dump = Dump::new(with_lines);
    match palcalc_gvas::read_header(data) {
        Ok(header) => dump.add("header", header_line(&header)),
        Err(e) => {
            dump.error = Some(e.to_string());
            return dump;
        }
    }
    if let Err(e) = palcalc_gvas::read(data, &mut dump) {
        dump.error = Some(e.to_string());
    }
    dump
}

/// Every event in a save file (an error if it doesn't unpack).
pub fn dump_file(path: &std::path::Path, with_lines: bool) -> Dump {
    match palcalc_save::read_save_file(path) {
        Ok(data) => dump(&data, with_lines),
        Err(e) => Dump {
            error: Some(e.to_string()),
            ..Dump::new(with_lines)
        },
    }
}

/// Packs GVAS data as a save file (`PlZ1`: zlib once), which both readers unpack.
pub fn pack(gvas: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(gvas).expect("compress");
    let packed = e.finish().expect("compress");
    let mut out = (gvas.len() as i32).to_le_bytes().to_vec();
    out.extend_from_slice(&(packed.len() as i32).to_le_bytes());
    out.extend_from_slice(b"PlZ1");
    out.extend_from_slice(&packed);
    out
}
