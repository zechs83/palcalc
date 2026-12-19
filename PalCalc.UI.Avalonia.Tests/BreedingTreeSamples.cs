using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;

namespace PalCalc.UI.Avalonia.Tests;

/// <summary>
/// Small pals for the breeding-tree tests. Species names are unique in the
/// embedded database, so <c>ToPal</c> can't hit the Chikipi/Gumoss duplicates.
/// </summary>
internal static class BreedingTreeSamples
{
    public static readonly PalDB Db = PalDB.LoadEmbedded();

    public static OwnedPalReference Owned(
        string name,
        PalGender gender,
        string? nickname = null,
        int index = 0,
        LocationType location = LocationType.Palbox,
        params PassiveSkill[] passives) =>
        new(
            new PalInstance
            {
                OwnerPlayerId = "tree-player",
                Pal = name.ToPal(Db),
                Gender = gender,
                NickName = nickname,
                PassiveSkills = passives.ToList(),
                Location = new PalLocation
                {
                    ContainerId = "tree-box",
                    Type = location,
                    Index = index,
                },
                IV_HP = 10,
                IV_Shot = 20,
                IV_Defense = 30,
                ActiveSkills = [],
                EquippedActiveSkills = [],
                Level = 1,
            },
            passives.ToList(),
            new IV_Set(IV_Value.Random, IV_Value.Random, IV_Value.Random),
            AttackProfile.Inactive);

    public static BredPalReference Breed(
        string child,
        IPalReference parent1,
        IPalReference parent2,
        int eggs = 4,
        MaterializedAttackInheritance? attacks = null) =>
        new(
            new GameSettings(),
            child.ToPal(Db),
            PalGender.FEMALE,
            parent1,
            parent2,
            eggs,
            [],
            new BreedingOutcome(BreedingMethod.Ordinary, 0.5f),
            new IV_Set(new IV_Value(true, 80, 100), IV_Value.Random, new IV_Value(true, 50, 50)),
            1f,
            AttackProfile.Inactive,
            attacks,
            0);

    public static WildPalReference Wild(string name, bool reverser)
    {
        var wild = new WildPalReference(
            name.ToPal(Db),
            [],
            1,
            Db.BreedingMechanics,
            AttackProfile.Inactive,
            new LevelRequirements(1, 1));
        return (WildPalReference)wild.WithGuaranteedGender(Db, PalGender.FEMALE, reverser);
    }
}
