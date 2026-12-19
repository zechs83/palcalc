using System.Text;
using PalCalc.SaveReader;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class LibOozTests
{
    // The same sample the app's --self-check decodes. See SelfCheck.
    private const string KrakenHex = SelfCheck.KrakenSampleHex;

    [TestMethod]
    public void LinuxX64_LibraryLoads()
    {
        if (!OperatingSystem.IsLinux() || System.Runtime.InteropServices.RuntimeInformation.OSArchitecture != System.Runtime.InteropServices.Architecture.X64)
            Assert.Inconclusive("libooz.so is built for linux-x64.");

        Assert.IsFalse(LibOoz.IsMissingDependencies);
    }

    [TestMethod]
    public void KrakenPayload_DecompressesToTheOriginalBytes()
    {
        if (LibOoz.IsMissingDependencies)
            Assert.Inconclusive("libooz is not available on this system.");

        var expected = ExpectedPlain();
        var decoded = LibOoz.Ooz_Decompress(Convert.FromHexString(KrakenHex), expected.Length);

        // The native call writes into a buffer with spare space past the real bytes.
        CollectionAssert.AreEqual(expected, decoded.Take(expected.Length).ToArray());
    }

    [TestMethod]
    public void PlM1Stream_DecompressesThroughTheSaveReader()
    {
        if (LibOoz.IsMissingDependencies)
            Assert.Inconclusive("libooz is not available on this system.");

        var expected = ExpectedPlain();
        var compressed = Convert.FromHexString(KrakenHex);
        using var input = new MemoryStream();
        using (var writer = new BinaryWriter(input, Encoding.UTF8, leaveOpen: true))
        {
            writer.Write(expected.Length);
            writer.Write(compressed.Length);
            writer.Write(Encoding.ASCII.GetBytes("PlM1"));
            writer.Write(compressed);
            writer.Flush();
        }

        input.Position = 0;
        byte[]? actual = null;
        CompressedSAV.WithDecompressedSave(input, stream =>
        {
            using var copy = new MemoryStream();
            stream.CopyTo(copy);
            actual = copy.ToArray();
        });

        CollectionAssert.AreEqual(expected, actual);
    }

    private static byte[] ExpectedPlain() => SelfCheck.SamplePlainBytes();
}
