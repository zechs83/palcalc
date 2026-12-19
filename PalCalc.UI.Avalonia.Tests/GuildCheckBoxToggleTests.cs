using System.Reflection;
using Avalonia.Controls;
using PalCalc.Model;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

// These build real Avalonia controls. Avalonia's property cache isn't thread-safe, so
// running them alongside each other could crash at random; they run one at a time.
[TestClass]
[DoNotParallelize]
public class GuildCheckBoxToggleTests
{
    [TestMethod]
    public void AvaloniaCheckBox_WithThreeStateOff_UnchecksACheckedBox_AndStillShowsIndeterminate()
    {
        var box = new CheckBox
        {
            IsThreeState = false,
            IsChecked = true,
            Content = "Camp",
        };

        Toggle(box);
        Assert.IsFalse(box.IsChecked);
        Assert.AreEqual("Camp", box.Content);

        Toggle(box);
        Assert.IsTrue(box.IsChecked);

        // Binding null from the ViewModel still paints the mixed mark even
        // though a user click cannot cycle into that state.
        box.IsChecked = null;
        Assert.IsNull(box.IsChecked);
        Assert.IsTrue(box.Classes.Contains(":indeterminate"));

        // A click on that mixed box writes false. The guild ViewModel has to
        // treat that click as "check everyone", not "uncheck everyone".
        Toggle(box);
        Assert.IsFalse(box.IsChecked);
    }

    [TestMethod]
    public void GuildCheckBoxClick_UnchecksEveryPlayer_ThenChecksThemAgain()
    {
        var guild = CampGuild();
        var box = Bind(guild);

        Assert.IsTrue(box.IsChecked);
        Assert.AreEqual("Camp", box.Content);

        Toggle(box);
        Assert.IsFalse(guild.IsChecked);
        Assert.IsFalse(box.IsChecked);
        Assert.IsTrue(guild.Players.All(player => !player.IsChecked));

        Toggle(box);
        Assert.IsTrue(guild.IsChecked);
        Assert.IsTrue(box.IsChecked);
        Assert.IsTrue(guild.Players.All(player => player.IsChecked));
    }

    [TestMethod]
    public void GuildCheckBoxClick_OnIndeterminate_ChecksEveryPlayer()
    {
        var guild = CampGuild();
        guild.Players[1].IsChecked = false;
        var box = Bind(guild);

        Assert.IsNull(guild.IsChecked);
        Assert.IsNull(box.IsChecked);
        Assert.IsTrue(box.Classes.Contains(":indeterminate"));

        Toggle(box);
        Assert.IsTrue(guild.IsChecked);
        Assert.IsTrue(box.IsChecked);
        Assert.IsTrue(guild.Players.All(player => player.IsChecked));
        Assert.IsFalse(box.Classes.Contains(":indeterminate"));
    }

    private static GuildFilterNode CampGuild()
    {
        var alex = new PlayerFilterNode(new PlayerInstance { Name = "Alex", PlayerId = "p1" }, () => { });
        var casey = new PlayerFilterNode(new PlayerInstance { Name = "Casey", PlayerId = "p3" }, () => { });
        alex.IsChecked = true;
        casey.IsChecked = true;
        return new GuildFilterNode(
            new GuildInstance { Name = "Camp", Id = "g1", InternalName = "Camp", MemberIds = ["p1", "p3"] },
            [alex, casey],
            () => { });
    }

    private static CheckBox Bind(GuildFilterNode guild)
    {
        var box = new CheckBox
        {
            IsThreeState = false,
            Content = guild.Label,
            IsChecked = guild.IsChecked,
        };

        var syncing = false;
        box.PropertyChanged += (_, args) =>
        {
            if (syncing || args.Property != CheckBox.IsCheckedProperty)
                return;

            syncing = true;
            guild.IsChecked = box.IsChecked;
            box.IsChecked = guild.IsChecked;
            syncing = false;
        };
        guild.PropertyChanged += (_, args) =>
        {
            if (syncing || args.PropertyName != nameof(GuildFilterNode.IsChecked))
                return;

            syncing = true;
            box.IsChecked = guild.IsChecked;
            syncing = false;
        };
        return box;
    }

    private static void Toggle(CheckBox box)
    {
        var toggle = typeof(global::Avalonia.Controls.Primitives.ToggleButton)
            .GetMethod("Toggle", BindingFlags.Instance | BindingFlags.NonPublic);
        Assert.IsNotNull(toggle);
        toggle.Invoke(box, null);
    }
}
