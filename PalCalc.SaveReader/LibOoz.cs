using Serilog;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
#if !WINDOWS
using System.Reflection;
#endif

namespace PalCalc.SaveReader
{
    public static class LibOoz
    {
        private static ILogger logger = Log.ForContext(typeof(LibOoz));

        // https://github.com/zao/ooz
        //
        // Windows (the net9.0-windows build the WPF app uses) keeps the literal
        // "libooz.dll" name. Costura embeds that file in Release, and changing the
        // import name would stop it from finding the DLL.
        //
        // The plain net9.0 build is what the C# comparison program references on every OS. It
        // loads runtimes/<rid>/native/libooz.so or libooz.dll by path: our own builds from
        // packaging/build-libooz.sh. On Windows that one needs no VC++ redistributable.
#if WINDOWS
        private const string NativeLibraryFile = "libooz.dll";
#else
        private const string NativeLibraryFile = "libooz";
#endif

        [DllImport(NativeLibraryFile, CallingConvention = CallingConvention.Cdecl)]
        private static extern int Ooz_Decompress(
            byte[] src_buf,
            int src_len,
            byte[] dst,
            ulong dst_size,
            int u1,
            int u2,
            int u3,
            IntPtr u4,
            UIntPtr u5,
            IntPtr u6,
            IntPtr u7,
            IntPtr u8,
            UIntPtr u9,
            int u10
        );

#if !WINDOWS
        static LibOoz()
        {
            NativeLibrary.SetDllImportResolver(typeof(LibOoz).Assembly, ResolveNativeLibrary);
        }

        private static IntPtr ResolveNativeLibrary(string libraryName, Assembly assembly, DllImportSearchPath? searchPath)
        {
            if (libraryName.IndexOf("ooz", StringComparison.OrdinalIgnoreCase) < 0)
                return IntPtr.Zero;

            // DllImport("libooz") asks for "libooz". Pick the real filename for this OS
            // and load it from the app's folder, which is where the csproj copies it.
            // Returning zero lets the default probe run if we miss.
            var fileName = OperatingSystem.IsWindows() ? "libooz.dll" : "libooz.so";
            foreach (var path in CandidatePaths(fileName))
            {
                if (NativeLibrary.TryLoad(path, out var handle))
                    return handle;
            }

            return IntPtr.Zero;
        }

        private static IEnumerable<string> CandidatePaths(string fileName)
        {
            var rid = OperatingSystem.IsWindows() ? "win-x64" : "linux-x64";
            // AppContext.BaseDirectory, not assembly.Location: inside a single-file app
            // Location is empty. A single file unpacks libooz into .NET's own cache, which
            // the default probe (what runs when ResolveNativeLibrary returns zero) searches.
            var roots = new[]
            {
                AppContext.BaseDirectory,
            };

            // runtimes/<rid>/native first: on Windows, a from-source Debug build also gets
            // the original app's libooz.dll (which needs the VC++ redistributable) beside it.
            foreach (var root in roots.Where(root => !string.IsNullOrEmpty(root)).Distinct(StringComparer.Ordinal))
            {
                yield return Path.Combine(root, "runtimes", rid, "native", fileName);
                yield return Path.Combine(root, fileName);
            }
        }
#endif

        public static byte[] Ooz_Decompress(byte[] srcBuf, int decompressedSize)
        {
            var resBuf = new byte[decompressedSize + 128]; // (+128 to account for `SAFE_SPACE` constant)
            var res = Ooz_Decompress(srcBuf, srcBuf.Length, resBuf, (ulong)decompressedSize, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
            if (res < 0)
                logger.Warning("LibOoz reported a decompression error!");
            return resBuf;
        }

        // The WPF app's libooz.dll (costura-win-x64) needs the VC++ redistributable:
        // https://aka.ms/vc14/vc_redist.x64.exe. A missing DLL raises DllNotFoundException:
        // https://github.com/tylercamp/palcalc/issues/241. The plain net9.0 build uses its own
        // linux-x64 and win-x64 builds that need neither, so this is false there; other
        // systems still report it missing.
        public static bool IsMissingDependencies
        {
            get
            {
                try
                {
                    Ooz_Decompress(new byte[0], 0);
                    return false;
                }
                catch (DllNotFoundException)
                {
                    return true;
                }
            }
        }
    }
}
