// tree <cases.json> <out.json>: breeding-tree cards, connectors, and zoom math
// (BreedingTreeLayoutBuilder, BreedingTreeViewState), for
// rust/crates/palcalc-app/tests/tree_parity.rs.
//
// Each case is { "name": "owned" | "bred" | ... }. The dump builds the same kind of
// sample graph the C# tree tests use, walks it into a node table Rust can rebuild,
// and writes the layout the C# builder produced. View-state cases are listed once
// on the first answer.
using System.Runtime.CompilerServices;
using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.UI.Avalonia.BreedingTree;

static class TreeDump
{
    static readonly PalDB Db = PalDB.LoadEmbedded();

    public static void Write(Utf8JsonWriter w, string casesPath)
    {
        using var cases = JsonDocument.Parse(File.ReadAllBytes(casesPath));
        w.WriteStartArray();
        var first = true;
        foreach (var c in cases.RootElement.EnumerateArray())
        {
            var name = c.TryGetProperty("name", out var n) ? n.GetString() ?? "" : "";
            w.WriteStartObject();
            w.WriteString("name", name);
            WriteSample(w, name);
            if (first)
            {
                WriteView(w);
                first = false;
            }
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    static void WriteSample(Utf8JsonWriter w, string name)
    {
        var settings = new GameSettings();
        IPalReference root;
        List<PassiveSkill>? required = null;
        List<PassiveSkill>? optional = null;
        List<ActiveSkill>? attacks = null;
        Dictionary<string, string>? owners = new() { ["tree-player"] = "Robin" };

        switch (name)
        {
            case "owned":
                root = Owned("Lamball", PalGender.MALE, "Ace");
                break;
            case "owned-party":
                root = Owned("Cattiva", PalGender.FEMALE, location: LocationType.PlayerParty);
                break;
            case "owned-base":
                root = Owned("Foxparks", PalGender.MALE, location: LocationType.Base);
                break;
            case "owned-palbox-size":
                settings.LocationTypeGridWidths[LocationType.Palbox] = 4;
                settings.LocationTypeGridHeights[LocationType.Palbox] = 2;
                root = Owned("Lamball", PalGender.MALE, "Ace", index: 8);
                break;
            case "owned-reverser":
                root = ((OwnedPalReference)Owned("Lamball", PalGender.MALE, "Ace"))
                    .WithGuaranteedGender(Db, PalGender.FEMALE, true);
                break;
            case "wild":
                root = Wild("Cattiva", reverser: false);
                owners = null;
                break;
            case "wild-reverser":
                root = Wild("Cattiva", reverser: true);
                owners = null;
                break;
            case "wild-any":
                root = new WildPalReference(
                    "Lamball".ToPal(Db),
                    [],
                    0,
                    Db.BreedingMechanics,
                    AttackProfile.Inactive,
                    new LevelRequirements(1, 1));
                owners = null;
                break;
            case "bred":
                {
                    var swift = Passive("Swift");
                    var runner = Passive("Runner");
                    var nimble = Passive("Nimble");
                    required = [swift];
                    optional = [runner];
                    var parent = Owned("Lamball", PalGender.MALE, passives: [swift, runner, nimble, new RandomPassiveSkill()]);
                    root = Breed("Cattiva", parent, Owned("Foxparks", PalGender.FEMALE), 4);
                    break;
                }
            case "surgery":
                {
                    var removed = Passive("Runner");
                    var added = Passive("Swift");
                    root = new SurgeryTablePalReference(
                        Owned("Foxparks", PalGender.FEMALE, passives: [removed]),
                        [new ReplacePassiveSurgeryOperation(removed, added)]);
                    break;
                }
            case "surgery-add":
                {
                    var owned = (OwnedPalReference)Owned("Lamball", PalGender.MALE);
                    var reversed = (OwnedPalReference)owned.WithGuaranteedGender(Db, PalGender.FEMALE, true);
                    root = new SurgeryTablePalReference(reversed, [new AddPassiveSurgeryOperation(Passive("Swift"))]);
                    break;
                }
            case "composite":
                {
                    var male = (OwnedPalReference)Owned("Lamball", PalGender.MALE, "Buck", index: 0);
                    var female = (OwnedPalReference)Owned("Lamball", PalGender.FEMALE, "Doe", index: 1);
                    root = Breed("Cattiva", new CompositeOwnedPalReference(male, female), Owned("Foxparks", PalGender.MALE));
                    break;
                }
            case "shared":
                {
                    var shared = Owned("Lamball", PalGender.MALE, "Shared");
                    var left = Breed("Cattiva", shared, Owned("Foxparks", PalGender.FEMALE));
                    var right = Breed("Jolthog", shared, Owned("Depresso", PalGender.FEMALE));
                    root = Breed("Pengullet", left, right, 2);
                    break;
                }
            case "same-parent":
                {
                    var one = Owned("Lamball", PalGender.MALE, "Solo");
                    root = Breed("Cattiva", one, one);
                    break;
                }
            case "chain":
                root = Chain(6);
                break;
            case "attacks":
                {
                    var skill = Db.ActiveSkills.First(a => !string.IsNullOrWhiteSpace(a.Name));
                    attacks = [skill];
                    var inheritance = new MaterializedAttackInheritance(
                        AttackInheritanceMode.Normal,
                        [skill],
                        [new RandomActiveSkill()],
                        [skill],
                        [skill],
                        1f);
                    root = Breed(
                        "Cattiva",
                        Owned("Lamball", PalGender.MALE),
                        Owned("Foxparks", PalGender.FEMALE),
                        4,
                        inheritance);
                    break;
                }
            default:
                throw new ArgumentException($"unknown tree sample '{name}'");
        }

        var layout = BreedingTreeLayoutBuilder.Build(
            root,
            settings,
            Db,
            required,
            optional,
            ownerNames: owners,
            requiredAttacks: attacks);

        WriteGraph(w, root, settings, required, optional, attacks, owners);
        WriteLayout(w, layout);
    }

    static void WriteGraph(
        Utf8JsonWriter w,
        IPalReference root,
        GameSettings settings,
        List<PassiveSkill>? required,
        List<PassiveSkill>? optional,
        List<ActiveSkill>? attacks,
        Dictionary<string, string>? owners)
    {
        var ids = new Dictionary<IPalReference, int>(ReferenceEqualityComparer.Instance);
        var nodes = new List<IPalReference>();
        void Walk(IPalReference pal)
        {
            if (ids.ContainsKey(pal))
                return;
            ids[pal] = nodes.Count;
            nodes.Add(pal);
            foreach (var child in Inputs(pal))
                if (child is not null)
                    Walk(child);
        }
        Walk(root);

        w.WriteNumber("root", ids[root]);
        w.WriteNumber("palboxWidth", settings.LocationTypeGridWidths[LocationType.Palbox]);
        w.WriteNumber("palboxHeight", settings.LocationTypeGridHeights[LocationType.Palbox] ?? 5);
        WriteNames(w, "requiredPassives", required);
        WriteNames(w, "optionalPassives", optional);
        w.WriteStartArray("requiredAttacks");
        foreach (var attack in attacks ?? [])
            w.WriteStringValue(attack.InternalName ?? "");
        w.WriteEndArray();
        w.WriteStartObject("ownerNames");
        if (owners is not null)
        {
            foreach (var (id, name) in owners)
                w.WriteString(id, name);
        }
        w.WriteEndObject();

        w.WriteStartArray("nodes");
        foreach (var pal in nodes)
            WriteNode(w, pal, ids);
        w.WriteEndArray();
    }

    static void WriteNode(Utf8JsonWriter w, IPalReference pal, Dictionary<IPalReference, int> ids)
    {
        w.WriteStartObject();
        w.WriteString("pal", pal.Pal?.InternalName ?? "");
        w.WriteString("gender", pal.Gender.ToString());
        w.WriteNumber("effort", pal.BreedingEffort.Ticks);
        w.WriteNumber("selfEffort", pal.SelfBreedingEffort.Ticks);
        w.WriteNumber("gold", pal.TotalCost);
        WritePassives(w, "passives", pal.EffectivePassives);
        WritePassives(w, "actualPassives", pal.ActualPassives);
        WriteIvs(w, pal.IVs);

        switch (pal)
        {
            case OwnedPalReference owned:
                w.WriteString("kind", "owned");
                WriteInstance(w, owned);
                break;
            case WildPalReference wild:
                w.WriteString("kind", "wild");
                w.WriteNumber("captures", wild.CapturesRequiredForGender);
                w.WriteNumber("randomPassives", wild.EffectivePassives.Count(p => p is RandomPassiveSkill));
                break;
            case BredPalReference bred:
                w.WriteString("kind", "bred");
                w.WriteNumber("parent1", ids[bred.Parent1]);
                w.WriteNumber("parent2", ids[bred.Parent2]);
                w.WriteNumber("eggs", bred.AvgRequiredBreedings);
                if (bred.MaterializedAttackInheritance is { } inheritance)
                {
                    w.WriteStartArray("parent1Loadout");
                    foreach (var attack in inheritance.Parent1Loadout)
                        w.WriteStringValue(attack.InternalName ?? "");
                    w.WriteEndArray();
                    w.WriteStartArray("parent2Loadout");
                    foreach (var attack in inheritance.Parent2Loadout)
                        w.WriteStringValue(attack.InternalName ?? "");
                    w.WriteEndArray();
                }
                break;
            case SurgeryTablePalReference surgery:
                w.WriteString("kind", "surgery");
                w.WriteNumber("input", ids[surgery.Input]);
                w.WriteStartArray("operations");
                foreach (var op in surgery.Operations)
                {
                    w.WriteStartObject();
                    switch (op)
                    {
                        case AddPassiveSurgeryOperation add:
                            w.WriteString("added", add.AddedPassive.InternalName);
                            break;
                        case ReplacePassiveSurgeryOperation replace:
                            w.WriteString("removed", replace.RemovedPassive.InternalName);
                            w.WriteString("added", replace.AddedPassive.InternalName);
                            break;
                    }
                    w.WriteEndObject();
                }
                w.WriteEndArray();
                break;
            case CompositeOwnedPalReference composite:
                w.WriteString("kind", "composite");
                w.WriteNumber("male", ids[composite.Male]);
                w.WriteNumber("female", ids[composite.Female]);
                break;
            default:
                w.WriteString("kind", "other");
                break;
        }
        w.WriteEndObject();
    }

    static void WriteInstance(Utf8JsonWriter w, OwnedPalReference owned)
    {
        var instance = owned.UnderlyingInstance;
        w.WriteString("saveGender", instance?.Gender.ToString() ?? "NONE");
        w.WriteString("nickname", instance?.NickName ?? "");
        w.WriteString("owner", instance?.OwnerPlayerId ?? "");
        w.WriteNumber("ivHp", instance?.IV_HP ?? 0);
        w.WriteNumber("ivShot", instance?.IV_Shot ?? 0);
        w.WriteNumber("ivDefense", instance?.IV_Defense ?? 0);
        w.WriteString("locationType", instance?.Location?.Type.ToString() ?? "Palbox");
        w.WriteNumber("locationIndex", instance?.Location?.Index ?? 0);
        w.WriteString("containerId", instance?.Location?.ContainerId ?? "");
        WritePassives(w, "instancePassives", instance?.PassiveSkills);
    }

    static void WriteLayout(Utf8JsonWriter w, BreedingTreeLayout layout)
    {
        w.WriteNumber("width", layout.Width);
        w.WriteNumber("height", layout.Height);
        w.WriteStartArray("layoutNodes");
        foreach (var node in layout.Nodes)
        {
            w.WriteStartObject();
            w.WriteNumber("id", node.Id);
            w.WriteNumber("x", node.X);
            w.WriteNumber("y", node.Y);
            w.WriteNumber("width", node.Width);
            w.WriteNumber("height", node.Height);
            w.WriteString("source", node.Source.ToString());
            w.WriteString("sourceLabel", node.SourceLabel);
            w.WriteString("speciesName", node.SpeciesName);
            w.WriteString("internalName", node.InternalName);
            w.WriteString("genderLabel", node.GenderLabel);
            w.WriteString("genderSymbol", node.GenderSymbol);
            w.WriteBoolean("usesGenderReverser", node.UsesGenderReverser);
            w.WriteString("reverserSymbol", node.ReverserSymbol);
            w.WriteString("titleText", node.TitleText);
            w.WriteString("nickname", node.Nickname);
            w.WriteString("ownerText", node.OwnerText);
            w.WriteString("locationText", node.LocationText.Replace("\r\n", "\n"));
            w.WriteString("detailText", node.DetailText);
            w.WriteString("ivsText", node.IvsText);
            w.WriteString("ivHp", node.IvHp);
            w.WriteString("ivAttack", node.IvAttack);
            w.WriteString("ivDefense", node.IvDefense);
            w.WriteString("attacksText", node.AttacksText);
            w.WriteString("initials", node.Initials);
            w.WriteBoolean("isTarget", node.IsTarget);
            w.WriteNumber("goldCost", node.GoldCost);
            w.WriteStartArray("passives");
            foreach (var chip in node.Passives)
            {
                w.WriteStartObject();
                w.WriteString("name", chip.Name);
                w.WriteString("role", chip.Role.ToString());
                w.WriteNumber("rank", chip.Rank);
                w.WriteString("tier", chip.Tier.ToString());
                w.WriteNumber("chevronCount", chip.ChevronCount);
                w.WriteBoolean("pointsDown", chip.PointsDown);
                w.WriteEndObject();
            }
            w.WriteEndArray();
            w.WriteEndObject();
        }
        w.WriteEndArray();
        w.WriteStartArray("edges");
        foreach (var edge in layout.Edges)
        {
            w.WriteStartObject();
            w.WriteNumber("startX", edge.StartX);
            w.WriteNumber("startY", edge.StartY);
            w.WriteNumber("endX", edge.EndX);
            w.WriteNumber("endY", edge.EndY);
            w.WriteNumber("control1X", edge.Control1X);
            w.WriteNumber("control1Y", edge.Control1Y);
            w.WriteNumber("control2X", edge.Control2X);
            w.WriteNumber("control2Y", edge.Control2Y);
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    static void WriteView(Utf8JsonWriter w)
    {
        w.WriteStartArray("view");
        void One(string name, BreedingTreeViewState state)
        {
            w.WriteStartObject();
            w.WriteString("name", name);
            w.WriteNumber("zoom", state.Zoom);
            w.WriteNumber("scrollX", state.ScrollX);
            w.WriteNumber("scrollY", state.ScrollY);
            w.WriteEndObject();
        }

        One("fit-small", BreedingTreeViewState.Fit(336, 180, 1280, 640));
        One("fit-large", BreedingTreeViewState.Fit(2400, 1600, 800, 500));
        One("fit-empty", BreedingTreeViewState.Fit(0, 180, 1280, 640));
        var start = BreedingTreeViewState.Centered(1, 2000, 1200, 800, 500);
        One("centered", start);
        One("zoom-at", start.ZoomAt(2, 100, 50, 2000, 1200, 800, 500));
        One("wheel", start.ZoomAt(Math.Pow(1.1, 1), 40, 20, 2000, 1200, 800, 500));
        One("button-in", start.ZoomAt(1.15, 400, 250, 2000, 1200, 800, 500));
        One("button-out", start.ZoomAt(1 / 1.15, 400, 250, 2000, 1200, 800, 500));
        One("pan", start.Pan(30, -12, 2000, 1200, 800, 500));
        var tiny = BreedingTreeViewState.Identity;
        for (var i = 0; i < 40; i++)
            tiny = tiny.ZoomAt(0.5, 0, 0, 2000, 1200, 800, 500);
        One("min-zoom", tiny);
        var huge = BreedingTreeViewState.Identity;
        for (var i = 0; i < 40; i++)
            huge = huge.ZoomAt(2, 10, 10, 400, 200, 800, 500);
        One("max-zoom", huge);
        w.WriteEndArray();
    }

    static IEnumerable<IPalReference?> Inputs(IPalReference pal) => pal switch
    {
        BredPalReference bred => [bred.Parent1, bred.Parent2],
        SurgeryTablePalReference surgery => [surgery.Input],
        CompositeOwnedPalReference composite => [composite.Male, composite.Female],
        _ => [],
    };

    static void WriteNames(Utf8JsonWriter w, string key, List<PassiveSkill>? skills)
    {
        w.WriteStartArray(key);
        foreach (var skill in skills ?? [])
            w.WriteStringValue(skill.InternalName ?? "");
        w.WriteEndArray();
    }

    static void WritePassives(Utf8JsonWriter w, string key, IEnumerable<PassiveSkill>? skills)
    {
        w.WriteStartArray(key);
        if (skills is not null)
        {
            foreach (var skill in skills)
            {
                if (skill is null)
                    continue;
                w.WriteStartObject();
                w.WriteString("internal", skill.InternalName ?? "");
                w.WriteString("name", skill.Name ?? "");
                w.WriteNumber("rank", skill.Rank);
                w.WriteBoolean("random", skill is RandomPassiveSkill);
                w.WriteEndObject();
            }
        }
        w.WriteEndArray();
    }

    static void WriteIvs(Utf8JsonWriter w, IV_Set ivs)
    {
        w.WriteStartArray("ivs");
        foreach (var iv in new[] { ivs.HP, ivs.Attack, ivs.Defense })
        {
            w.WriteStartObject();
            w.WriteBoolean("relevant", iv.IsRelevant);
            w.WriteNumber("min", iv.Min);
            w.WriteNumber("max", iv.Max);
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    static PassiveSkill Passive(string name) =>
        Db.StandardPassiveSkillsByName.TryGetValue(name, out var skill)
            ? skill
            : throw new ArgumentException($"no passive named {name}");

    static OwnedPalReference Owned(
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

    static BredPalReference Breed(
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

    static WildPalReference Wild(string name, bool reverser)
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

    static IPalReference Chain(int steps)
    {
        IPalReference current = Breed(
            "Lifmunk",
            Owned("Lamball", PalGender.MALE),
            Owned("Cattiva", PalGender.FEMALE));
        string[] next = ["Foxparks", "Jolthog", "Depresso", "Pengullet", "Daedream", "Fuddler"];
        for (var i = 1; i < steps; i++)
        {
            current = Breed(
                next[i - 1],
                current,
                Owned("Rushoar", PalGender.MALE, index: i));
        }
        return current;
    }
}
