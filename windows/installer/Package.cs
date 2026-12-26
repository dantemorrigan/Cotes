using System;
using System.IO;
using System.Runtime.InteropServices;
using Microsoft.Win32;

[assembly: DefaultDllImportSearchPaths(DllImportSearchPath.System32)]

namespace CotesSetup
{
    // Registration, rollback and removal are all handled by Windows Installer.
    public static partial class Package
    {
        public static readonly string DirectoryPath = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "Cotes");
        public static readonly string Executable = Path.Combine(DirectoryPath, "Cotes.exe");
        private const string Settings = @"HKEY_CURRENT_USER\Software\Cotes\Setup";
        public static bool Managed { get { return Registry.GetValue(Settings, "Version", null) != null; } }
        public static bool Desktop { get { return Registry.GetValue(Settings, "Desktop", null) != null; } }

        [DllImport("msi.dll", CharSet = CharSet.Unicode)]
        private static extern int MsiInstallProduct(string path, string properties);

        [DllImport("msi.dll", CharSet = CharSet.Unicode)]
        private static extern int MsiQueryProductState(string productCode);

        [DllImport("msi.dll")]
        private static extern int MsiSetInternalUI(int level, IntPtr owner);

        public const int FolderConflict = -1, LinkConflict = -2, NewerVersion = -3;

        private static bool LinkExists(Environment.SpecialFolder folder)
        {
            return File.Exists(Path.Combine(Environment.GetFolderPath(folder), "Cotes.lnk"));
        }

        public static int Install(bool desktop)
        {
            // Don't overwrite a portable copy or take ownership of unrelated shortcuts.
            bool managed = Managed;
            if (Directory.Exists(DirectoryPath) &&
                ((!managed && Directory.GetFileSystemEntries(DirectoryPath).Length != 0) ||
                (File.GetAttributes(DirectoryPath) & FileAttributes.ReparsePoint) != 0))
                return FolderConflict;
            if ((!managed && LinkExists(Environment.SpecialFolder.Programs)) ||
                (desktop && !Desktop && LinkExists(Environment.SpecialFolder.DesktopDirectory)))
                return LinkConflict;
            Version previous;
            if (Version.TryParse(Registry.GetValue(Settings, "Version", "") as string, out previous)
                && previous > new Version(Release)) return NewerVersion;

            string options = "REBOOT=ReallySuppress CREATE_DESKTOP=" + (desktop ? "1" : "0");
            if (MsiQueryProductState(ProductCode) == 5)
                options += " REINSTALL=ALL REINSTALLMODE=vomus";

            // MSI tracks the package filename across repairs. Randomize its directory only.
            string staging = Path.Combine(Path.GetTempPath(), "Cotes-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(staging);
            string file = Path.Combine(staging, "Cotes.msi");
            bool created = false;
            try
            {
                using (var input = typeof(Package).Assembly.GetManifestResourceStream("Cotes.msi"))
                using (var output = new FileStream(file, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                {
                    created = true;
                    input.CopyTo(output);
                }
                const int noInternalUI = 2;
                int oldUI = MsiSetInternalUI(noInternalUI, IntPtr.Zero);
                try { return MsiInstallProduct(file, options); }
                finally { MsiSetInternalUI(oldUI, IntPtr.Zero); }
            }
            finally
            {
                try
                {
                    if (created) File.Delete(file);
                    Directory.Delete(staging);
                }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
        }
    }
}
