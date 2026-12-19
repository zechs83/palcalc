using System.Reflection;
using System.Text;
using PalCalc.SaveReader;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// <c>--self-check</c> on the command line: proves a download works without opening a
/// window. It checks that libooz (the save decompressor packed inside the single file)
/// loads and decodes a known sample, and, given a save folder, reads that save. The
/// release workflow runs it on every download before publishing; exit code 0 means OK.
/// </summary>
public static class SelfCheck
{
    public const string Flag = "--self-check";

    // Kraken block produced by zao/ooz (`ooz -z --kraken`) from SamplePlainBytes(), with
    // the tool's 8-byte size header removed. A Palworld PlM1 save stores the same kind of block.
    public const string KrakenSampleHex =
        "8c0600004680004450616c43616c632030046c002d00081c08023217b40c4ff803f7ab88e19394a099a1e7287b78666d6f6b6f47b9fb0009fffc0410100009142e0100000000000000000080";

    /// <summary>The bytes <see cref="KrakenSampleHex"/> decodes to.</summary>
    public static byte[] SamplePlainBytes()
    {
        var body = new byte[256];
        for (var i = 0; i < body.Length; i++)
            body[i] = (byte)i;

        return Encoding.ASCII.GetBytes("PalCalc linux oodle ")
            .Concat(body)
            .Concat(Encoding.ASCII.GetBytes(" trailing-marker"))
            .ToArray();
    }

    /// <summary>The app version without the build suffix, such as <c>1.0.0</c>.</summary>
    public static string AppVersion
    {
        get
        {
            var informational = typeof(SelfCheck).Assembly
                .GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion ?? "";
            var plus = informational.IndexOf('+');
            return plus >= 0 ? informational[..plus] : informational;
        }
    }

    public static bool IsRequested(string[] args) =>
        args.Length > 0 && string.Equals(args[0], Flag, StringComparison.OrdinalIgnoreCase);

    /// <summary>Runs the checks and writes one line per check. Returns the process exit code.</summary>
    public static int Run(string[] args, TextWriter output, ISaveLoadService? saves = null)
    {
        output.WriteLine($"PalCalc Avalonia Edition {AppVersion}");
        var ok = true;
        try
        {
            if (LibOoz.IsMissingDependencies)
            {
                output.WriteLine("FAIL libooz: the library didn't load. " + SaveLoadService.OozMissingMessage);
                ok = false;
            }
            else
            {
                var expected = SamplePlainBytes();
                var decoded = LibOoz.Ooz_Decompress(Convert.FromHexString(KrakenSampleHex), expected.Length);
                var match = decoded.Take(expected.Length).SequenceEqual(expected);
                output.WriteLine(match ? "OK   libooz: loaded and decoded the sample" : "FAIL libooz: the sample decoded to the wrong bytes");
                ok &= match;
            }
        }
        catch (Exception ex)
        {
            output.WriteLine($"FAIL libooz: {ex.GetType().Name}: {ex.Message}");
            ok = false;
        }

        if (args.Length > 1)
        {
            try
            {
                var save = (saves ?? new SaveLoadService()).Load(args[1]);
                output.WriteLine($"OK   save: {save.WorldName}, {save.Pals.Count} pals, {save.Players.Count} players");
            }
            catch (Exception ex)
            {
                output.WriteLine($"FAIL save: {ex.Message}");
                ok = false;
            }
        }

        return ok ? 0 : 1;
    }
}
