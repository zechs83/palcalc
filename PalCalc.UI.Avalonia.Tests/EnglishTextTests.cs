using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class EnglishTextTests
{
    [TestMethod]
    [DataRow("Arsox", "an Arsox")]
    [DataRow("Anubis (#100)", "an Anubis (#100)")]
    [DataRow("Eikthyrdeer", "an Eikthyrdeer")]
    [DataRow("Icelyn", "an Icelyn")]
    [DataRow("Orserk", "an Orserk")]
    [DataRow("Univolt", "a Univolt")]
    [DataRow("Lamball", "a Lamball")]
    [DataRow("", "a ")]
    public void WithArticle_PicksAOrAn(string word, string expected) =>
        Assert.AreEqual(expected, EnglishText.WithArticle(word));
}
