using System.Runtime.InteropServices;
using System.Text.Json;

namespace PalCalc.Solver.Rust;

/// <summary>
/// The Rust solver library (<c>libpalcalc_solver.so</c> / <c>palcalc_solver.dll</c>).
/// Every call that can fail returns a JSON envelope; this class turns it into a
/// <see cref="RustReply"/> so callers never see raw pointers or crashes.
/// </summary>
public static partial class RustSolverLibrary
{
    /// <summary>
    /// Loads the library and reads its version. Returns false with a readable
    /// reason when it's missing or broken, so the app can fall back to the C# solver.
    /// </summary>
    public static bool TryLoad(out string version, out string? error)
    {
        try
        {
            version = Version();
            error = null;
            return true;
        }
        catch (Exception ex) when (ex is DllNotFoundException or EntryPointNotFoundException or BadImageFormatException)
        {
            version = "";
            error = $"The Rust solver library couldn't be loaded: {ex.Message}";
            return false;
        }
    }

    /// <summary>The library's version, for example <c>0.1.0</c>.</summary>
    public static string Version() =>
        Marshal.PtrToStringUTF8(Native.pcs_version()) ?? "";

    /// <summary>
    /// Sends <paramref name="json"/> to Rust and gets it back. Proves the bridge
    /// carries data both ways; the solver call in later phases works the same way.
    /// </summary>
    public static RustReply EchoJson(string json)
    {
        ArgumentNullException.ThrowIfNull(json);
        return TakeReply(Native.pcs_echo_json(json));
    }

    /// <summary>Copies a reply string out of Rust, frees it, and reads the envelope.</summary>
    private static RustReply TakeReply(IntPtr reply)
    {
        if (reply == IntPtr.Zero)
            return RustReply.Failure("The Rust solver sent no reply.");

        string text;
        try
        {
            text = Marshal.PtrToStringUTF8(reply) ?? "";
        }
        finally
        {
            Native.pcs_free_string(reply);
        }

        try
        {
            using var doc = JsonDocument.Parse(text);
            var root = doc.RootElement;
            if (root.TryGetProperty("ok", out var ok) && ok.ValueKind == JsonValueKind.True
                && root.TryGetProperty("value", out var value))
            {
                return RustReply.Success(value.GetRawText());
            }

            var error = root.TryGetProperty("error", out var e) && e.ValueKind == JsonValueKind.String
                ? e.GetString()
                : null;
            return RustReply.Failure(error ?? "The Rust solver reported an error without a message.");
        }
        catch (JsonException ex)
        {
            return RustReply.Failure($"The Rust solver's reply couldn't be read: {ex.Message}");
        }
    }

    /// <summary>
    /// Raw imports. Names match the <c>pcs_*</c> functions in palcalc-solver-rs/src/lib.rs.
    /// .NET finds <c>palcalc_solver</c> as libpalcalc_solver.so or palcalc_solver.dll beside the app.
    /// </summary>
    private static partial class Native
    {
        private const string Library = "palcalc_solver";

        // Static string owned by Rust: never freed.
        [LibraryImport(Library)]
        internal static partial IntPtr pcs_version();

        // Returns a string the caller must free with pcs_free_string.
        [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
        internal static partial IntPtr pcs_echo_json(string input);

        [LibraryImport(Library)]
        internal static partial void pcs_free_string(IntPtr text);
    }
}

/// <summary>
/// One answer from the Rust library: either <see cref="Json"/> (the "value" part of
/// the reply) or a readable <see cref="Error"/>.
/// </summary>
public sealed record RustReply(bool IsSuccess, string? Json, string? Error)
{
    public static RustReply Success(string json) => new(true, json, null);

    public static RustReply Failure(string error) => new(false, null, error);
}
