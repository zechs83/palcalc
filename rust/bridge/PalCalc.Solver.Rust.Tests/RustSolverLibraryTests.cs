using System.Text.Json;

namespace PalCalc.Solver.Rust.Tests;

[TestClass]
public sealed class RustSolverLibraryTests
{
    [TestMethod]
    public void LibraryLoadsAndReportsItsVersion()
    {
        var loaded = RustSolverLibrary.TryLoad(out var version, out var error);

        Assert.IsTrue(loaded, error);
        Assert.IsNull(error);
        // Cargo.toml's version, e.g. 0.1.0.
        Assert.IsTrue(System.Version.TryParse(version, out _), $"Unexpected version '{version}'.");
    }

    [TestMethod]
    public void EchoSendsJsonBothWays()
    {
        var reply = RustSolverLibrary.EchoJson("""{"pal":"Anubis","passives":["Swift","Legend"],"steps":6}""");

        Assert.IsTrue(reply.IsSuccess, reply.Error);
        using var doc = JsonDocument.Parse(reply.Json!);
        Assert.AreEqual("Anubis", doc.RootElement.GetProperty("pal").GetString());
        Assert.AreEqual("Legend", doc.RootElement.GetProperty("passives")[1].GetString());
        Assert.AreEqual(6, doc.RootElement.GetProperty("steps").GetInt32());
    }

    [TestMethod]
    public void EchoKeepsNonEnglishText()
    {
        var reply = RustSolverLibrary.EchoJson("""{"name":"アヌビス ✓"}""");

        Assert.IsTrue(reply.IsSuccess, reply.Error);
        using var doc = JsonDocument.Parse(reply.Json!);
        Assert.AreEqual("アヌビス ✓", doc.RootElement.GetProperty("name").GetString());
    }

    [TestMethod]
    public void BadJsonComesBackAsAnError()
    {
        var reply = RustSolverLibrary.EchoJson("{not json");

        Assert.IsFalse(reply.IsSuccess);
        Assert.IsNull(reply.Json);
        StringAssert.Contains(reply.Error, "valid JSON");
    }

    [TestMethod]
    public void ManyCallsInARowDontLeakOrCrash()
    {
        // Each reply is allocated in Rust and freed by the bridge; a mistake there
        // tends to crash within a few thousand calls.
        for (var i = 0; i < 10_000; i++)
        {
            var reply = RustSolverLibrary.EchoJson($$"""{"i":{{i}}}""");
            Assert.IsTrue(reply.IsSuccess, reply.Error);
        }
    }
}
