using Avalonia.Controls;
using PalCalc.Model;
using PalCalc.UI.Avalonia.ViewModels;
using PalCalc.UI.Avalonia.Views;

namespace PalCalc.UI.Avalonia.Tests;

// These build real Avalonia controls. Avalonia's property cache isn't thread-safe, so
// running them alongside each other could crash at random; they run one at a time.
[TestClass]
[DoNotParallelize]
public class SearchableDropDownTests
{
    [TestMethod]
    public void Choose_SelectsTheExactItem_EvenWhenItIsNotFirst()
    {
        var items = new[] { "Chikipi", "Lamball", "Cattiva", "Vixy", "Foxparks" };
        var drop = new SearchableDropDown { ItemsSource = items };

        drop.Open();
        Assert.IsTrue(drop.IsDropDownOpen);
        Assert.AreEqual("Chikipi", drop.VisibleItems[0]);

        drop.Choose("Vixy");

        Assert.AreEqual("Vixy", drop.SelectedItem);
        Assert.AreEqual("Vixy", drop.Text);
        Assert.IsFalse(drop.IsDropDownOpen);
    }

    [TestMethod]
    public void Typing_FiltersTheList_WithoutChangingAPartialSelection()
    {
        var drop = new SearchableDropDown
        {
            ItemsSource = new[] { "Chikipi", "Lamball", "Vixy" },
        };
        drop.Choose("Lamball");

        drop.Text = "vi";
        drop.Open();

        Assert.AreEqual("Lamball", drop.SelectedItem);
        CollectionAssert.AreEqual(new[] { "Vixy" }, drop.VisibleItems.Cast<string>().ToArray());

        drop.Choose(drop.VisibleItems.Single());
        Assert.AreEqual("Vixy", drop.SelectedItem);
        Assert.AreEqual("Vixy", drop.Text);
    }

    [TestMethod]
    public void ClearingTheText_ClearsTheSelection()
    {
        var drop = new SearchableDropDown { ItemsSource = new[] { "Swift", "Lucky" } };
        drop.Choose("Swift");
        Assert.AreEqual("Swift", drop.SelectedItem);

        drop.ClearSelection();

        Assert.IsNull(drop.SelectedItem);
        Assert.AreEqual("", drop.Text);
    }

    [TestMethod]
    public void Open_KeepsThePopupReady_AfterTheComboBoxRestyle()
    {
        var drop = new SearchableDropDown { ItemsSource = new[] { "Chikipi", "Vixy" } };
        drop.Open();

        Assert.IsTrue(drop.IsDropDownOpen);
        CollectionAssert.AreEqual(new[] { "Chikipi", "Vixy" }, drop.VisibleItems.Cast<string>().ToArray());
        drop.Choose("Vixy");
        Assert.AreEqual("Vixy", drop.SelectedItem);
        Assert.IsFalse(drop.IsDropDownOpen);
    }

    [TestMethod]
    public void PassiveSlot_ChooseLaterItem_UpdatesTheSharedTarget()
    {
        var db = PalDB.LoadEmbedded();
        var target = new TargetSelectionViewModel(db);
        var slot = target.RequiredSlots[0];
        var later = slot.FilteredOptions.Skip(8).First();

        slot.Selected = later;

        Assert.AreSame(later, slot.Selected);
        Assert.AreEqual(later.Name, slot.Query);
        Assert.AreEqual(later.Name, target.SelectedPassives.Single().Name);
    }
}
