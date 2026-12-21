// gvas-events: what PalCalc.SaveReader's FArchiveReader reports while it reads each save, one
// line per visitor call, for rust/crates/palcalc-gvas/tests/csharp_parity.rs. The Rust test
// writes the same lines from palcalc-gvas's events (tests/common/mod.rs), so the formats
// here and there must stay identical.
//
// Lines are tab-separated: the path, the event, then its values. Floats are written as
// their bits, IDs like Guid.ToString(), byte lists as their length and FNV-1a hash, and a
// missing value as "-". Text escapes \, tab, CR, and LF.
//
// Saves are big (a world has over a million events), so each save's lines are grouped by
// the first two names of their path (".worldSaveData.CharacterSaveParameterMap"), with
// "header" first, and written as a count and FNV-1a hash per group. --lines writes every
// line too (for small saves, or to find where a save differs). A save that fails still
// writes the groups read before the error.
//
// type-hints: PalWorldTypeHints.Hints, to check the Rust copy.

using System.Globalization;
using System.Text;
using System.Text.Json;
using PalCalc.SaveReader;
using PalCalc.SaveReader.FArchive;
using PalCalc.SaveReader.FArchive.Custom;
using PalCalc.SaveReader.GVAS;

static class GvasEvents
{
    public static void Write(Utf8JsonWriter w, string folderOrFile, bool withLines)
    {
        List<(string full, string rel)> files;
        if (File.Exists(folderOrFile))
        {
            files = [(Path.GetFullPath(folderOrFile), Path.GetFileName(folderOrFile))];
        }
        else
        {
            var root = Path.GetFullPath(folderOrFile);
            files = Directory.EnumerateFiles(root, "*.sav", SearchOption.AllDirectories)
                .Select(f => (full: f, rel: Path.GetRelativePath(root, f).Replace('\\', '/')))
                .OrderBy(f => f.rel, StringComparer.Ordinal)
                .ToList();
        }

        w.WriteStartArray();
        foreach (var (full, rel) in files)
        {
            var sink = new Sink(withLines);
            string? error = null;
            try
            {
                CompressedSAV.WithDecompressedSave(full, stream =>
                {
                    using var reader = new FArchiveReader(stream, PalWorldTypeHints.Hints);
                    var visitor = new DumpVisitor(sink);
                    // The header is read before the properties, so its line comes first.
                    var header = GvasHeader.Read(reader);
                    sink.Add("header", HeaderLine(header));
                    reader.ReadPropertiesUntilEnd("", [visitor]);
                });
            }
            catch (Exception e)
            {
                error = e.Message;
            }

            w.WriteStartObject();
            w.WriteString("path", rel);
            if (error != null) w.WriteString("error", error);
            w.WriteStartArray("groups");
            foreach (var g in sink.Groups)
            {
                w.WriteStartObject();
                w.WriteString("key", g.Key);
                w.WriteNumber("count", g.Count);
                w.WriteString("fnv1a64", g.Hash.ToString("x16"));
                w.WriteEndObject();
            }
            w.WriteEndArray();
            if (withLines)
            {
                w.WriteStartArray("lines");
                foreach (var line in sink.Lines) w.WriteStringValue(line);
                w.WriteEndArray();
            }
            w.WriteEndObject();
            w.Flush();
        }
        w.WriteEndArray();
    }

    public static void WriteTypeHints(Utf8JsonWriter w)
    {
        w.WriteStartArray();
        foreach (var (path, type) in PalWorldTypeHints.Hints)
        {
            w.WriteStartArray();
            w.WriteStringValue(path);
            w.WriteStringValue(type);
            w.WriteEndArray();
        }
        w.WriteEndArray();
    }

    static string HeaderLine(GvasHeader h) => string.Join('\t',
        "header",
        I(h.SaveGameVersion), I(h.PackageFileVersionUE4), I(h.PackageFileVersionUE5),
        $"{I(h.EngineVersionMajor)}.{I(h.EngineVersionMinor)}.{I(h.EngineVersionPatch)}",
        I(h.EngineVersionChangelist), Esc(h.EngineVersionBranch), I(h.CustomVersionFormat),
        string.Join(';', h.CustomVersions.Select(c => $"{c.Item1}={I(c.Item2)}")),
        Esc(h.SaveGameClassName));

    public sealed class Group(string key)
    {
        public string Key = key;
        public long Count;
        public ulong Hash = 0xcbf29ce484222325;
    }

    public sealed class Sink(bool withLines)
    {
        public List<Group> Groups = [];
        public List<string> Lines = [];
        readonly Dictionary<string, Group> byKey = [];

        public void Add(string key, string line)
        {
            if (!byKey.TryGetValue(key, out var g))
            {
                g = new Group(key);
                byKey[key] = g;
                Groups.Add(g);
            }
            g.Count++;
            foreach (var b in Encoding.UTF8.GetBytes(line + "\n"))
            {
                g.Hash ^= b;
                g.Hash *= 0x100000001b3;
            }
            if (withLines) Lines.Add(line);
        }
    }

    // Formatting, shared with the Rust side.
    public static string I(long v) => v.ToString(CultureInfo.InvariantCulture);
    public static string I(ulong v) => v.ToString(CultureInfo.InvariantCulture);
    public static string F(float v) => BitConverter.SingleToUInt32Bits(v).ToString("x8");
    public static string D(double v) => BitConverter.DoubleToUInt64Bits(v).ToString("x16");
    public static string G(Guid? g) => g?.ToString() ?? "-";
    public static string B(bool b) => b ? "1" : "0";
    public static string Esc(string? s) => s == null ? "-" : s
        .Replace("\\", "\\\\").Replace("\t", "\\t").Replace("\r", "\\r").Replace("\n", "\\n");
    public static string Opt<T>(T? v, Func<T, string> f) where T : struct => v.HasValue ? f(v.Value) : "-";
    public static string List<T>(IEnumerable<T>? items, Func<T, string> f) =>
        items == null ? "-" : string.Join(';', items.Select(f));
    public static string Bytes(byte[] b)
    {
        ulong hash = 0xcbf29ce484222325;
        foreach (var x in b) { hash ^= x; hash *= 0x100000001b3; }
        return $"{I(b.Length)}\t{hash:x16}";
    }
    public static string Vec(VectorLiteral v) => $"{D(v.x)},{D(v.y)},{D(v.z)}";
    public static string Quat(QuaternionLiteral q) => $"{D(q.x)},{D(q.y)},{D(q.z)},{D(q.w)}";
    public static string Transform(FullTransform t) => $"{Quat(t.Rotation)},{Vec(t.Translation)},{Vec(t.Scale3d)}";

    /// Every C# visitor call except VisitLiteralProperty (it repeats the value that follows).
    sealed class DumpVisitor(Sink sink) : IVisitor("")
    {
        public override bool Matches(string path) => true;

        void Line(string path, string evt, params string[] values)
        {
            var dots = 0;
            var end = path.Length;
            for (var i = 0; i < path.Length; i++)
            {
                if (path[i] == '.' && ++dots == 3) { end = i; break; }
            }
            var line = values.Length == 0
                ? $"{Esc(path)}\t{evt}"
                : $"{Esc(path)}\t{evt}\t{string.Join('\t', values)}";
            sink.Add(path[..end], line);
        }

        public override void VisitByte(string path, byte value) => Line(path, "Byte", I(value));
        public override void VisitInt(string path, int value) => Line(path, "Int", I(value));
        public override void VisitUInt16(string path, ushort value) => Line(path, "UInt16", I(value));
        public override void VisitUInt32(string path, uint value) => Line(path, "UInt32", I(value));
        public override void VisitInt64(string path, long value) => Line(path, "Int64", I(value));
        public override void VisitUInt64(string path, ulong value) => Line(path, "UInt64", I(value));
        public override void VisitDouble(string path, int value) => Line(path, "FixedPoint64", I(value));
        public override void VisitFloat(string path, float value) => Line(path, "Float", F(value));
        public override void VisitString(string path, string value) => Line(path, "Str", Esc(value));
        public override void VisitBool(string path, bool value) => Line(path, "Bool", B(value));
        public override void VisitGuid(string path, Guid guid) => Line(path, "Guid", G(guid));
        public override void VisitDateTime(string path, ulong value) => Line(path, "DateTime", I(value));
        public override void VisitVector(string path, VectorLiteral value) => Line(path, "Vector", Vec(value));
        public override void VisitQuaternion(string path, QuaternionLiteral value) => Line(path, "Quat", Quat(value));
        public override void VisitLinearColor(string path, LinearColorLiteral v) =>
            Line(path, "LinearColor", $"{F(v.r)},{F(v.g)},{F(v.b)},{F(v.a)}");
        public override void VisitColor(string path, ColorLiteral v) =>
            Line(path, "Color", $"{I(v.b)},{I(v.g)},{I(v.r)},{I(v.a)}");
        public override void VisitByteArray(string path, byte[] value) => Line(path, "ByteArray", Bytes(value));

        public override IEnumerable<IVisitor> VisitEnumPropertyBegin(string path, EnumPropertyMeta meta)
        {
            Line(path, "EnumBegin", Esc(meta.EnumType), G(meta.Id));
            return [];
        }
        public override IEnumerable<IVisitor> VisitStructPropertyBegin(string path, StructPropertyMeta meta)
        {
            Line(path, "StructBegin", Esc(meta.StructType), G(meta.StructTypeId), G(meta.Id));
            return [];
        }
        public override IEnumerable<IVisitor> VisitArrayPropertyBegin(string path, ArrayPropertyMeta meta)
        {
            // Lists of structures leave ArrayType unset and put their content ID in Id.
            Line(path, "ArrayBegin", Esc(meta.ArrayType ?? "StructProperty"), G(meta.Id),
                Esc(meta.PropName), Esc(meta.PropType), Esc(meta.TypeName));
            return [];
        }
        public override IEnumerable<IVisitor> VisitMapPropertyBegin(string path, MapPropertyMeta meta)
        {
            Line(path, "MapBegin", Esc(meta.KeyType), Esc(meta.ValueType),
                Esc(meta.KeyStructType), Esc(meta.ValueStructType), G(meta.Id));
            return [];
        }
        public override IEnumerable<IVisitor> VisitSetPropertyBegin(string path, SetPropertyMeta meta)
        {
            Line(path, "SetBegin", Esc(meta.SetType), Esc(meta.StructType), G(meta.Id));
            return [];
        }
        public override IEnumerable<IVisitor> VisitCharacterPropertyBegin(string path)
        {
            Line(path, "CharacterBegin");
            return [];
        }
        public override IEnumerable<IVisitor> VisitArrayEntryBegin(string path, int index, ArrayPropertyMeta meta)
        {
            Line(path, "ArrayEntryBegin", I(index));
            return [];
        }
        public override IEnumerable<IVisitor> VisitMapEntryBegin(string path, int index, MapPropertyMeta meta)
        {
            Line(path, "MapEntryBegin", I(index));
            return [];
        }
        public override IEnumerable<IVisitor> VisitSetEntryBegin(string path, int index, SetPropertyMeta meta)
        {
            Line(path, "SetEntryBegin", I(index));
            return [];
        }

        public override void VisitEnumPropertyEnd(string path, EnumPropertyMeta meta) => Line(path, "EnumEnd");
        public override void VisitStructPropertyEnd(string path, StructPropertyMeta meta) => Line(path, "StructEnd");
        public override void VisitArrayPropertyEnd(string path, ArrayPropertyMeta meta) => Line(path, "ArrayEnd");
        public override void VisitMapPropertyEnd(string path, MapPropertyMeta meta) => Line(path, "MapEnd");
        public override void VisitSetPropertyEnd(string path, SetPropertyMeta meta) => Line(path, "SetEnd");
        public override void VisitCharacterPropertyEnd(string path, CharacterDataPropertyMeta meta) =>
            Line(path, "CharacterEnd", G(meta.GroupId));
        public override void VisitArrayEntryEnd(string path, int index, ArrayPropertyMeta meta) => Line(path, "ArrayEntryEnd", I(index));
        public override void VisitMapEntryEnd(string path, int index, MapPropertyMeta meta) => Line(path, "MapEntryEnd", I(index));
        public override void VisitSetEntryEnd(string path, int index, SetPropertyMeta meta) => Line(path, "SetEntryEnd", I(index));

        public override void VisitCharacterContainerProperty(string path, CharacterContainerDataProperty p) =>
            Line(path, "CharacterContainer", G(p.TypedMeta.PlayerUId), G(p.TypedMeta.InstanceId), I(p.PermissionTribeId));

        public override void VisitBaseCampProperty(string path, BaseCampDataProperty p) =>
            Line(path, "BaseCamp", G(p.Meta.Id), Esc(p.Name), I(p.State), Transform(p.Transform), F(p.AreaRange),
                G(p.GroupIdBelongTo), Transform(p.FastTravelLocalTransform), G(p.OwnerMapObjectInstanceId));

        public override void VisitWorkerDirectorProperty(string path, WorkerDirectorDataProperty p) =>
            Line(path, "WorkerDirector", G(p.Meta.Id), Transform(p.SpawnTransform), I(p.CurrentOrderType),
                I(p.CurrentBattleType), G(p.ContainerId));

        public override void VisitMapModelProperty(string path, MapModelDataProperty p) =>
            Line(path, "MapModel", G(p.Meta.Id), G(p.ConcreteModelInstanceId), G(p.BaseCampIdBelongTo),
                G(p.GroupIdBelongTo), I(p.CurrentHp), I(p.MaxHp), Transform(p.InitialTransformCache),
                G(p.RepairWorkId), G(p.OwnerSpawnerLevelObjectInstanceId), G(p.OwnerInstanceId),
                G(p.BuildPlayerUid), I(p.InteractRestrictType), G(p.StageInstanceIdBelongTo),
                B(p.StageInstanceIdBelongToValid), I(p.CreatedAt));

        public override void VisitCharacterGroupProperty(string path, GroupDataProperty g) =>
            Line(path, "Group", g.GroupType.ToString(), G(g.TypedMeta.Id), Esc(g.GroupName),
                List(g.CharacterHandleIds, h => $"{G(h.Guid)}/{G(h.InstanceId)}"),
                Opt(g.OrgType, v => I(v)), List(g.BaseIds, x => G(x)), Opt(g.BaseCampLevel, v => I(v)),
                List(g.MapObjectBasePointInstanceIds, x => G(x)), Esc(g.GuildName), G(g.PlayerUid),
                Esc(g.GuildName2), Opt(g.PlayerLastOnlineRealTime, v => I(v)), Esc(g.PlayerName),
                G(g.AdminPlayerUid),
                List(g.Members, m => $"{G(m.PlayerUid)}/{I(m.LastOnlineRealTime)}/{Esc(m.PlayerName)}"),
                List(g.GuildMarkers, m => Convert.ToHexStringLower(m.RawBytes)),
                List(g.GuildChestRoles, r => I(r)),
                List(g.RolePermissions, r => $"{I(r.Role)}:{string.Join(',', r.Permissions.Select(p => I(p)))}"));
    }
}
