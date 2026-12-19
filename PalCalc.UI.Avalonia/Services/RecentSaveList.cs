namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Keeps the recent-saves list newest first, without duplicates, and short.
/// </summary>
public static class RecentSaveList
{
    public const int MaxEntries = 8;

    /// <summary>
    /// Returns a new list with <paramref name="entry"/> at the front. An older entry for the
    /// same folder is dropped, and the list is cut to <see cref="MaxEntries"/>.
    /// </summary>
    public static List<RecentSaveEntry> Add(IEnumerable<RecentSaveEntry> current, RecentSaveEntry entry)
    {
        ArgumentNullException.ThrowIfNull(entry);

        var list = new List<RecentSaveEntry> { entry };
        list.AddRange((current ?? []).Where(other =>
            other is not null && !SaveLocator.PathComparer.Equals(other.Path, entry.Path)));
        return list.Take(MaxEntries).ToList();
    }
}
