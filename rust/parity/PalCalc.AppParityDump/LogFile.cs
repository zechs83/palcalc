// log <cases.json> <out.json>: the C# app's log file (AppLogging), for
// rust/crates/palcalc-app/tests/log_parity.rs.
//
// Each case is { "files": [{ "name", "text" }], "phases": [[event, ...], ...] }: the files
// are put in the data folder first (older logs, say); then each phase starts the app's logging on a
// new data folder (the same folder for every phase, as when the app is started again),
// writes its events, and closes the log. An event is { "level" (Verbose ... Fatal),
// "source" (or null), "text", "exception" (or null) }; the text is written as it is, and
// an exception is a System.Exception with that message. For each case this writes the
// files in the folder afterwards, sorted by name: [{ "name", "text" }].
using System.Text.Json;
using PalCalc.UI.Avalonia.Services;
using Serilog;
using Serilog.Events;

static class LogFile
{
    public static void Write(Utf8JsonWriter w, string casesPath)
    {
        using var cases = JsonDocument.Parse(File.ReadAllBytes(casesPath));
        var root = Directory.CreateTempSubdirectory("palcalc-log-");
        try
        {
            w.WriteStartArray();
            var n = 0;
            foreach (var c in cases.RootElement.EnumerateArray())
            {
                var folder = Path.Combine(root.FullName, (n++).ToString());
                Directory.CreateDirectory(folder);
                foreach (var f in c.GetProperty("files").EnumerateArray())
                    File.WriteAllText(Path.Combine(folder, f.GetProperty("name").GetString()!), f.GetProperty("text").GetString());
                foreach (var phase in c.GetProperty("phases").EnumerateArray())
                {
                    AppLogging.Start(folder);
                    foreach (var e in phase.EnumerateArray())
                    {
                        var source = e.GetProperty("source").GetString();
                        var logger = source is null ? Log.Logger : Log.ForContext("SourceContext", source);
                        var text = e.GetProperty("text").GetString()!.Replace("{", "{{").Replace("}", "}}");
                        var ex = e.GetProperty("exception").GetString() is string message ? new Exception(message) : null;
                        logger.Write(Enum.Parse<LogEventLevel>(e.GetProperty("level").GetString()!), ex, text);
                    }
                    Log.CloseAndFlush();
                }

                w.WriteStartArray();
                foreach (var file in Directory.GetFiles(folder).OrderBy(f => f, StringComparer.Ordinal))
                {
                    w.WriteStartObject();
                    w.WriteString("name", Path.GetFileName(file));
                    w.WriteString("text", File.ReadAllText(file));
                    w.WriteEndObject();
                }
                w.WriteEndArray();
            }
            w.WriteEndArray();
        }
        finally
        {
            root.Delete(recursive: true);
        }
    }
}
