//! Structure types for map keys, map values, and sets of structures. The save doesn't store
//! them, so they come from this table: PalCalc.SaveReader's `PalWorldTypeHints.cs`
//! (originally from palworld-save-tools), copied in the same order.

/// (path, structure type) pairs.
pub const TYPE_HINTS: &[(&str, &str)] = &[
    (
        ".worldSaveData.CharacterContainerSaveData.Key",
        "StructProperty",
    ),
    (
        ".worldSaveData.CharacterSaveParameterMap.Key",
        "StructProperty",
    ),
    (
        ".worldSaveData.CharacterSaveParameterMap.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.FoliageGridSaveDataMap.Key",
        "StructProperty",
    ),
    (
        ".worldSaveData.FoliageGridSaveDataMap.Value.ModelMap.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.FoliageGridSaveDataMap.Value.ModelMap.Value.InstanceDataMap.Key",
        "StructProperty",
    ),
    (
        ".worldSaveData.FoliageGridSaveDataMap.Value.ModelMap.Value.InstanceDataMap.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.FoliageGridSaveDataMap.Value",
        "StructProperty",
    ),
    (".worldSaveData.ItemContainerSaveData.Key", "StructProperty"),
    (
        ".worldSaveData.MapObjectSaveData.MapObjectSaveData.ConcreteModel.ModuleMap.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.MapObjectSaveData.MapObjectSaveData.Model.EffectMap.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.MapObjectSpawnerInStageSaveData.Key",
        "StructProperty",
    ),
    (
        ".worldSaveData.MapObjectSpawnerInStageSaveData.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.MapObjectSpawnerInStageSaveData.Value.SpawnerDataMapByLevelObjectInstanceId.Key",
        "Guid",
    ),
    (
        ".worldSaveData.MapObjectSpawnerInStageSaveData.Value.SpawnerDataMapByLevelObjectInstanceId.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.MapObjectSpawnerInStageSaveData.Value.SpawnerDataMapByLevelObjectInstanceId.Value.ItemMap.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.WorkSaveData.WorkSaveData.WorkAssignMap.Value",
        "StructProperty",
    ),
    (".worldSaveData.BaseCampSaveData.Key", "Guid"),
    (".worldSaveData.BaseCampSaveData.Value", "StructProperty"),
    (
        ".worldSaveData.BaseCampSaveData.Value.ModuleMap.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.ItemContainerSaveData.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.CharacterContainerSaveData.Value",
        "StructProperty",
    ),
    (".worldSaveData.GroupSaveDataMap.Key", "Guid"),
    (".worldSaveData.GroupSaveDataMap.Value", "StructProperty"),
    (
        ".worldSaveData.EnemyCampSaveData.EnemyCampStatusMap.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.DungeonSaveData.DungeonSaveData.MapObjectSaveData.MapObjectSaveData.Model.EffectMap.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.DungeonSaveData.DungeonSaveData.MapObjectSaveData.MapObjectSaveData.ConcreteModel.ModuleMap.Value",
        "StructProperty",
    ),
    (".worldSaveData.InvaderSaveData.Key", "Guid"),
    (".worldSaveData.InvaderSaveData.Value", "StructProperty"),
    (
        ".worldSaveData.OilrigSaveData.OilrigMap.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.InvaderDeclarationSaveData.ValidatedStartPointIds.StructProperty",
        "Guid",
    ),
    (".worldSaveData.SupplySaveData.SupplyInfos.Key", "Guid"),
    (
        ".worldSaveData.SupplySaveData.SupplyInfos.Value",
        "StructProperty",
    ),
    (".worldSaveData.GuildExtraSaveDataMap.Key", "Guid"),
    (
        ".worldSaveData.GuildExtraSaveDataMap.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.EnemyCampSaveData.EnemyCampStatusMap.Value.TreasureBoxInfoMapBySpawnerName.Value",
        "StructProperty",
    ),
    (
        ".worldSaveData.DungeonSaveData.DungeonSaveData.RewardSaveDataMap.Key",
        "Guid",
    ),
    (
        ".worldSaveData.DungeonSaveData.DungeonSaveData.RewardSaveDataMap.Value",
        "StructProperty",
    ),
    (".SaveData.Local_MaxFriendshipPalIds.Key", "Guid"),
    (
        ".SaveData.Local_MaxFriendshipPalIds.Value",
        "StructProperty",
    ),
];

/// The structure type stored at `path`, if the table has it.
pub fn type_hint(path: &str) -> Option<&'static str> {
    TYPE_HINTS.iter().find(|(p, _)| *p == path).map(|&(_, t)| t)
}
