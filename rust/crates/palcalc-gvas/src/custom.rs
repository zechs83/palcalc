//! The blocks of bytes with more data inside, which have no property names: like
//! PalCalc.SaveReader's `FArchive/Custom/` readers, field for field.
//!
//! The guild block changed with Palworld updates, so like C# it tries four layouts, newest
//! first, and keeps the first that reads without an error.

use crate::reader::Reader;
use crate::{Error, Guid, Transform};

/// Where each block is found.
pub(crate) const CHARACTER_PATH: &str = ".worldSaveData.CharacterSaveParameterMap.Value.RawData";
pub(crate) const CONTAINER_PATH: &str =
    ".worldSaveData.CharacterContainerSaveData.Value.Slots.Slots.RawData";
pub(crate) const GROUP_PATH: &str = ".worldSaveData.GroupSaveDataMap.Value";
pub(crate) const BASE_CAMP_PATH: &str = ".worldSaveData.BaseCampSaveData.Value.RawData";
pub(crate) const WORKER_DIRECTOR_PATH: &str =
    ".worldSaveData.BaseCampSaveData.Value.WorkerDirector.RawData";
pub(crate) const MAP_MODEL_PATH: &str =
    ".worldSaveData.MapObjectSaveData.MapObjectSaveData.Model.RawData";

/// Which block reader a path uses (C#'s `ICustomReader.All`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Custom {
    Character,
    Container,
    Group,
    BaseCamp,
    WorkerDirector,
    MapModel,
}

pub(crate) fn custom_at(path: &str) -> Option<Custom> {
    Some(match path {
        CHARACTER_PATH => Custom::Character,
        CONTAINER_PATH => Custom::Container,
        GROUP_PATH => Custom::Group,
        BASE_CAMP_PATH => Custom::BaseCamp,
        WORKER_DIRECTOR_PATH => Custom::WorkerDirector,
        MAP_MODEL_PATH => Custom::MapModel,
        _ => return None,
    })
}

/// One Pal box (or party, or base) slot's occupant.
#[derive(Debug, Clone, PartialEq)]
pub struct CharacterContainer {
    /// The first ID in the occupant's key.
    pub player_uid: Guid,
    /// The second ID in the occupant's key.
    pub instance_id: Guid,
    pub permission_tribe_id: u8,
}

impl CharacterContainer {
    /// `None` for an empty block (an empty slot).
    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Option<Self>, Error> {
        if r.is_empty() {
            return Ok(None);
        }
        Ok(Some(CharacterContainer {
            player_uid: r.guid()?,
            instance_id: r.guid()?,
            permission_tribe_id: r.u8()?,
        }))
    }
}

/// A base.
#[derive(Debug, Clone, PartialEq)]
pub struct BaseCamp {
    pub id: Guid,
    pub name: String,
    pub state: u8,
    pub transform: Transform,
    pub area_range: f32,
    pub group_id_belong_to: Guid,
    pub fast_travel_local_transform: Transform,
    pub owner_map_object_instance_id: Guid,
}

impl BaseCamp {
    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(BaseCamp {
            id: r.guid()?,
            name: r.string()?.into_owned(),
            state: r.u8()?,
            transform: r.transform()?,
            area_range: r.f32()?,
            group_id_belong_to: r.guid()?,
            fast_travel_local_transform: r.transform()?,
            owner_map_object_instance_id: r.guid()?,
        })
    }
}

/// A base's workers.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkerDirector {
    pub id: Guid,
    pub spawn_transform: Transform,
    pub current_order_type: u8,
    pub current_battle_type: u8,
    /// The workers' Pal container.
    pub container_id: Guid,
}

impl WorkerDirector {
    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(WorkerDirector {
            id: r.guid()?,
            spawn_transform: r.transform()?,
            current_order_type: r.u8()?,
            current_battle_type: r.u8()?,
            container_id: r.guid()?,
        })
    }
}

/// A built object, such as a Pal box or a viewing cage.
#[derive(Debug, Clone, PartialEq)]
pub struct MapModel {
    pub id: Guid,
    pub concrete_model_instance_id: Guid,
    pub base_camp_id_belong_to: Guid,
    pub group_id_belong_to: Guid,
    pub current_hp: i32,
    pub max_hp: i32,
    pub initial_transform_cache: Transform,
    pub repair_work_id: Guid,
    pub owner_spawner_level_object_instance_id: Guid,
    pub owner_instance_id: Guid,
    pub build_player_uid: Guid,
    pub interact_restrict_type: u8,
    /// C# notes this and the two fields after it are probably 4 bytes off in current saves
    /// (a float the Python tools read is missing). Nothing uses them; read the same way.
    pub stage_instance_id_belong_to: Guid,
    pub stage_instance_id_belong_to_valid: bool,
    pub created_at: i64,
}

impl MapModel {
    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(MapModel {
            id: r.guid()?,
            concrete_model_instance_id: r.guid()?,
            base_camp_id_belong_to: r.guid()?,
            group_id_belong_to: r.guid()?,
            current_hp: r.i32()?,
            max_hp: r.i32()?,
            initial_transform_cache: r.transform()?,
            repair_work_id: r.guid()?,
            owner_spawner_level_object_instance_id: r.guid()?,
            owner_instance_id: r.guid()?,
            build_player_uid: r.guid()?,
            interact_restrict_type: r.u8()?,
            stage_instance_id_belong_to: r.guid()?,
            stage_instance_id_belong_to_valid: r.u32()? > 0,
            created_at: r.i64()?,
        })
    }
}

/// A group's type, from its `GroupType` property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupType {
    Guild,
    IndependentGuild,
    Organization,
    Neutral,
    /// Any other value.
    Unrecognized,
}

impl GroupType {
    pub(crate) fn from_enum_value(value: &str) -> Self {
        match value {
            "EPalGroupType::Neutral" => GroupType::Neutral,
            "EPalGroupType::Guild" => GroupType::Guild,
            "EPalGroupType::IndependentGuild" => GroupType::IndependentGuild,
            "EPalGroupType::Organization" => GroupType::Organization,
            _ => GroupType::Unrecognized,
        }
    }

    fn has_base_ids(self) -> bool {
        matches!(
            self,
            GroupType::Guild | GroupType::IndependentGuild | GroupType::Organization
        )
    }

    fn has_guild_name(self) -> bool {
        matches!(self, GroupType::Guild | GroupType::IndependentGuild)
    }
}

/// A character in a group: two IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityInstanceId {
    pub guid: Guid,
    pub instance_id: Guid,
}

/// A guild member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerReference {
    pub player_uid: Guid,
    pub last_online_real_time: i64,
    pub player_name: String,
}

/// A guild role and its permission bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuildRolePermission {
    pub role: u8,
    pub permissions: Vec<u8>,
}

/// A group: a guild, a player's own guild, or a group of wild Pals. Fields that a group's
/// type (or the layout it was read with) doesn't have are `None`.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub id: Guid,
    pub group_type: GroupType,
    pub group_name: String,
    pub character_handle_ids: Vec<EntityInstanceId>,
    pub org_type: Option<u8>,
    pub base_ids: Option<Vec<Guid>>,
    pub base_camp_level: Option<i32>,
    pub map_object_base_point_instance_ids: Option<Vec<Guid>>,
    pub guild_name: Option<String>,
    pub player_uid: Option<Guid>,
    pub guild_name_2: Option<String>,
    pub player_last_online_real_time: Option<i64>,
    pub player_name: Option<String>,
    pub admin_player_uid: Option<Guid>,
    pub members: Option<Vec<PlayerReference>>,
    /// 60 bytes each (fewer for a last one cut short, as in C#).
    pub guild_markers: Option<Vec<Vec<u8>>>,
    pub guild_chest_roles: Option<Vec<u8>>,
    pub role_permissions: Option<Vec<GuildRolePermission>>,
}

/// The four guild layouts, newest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    /// Palworld v1.0.
    V4,
    /// Tides of Terraria.
    V3,
    /// Feybreak.
    V2,
    V1,
}

impl Group {
    /// Reads a group's block with the first layout that works, as C#'s `GroupReader` does.
    pub(crate) fn read(group_type: GroupType, raw: &[u8]) -> Result<Self, Error> {
        for layout in [Layout::V4, Layout::V3, Layout::V2, Layout::V1] {
            if let Ok(group) = Self::read_layout(layout, group_type, &mut Reader::new(raw)) {
                return Ok(group);
            }
        }
        Err(Error::Invalid {
            offset: 0,
            message: "All attempts to parse guild data failed!".into(),
        })
    }

    fn read_layout(
        layout: Layout,
        group_type: GroupType,
        r: &mut Reader<'_>,
    ) -> Result<Self, Error> {
        let mut g = Group {
            id: r.guid()?,
            group_type,
            group_name: r.string()?.into_owned(),
            character_handle_ids: r.list(|r| {
                Ok(EntityInstanceId {
                    guid: r.guid()?,
                    instance_id: r.guid()?,
                })
            })?,
            org_type: None,
            base_ids: None,
            base_camp_level: None,
            map_object_base_point_instance_ids: None,
            guild_name: None,
            player_uid: None,
            guild_name_2: None,
            player_last_online_real_time: None,
            player_name: None,
            admin_player_uid: None,
            members: None,
            guild_markers: None,
            guild_chest_roles: None,
            role_permissions: None,
        };
        if layout == Layout::V4 {
            g.read_v4_rest(r)?;
            return Ok(g);
        }

        if group_type.has_base_ids() {
            if layout == Layout::V3 {
                r.i32()?;
            }
            g.org_type = Some(r.u8()?);
            g.base_ids = Some(r.list(Reader::guid)?);
        }
        if group_type.has_guild_name() {
            if layout == Layout::V3 {
                r.i32()?;
            }
            g.base_camp_level = Some(r.i32()?);
            g.map_object_base_point_instance_ids = Some(r.list(Reader::guid)?);
            g.guild_name = Some(r.string()?.into_owned());
        }
        if group_type == GroupType::IndependentGuild {
            g.read_independent_player(r)?;
        }
        if group_type == GroupType::Guild {
            g.admin_player_uid = Some(r.guid()?);
            if layout != Layout::V1 {
                // https://github.com/cheahjs/palworld-save-tools/issues/192
                r.i64()?;
                r.i64()?;
            }
            if layout == Layout::V3 {
                r.i32()?;
            }
            g.members = Some(r.list(|r| {
                Ok(PlayerReference {
                    player_uid: r.guid()?,
                    last_online_real_time: r.i64()?,
                    player_name: r.string()?.into_owned(),
                })
            })?);
        }
        Ok(g)
    }

    fn read_independent_player(&mut self, r: &mut Reader<'_>) -> Result<(), Error> {
        self.player_uid = Some(r.guid()?);
        self.guild_name_2 = Some(r.string()?.into_owned());
        self.player_last_online_real_time = Some(r.i64()?);
        self.player_name = Some(r.string()?.into_owned());
        Ok(())
    }

    /// The Palworld v1.0 layout, after the common start. It checks a few values so a block
    /// in an older layout fails here and gets read with the older one.
    fn read_v4_rest(&mut self, r: &mut Reader<'_>) -> Result<(), Error> {
        let group_type = self.group_type;
        if group_type.has_base_ids() {
            self.org_type = Some(r.u8()?);
        }
        if group_type == GroupType::IndependentGuild {
            self.base_camp_level = Some(r.i32()?);
            self.map_object_base_point_instance_ids = Some(r.list(Reader::guid)?);
            self.guild_name = Some(r.string()?.into_owned());
            self.read_independent_player(r)?;
            if self.player_last_online_real_time.is_some_and(|t| t < 0) {
                return Err(r.invalid("last online time is below zero"));
            }
        }
        if group_type == GroupType::Guild {
            r.bytes_up_to(4);
            let base_ids = r.list(Reader::guid)?;
            r.i32()?;
            self.base_camp_level = Some(r.i32()?);
            let points = r.list(Reader::guid)?;
            self.guild_name = Some(r.string()?.into_owned());
            r.guid()?; // last_guild_name_modifier_player_uid
            if base_ids.len() != points.len() {
                return Err(r.invalid("guild base and base point counts differ"));
            }
            self.base_ids = Some(base_ids);
            self.map_object_base_point_instance_ids = Some(points);
            // C# reads each marker with ReadBytes(60), which returns fewer bytes (or none) at
            // the end of the data instead of failing, so a wrong count (as when this layout
            // is tried on an older guild block) loops on empty markers and fills memory. Stop
            // at the first short marker instead: C# fails at the next read anyway (the chest
            // roles count), so this layout fails in both and the next one is tried.
            self.guild_markers = Some(r.list(|r| {
                let marker = r.bytes_up_to(60);
                if marker.len() < 60 {
                    return Err(r.invalid("guild marker runs past the end of the data"));
                }
                Ok(marker.to_vec())
            })?);
            self.guild_chest_roles = Some(r.list(Reader::u8)?);
            r.u32()?;
            self.admin_player_uid = Some(r.guid()?);
            self.members = Some(r.list(|r| {
                let member = PlayerReference {
                    player_uid: r.guid()?,
                    last_online_real_time: r.i64()?,
                    player_name: r.string()?.into_owned(),
                };
                r.u8()?;
                Ok(member)
            })?);
            self.role_permissions = Some(r.list(|r| {
                Ok(GuildRolePermission {
                    role: r.u8()?,
                    permissions: r.list(Reader::u8)?,
                })
            })?);
        }
        // 100 rather than 30, in case an update or a mod raises the limit.
        if self
            .base_camp_level
            .is_some_and(|l| !(0..=100).contains(&l))
        {
            return Err(r.invalid("base level is outside 0 to 100"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unreal text: length with the final 0, the bytes, the 0.
    fn text(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&(s.len() as i32 + 1).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
        out.push(0);
    }

    #[test]
    fn a_huge_marker_count_fails_without_filling_memory() {
        // A Palworld v1.0 guild block that ends right after a marker count of 4 billion: each
        // marker would read no bytes. It must fail (every layout), not loop on empty markers.
        let mut raw = vec![1; 16]; // group id
        text(&mut raw, "Guild");
        raw.extend_from_slice(&0u32.to_le_bytes()); // character handles
        raw.push(1); // org type
        raw.extend_from_slice(&[0; 4]);
        raw.extend_from_slice(&0u32.to_le_bytes()); // base ids
        raw.extend_from_slice(&0i32.to_le_bytes());
        raw.extend_from_slice(&5i32.to_le_bytes()); // base camp level
        raw.extend_from_slice(&0u32.to_le_bytes()); // base points
        text(&mut raw, "Name");
        raw.extend_from_slice(&[2; 16]); // last name changer
        raw.extend_from_slice(&u32::MAX.to_le_bytes()); // guild markers
        assert!(Group::read(GroupType::Guild, &raw).is_err());
    }
}
