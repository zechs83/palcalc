using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.UI.Avalonia.BreedingTree;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class BreedingTreeLayoutTests
{
    [TestMethod]
    public void Layout_RunsLeftToRight_AndConnectsParentOutputToChildInput()
    {
        var layout = BreedingTreeLayoutBuilder.Build(Chain(6));

        Assert.IsGreaterThan(6, layout.Nodes.Count);
        var target = layout.Nodes.Single(node => node.IsTarget);
        Assert.AreEqual(layout.Nodes.Max(node => node.X), target.X);
        Assert.IsNotEmpty(layout.Edges);

        foreach (var edge in layout.Edges)
        {
            var parent = NodeAtOutput(layout, edge);
            var child = NodeAtInput(layout, edge);
            Assert.IsLessThanOrEqualTo(child.X, parent.X + parent.Width, "A parent card must sit fully to the left of its child.");
            Assert.AreEqual(parent.OutputX, edge.StartX);
            Assert.AreEqual(parent.OutputY, edge.StartY);
            Assert.AreEqual(child.InputX, edge.EndX);
            Assert.AreEqual(child.InputY, edge.EndY);
            Assert.IsGreaterThanOrEqualTo(edge.StartX, edge.Control1X);
            Assert.IsLessThanOrEqualTo(edge.EndX, edge.Control1X);
            Assert.AreEqual(edge.StartY, edge.Control1Y);
            Assert.AreEqual(edge.EndY, edge.Control2Y);
        }

        AssertNoOverlap(layout);
    }

    [TestMethod]
    public void Layout_DoesNotOverlap_OnASixStepChain()
    {
        var layout = BreedingTreeLayoutBuilder.Build(Chain(6));
        var target = layout.Nodes.Single(node => node.IsTarget);
        var leaves = layout.Nodes.Where(node => node.Source == BreedingTreeSource.Owned).ToList();

        Assert.IsGreaterThanOrEqualTo(6, leaves.Count);
        foreach (var leaf in leaves)
            Assert.IsLessThan(target.X, leaf.X);
        AssertNoOverlap(layout);

        var again = BreedingTreeLayoutBuilder.Build(Chain(6));
        CollectionAssert.AreEqual(
            layout.Nodes.Select(node => node.X).ToList(),
            again.Nodes.Select(node => node.X).ToList());
        CollectionAssert.AreEqual(
            layout.Nodes.Select(node => node.Y).ToList(),
            again.Nodes.Select(node => node.Y).ToList());
    }

    [TestMethod]
    public void Layout_DrawsASharedParentOnce()
    {
        var shared = BreedingTreeSamples.Owned("Lamball", PalGender.MALE, "Shared");
        var left = BreedingTreeSamples.Breed("Cattiva", shared, BreedingTreeSamples.Owned("Foxparks", PalGender.FEMALE));
        var right = BreedingTreeSamples.Breed("Jolthog", shared, BreedingTreeSamples.Owned("Depresso", PalGender.FEMALE));
        var root = BreedingTreeSamples.Breed("Pengullet", left, right, 2);

        var layout = BreedingTreeLayoutBuilder.Build(root);

        Assert.AreEqual(1, layout.Nodes.Count(node => node.Nickname == "\"Shared\""));
        var sharedEdges = layout.Edges.Count(edge =>
        {
            var parent = NodeAtOutput(layout, edge);
            return parent.Nickname == "\"Shared\"";
        });
        Assert.IsGreaterThanOrEqualTo(2, sharedEdges);
        AssertNoOverlap(layout);
    }

    private static IPalReference Chain(int steps)
    {
        IPalReference current = BreedingTreeSamples.Breed(
            "Lifmunk",
            BreedingTreeSamples.Owned("Lamball", PalGender.MALE),
            BreedingTreeSamples.Owned("Cattiva", PalGender.FEMALE));

        string[] next = ["Foxparks", "Jolthog", "Depresso", "Pengullet", "Daedream", "Fuddler"];
        for (var i = 1; i < steps; i++)
        {
            current = BreedingTreeSamples.Breed(
                next[i - 1],
                current,
                BreedingTreeSamples.Owned("Rushoar", PalGender.MALE, index: i));
        }

        return current;
    }

    private static BreedingTreeNode NodeAtOutput(BreedingTreeLayout layout, BreedingTreeEdge edge) =>
        layout.Nodes.Single(node => node.OutputX == edge.StartX && node.OutputY == edge.StartY);

    private static BreedingTreeNode NodeAtInput(BreedingTreeLayout layout, BreedingTreeEdge edge) =>
        layout.Nodes.Single(node => node.InputX == edge.EndX && node.InputY == edge.EndY);

    private static void AssertNoOverlap(BreedingTreeLayout layout)
    {
        var nodes = layout.Nodes;
        for (var i = 0; i < nodes.Count; i++)
        {
            for (var j = i + 1; j < nodes.Count; j++)
                Assert.IsFalse(Overlaps(nodes[i], nodes[j]), $"{nodes[i].SpeciesName} overlaps {nodes[j].SpeciesName}.");
        }
    }

    private static bool Overlaps(BreedingTreeNode a, BreedingTreeNode b) =>
        a.X < b.X + b.Width && b.X < a.X + a.Width &&
        a.Y < b.Y + b.Height && b.Y < a.Y + a.Height;
}
