using System.Text;
using PalCalc.SaveReader;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class LibOozTests
{
    // Kraken block produced by zao/ooz (`ooz -z --kraken`) from ExpectedPlain(),
    // with the tool's 8-byte size header removed. Ooz_Decompress wants the raw block,
    // which is also what a Palworld PlM1 save stores after its own header.
    private const string KrakenHex =
        "8c0600004680004450616c43616c632030046c002d00081c08023217b40c4ff803f7ab88e19394a099a1e7287b78666d6f6b6f47b9fb0009fffc0410100009142e0100000000000000000080";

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

    private static byte[] ExpectedPlain()
    {
        var body = new byte[256];
        for (var i = 0; i < body.Length; i++)
            body[i] = (byte)i;

        return Encoding.ASCII.GetBytes("PalCalc linux oodle ")
            .Concat(body)
            .Concat(Encoding.ASCII.GetBytes(" trailing-marker"))
            .ToArray();
    }
}
