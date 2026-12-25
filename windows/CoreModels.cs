using System.Text.Json.Serialization;

namespace MacClean;

public enum RepoSort
{
    SizeDesc,
    AgeDesc,
    NameAsc
}

public static class RepoSortExtensions
{
    public static string Label(this RepoSort sort) => sort switch
    {
        RepoSort.SizeDesc => "Largest",
        RepoSort.AgeDesc => "Oldest",
        RepoSort.NameAsc => "Name",
        _ => "Largest"
    };

    public static RepoSort Next(this RepoSort sort) => sort switch
    {
        RepoSort.SizeDesc => RepoSort.AgeDesc,
        RepoSort.AgeDesc => RepoSort.NameAsc,
        RepoSort.NameAsc => RepoSort.SizeDesc,
        _ => RepoSort.SizeDesc
    };
}

public sealed class ScanThresholds
{
    [JsonPropertyName("jsDays")]
    public int JsDays { get; set; } = 7;

    [JsonPropertyName("rustDays")]
    public int RustDays { get; set; } = 30;

    [JsonPropertyName("androidDays")]
    public int AndroidDays { get; set; } = 14;

    [JsonPropertyName("swiftDays")]
    public int SwiftDays { get; set; } = 14;

    [JsonPropertyName("pythonDays")]
    public int PythonDays { get; set; } = 14;

    [JsonPropertyName("nixGCDays")]
    public int NixGcDays { get; set; } = 14;

    public int MaxAgeDays(string kind) => kind switch
    {
        "javascript" => JsDays,
        "rust" => RustDays,
        "android" => AndroidDays,
        "swift" => SwiftDays,
        "python" => PythonDays,
        _ => 14
    };
}

public sealed class NotificationConfig
{
    [JsonPropertyName("enabled")]
    public bool Enabled { get; set; }

    [JsonPropertyName("lowDiskThresholdGb")]
    public int LowDiskThresholdGb { get; set; } = 20;

    [JsonPropertyName("schedule")]
    public string Schedule { get; set; } = "weekly";

    [JsonPropertyName("customCron")]
    public string CustomCron { get; set; } = "0 9 * * 1";

    [JsonPropertyName("minReclaimableGb")]
    public int MinReclaimableGb { get; set; } = 1;

    [JsonIgnore]
    public ulong LowDiskThresholdBytes => (ulong)Math.Max(0, LowDiskThresholdGb) * 1_000_000_000UL;
}

public sealed class AutoCleanConfig
{
    [JsonPropertyName("cargoEnabled")]
    public bool CargoEnabled { get; set; }

    [JsonPropertyName("cargoIntervalDays")]
    public int CargoIntervalDays { get; set; } = 7;
}

public sealed class UpdateConfig
{
    [JsonPropertyName("autoCheck")]
    public bool AutoCheck { get; set; } = true;

    [JsonPropertyName("lastCheckedSecs")]
    public ulong? LastCheckedSecs { get; set; }

    [JsonPropertyName("skippedVersion")]
    public string? SkippedVersion { get; set; }
}

public sealed class AppConfig
{
    [JsonPropertyName("watchedFolders")]
    public List<string> WatchedFolders { get; set; } = [];

    [JsonPropertyName("thresholds")]
    public ScanThresholds Thresholds { get; set; } = new();

    [JsonPropertyName("pinnedRepoPaths")]
    public List<string> PinnedRepoPaths { get; set; } = [];

    [JsonPropertyName("cleanMode")]
    public string CleanMode { get; set; } = "moveToTrash";

    [JsonPropertyName("showStaleOnly")]
    public bool ShowStaleOnly { get; set; } = true;

    [JsonPropertyName("notifications")]
    public NotificationConfig Notifications { get; set; } = new();

    [JsonPropertyName("autoClean")]
    public AutoCleanConfig AutoClean { get; set; } = new();

    [JsonPropertyName("updates")]
    public UpdateConfig Updates { get; set; } = new();

    [JsonIgnore]
    public bool IsPermanentDelete => CleanMode == "deletePermanently";

    [JsonIgnore]
    public string CleanModeDisplayName => IsPermanentDelete ? "Delete Permanently" : "Move to Recycle Bin";
}

public sealed class DiskSpace
{
    [JsonPropertyName("availableBytes")]
    public ulong AvailableBytes { get; set; }

    [JsonPropertyName("totalBytes")]
    public ulong TotalBytes { get; set; }
}

public sealed class WorkerArtifact
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = "";

    [JsonPropertyName("path")]
    public string Path { get; set; } = "";

    [JsonPropertyName("relativePath")]
    public string RelativePath { get; set; } = "";

    [JsonPropertyName("kind")]
    public string Kind { get; set; } = "";

    [JsonPropertyName("kindDisplayName")]
    public string KindDisplayName { get; set; } = "";

    [JsonPropertyName("sizeBytes")]
    public ulong SizeBytes { get; set; }

    [JsonPropertyName("sharedCloneBytes")]
    public ulong SharedCloneBytes { get; set; }

    [JsonPropertyName("ageDays")]
    public int AgeDays { get; set; }

    [JsonPropertyName("isStale")]
    public bool IsStale { get; set; }

    [JsonPropertyName("isSelected")]
    public bool IsSelected { get; set; }
}

public sealed class WorkerRepo
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = "";

    [JsonPropertyName("rootPath")]
    public string RootPath { get; set; } = "";

    [JsonPropertyName("displayName")]
    public string DisplayName { get; set; } = "";

    [JsonPropertyName("parentPath")]
    public string ParentPath { get; set; } = "";

    [JsonPropertyName("daysSinceActivity")]
    public int DaysSinceActivity { get; set; }

    [JsonPropertyName("isPinned")]
    public bool IsPinned { get; set; }

    [JsonPropertyName("artifacts")]
    public List<WorkerArtifact> Artifacts { get; set; } = [];

    [JsonIgnore]
    public ulong TotalSizeBytes => Artifacts.Aggregate(0UL, (acc, a) => acc + a.SizeBytes);

    [JsonIgnore]
    public ulong SelectedSizeBytes => Artifacts.Where(a => a.IsSelected).Aggregate(0UL, (acc, a) => acc + a.SizeBytes);

    [JsonIgnore]
    public bool HasStaleArtifacts => Artifacts.Any(a => a.IsStale);
}

public sealed class WorkerSystemItem
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = "";

    [JsonPropertyName("idStr")]
    public string IdStr { get; set; } = "";

    [JsonPropertyName("title")]
    public string Title { get; set; } = "";

    [JsonPropertyName("subtitle")]
    public string Subtitle { get; set; } = "";

    [JsonPropertyName("commandDescription")]
    public string CommandDescription { get; set; } = "";

    [JsonPropertyName("estimatedSizeBytes")]
    public ulong? EstimatedSizeBytes { get; set; }

    [JsonPropertyName("sharedCloneBytes")]
    public ulong SharedCloneBytes { get; set; }

    [JsonPropertyName("isAvailable")]
    public bool IsAvailable { get; set; }

    [JsonPropertyName("isSelected")]
    public bool IsSelected { get; set; }

    [JsonPropertyName("isCliTask")]
    public bool IsCliTask { get; set; }
}

public sealed class WorkerStatePayload
{
    [JsonPropertyName("config")]
    public AppConfig Config { get; set; } = new();

    [JsonPropertyName("suggestedFolders")]
    public List<string> SuggestedFolders { get; set; } = [];

    [JsonPropertyName("appVersion")]
    public string AppVersion { get; set; } = "0.8.0";

    [JsonPropertyName("installChannel")]
    public string InstallChannel { get; set; } = "windowsMsi";

    [JsonPropertyName("installChannelDisplayName")]
    public string InstallChannelDisplayName { get; set; } = "Windows Installer";

    [JsonPropertyName("supportsInAppInstall")]
    public bool SupportsInAppInstall { get; set; }

    [JsonPropertyName("shouldAutoCheckUpdates")]
    public bool ShouldAutoCheckUpdates { get; set; }

    [JsonPropertyName("schedulerBackend")]
    public string SchedulerBackend { get; set; } = "Task Scheduler";

    [JsonPropertyName("homeDir")]
    public string? HomeDir { get; set; }
}

public sealed class SaveConfigResponsePayload
{
    [JsonPropertyName("state")]
    public WorkerStatePayload? State { get; set; }

    [JsonPropertyName("schedulerMessage")]
    public string? SchedulerMessage { get; set; }

    [JsonPropertyName("schedulerError")]
    public string? SchedulerError { get; set; }
}

public sealed class WorkerScanPayload
{
    [JsonPropertyName("repos")]
    public List<WorkerRepo> Repos { get; set; } = [];

    [JsonPropertyName("systemItems")]
    public List<WorkerSystemItem> SystemItems { get; set; } = [];

    [JsonPropertyName("diskSpace")]
    public DiskSpace? DiskSpace { get; set; }

    [JsonPropertyName("cancelled")]
    public bool Cancelled { get; set; }
}

public sealed class WorkerCleanPayload
{
    [JsonPropertyName("anyTrashed")]
    public bool AnyTrashed { get; set; }

    [JsonPropertyName("cancelled")]
    public bool Cancelled { get; set; }

    [JsonPropertyName("failures")]
    public int Failures { get; set; }

    [JsonPropertyName("freedBytes")]
    public ulong FreedBytes { get; set; }

    [JsonPropertyName("trashedBytes")]
    public ulong TrashedBytes { get; set; }
}

public sealed class ValidateCronPayload
{
    [JsonPropertyName("valid")]
    public bool Valid { get; set; }

    [JsonPropertyName("error")]
    public string? Error { get; set; }
}

public sealed class ReleaseAssetInfo
{
    [JsonPropertyName("name")]
    public string Name { get; set; } = "";

    [JsonPropertyName("downloadUrl")]
    public string DownloadUrl { get; set; } = "";

    [JsonPropertyName("size")]
    public ulong? Size { get; set; }

    [JsonPropertyName("sha256Url")]
    public string? Sha256Url { get; set; }
}

public sealed class ReleaseInfo
{
    [JsonPropertyName("version")]
    public string Version { get; set; } = "";

    [JsonPropertyName("tag")]
    public string Tag { get; set; } = "";

    [JsonPropertyName("htmlUrl")]
    public string HtmlUrl { get; set; } = "";

    [JsonPropertyName("body")]
    public string Body { get; set; } = "";

    [JsonPropertyName("publishedAt")]
    public string? PublishedAt { get; set; }

    [JsonPropertyName("asset")]
    public ReleaseAssetInfo? Asset { get; set; }
}

public sealed class CheckUpdatesPayload
{
    [JsonPropertyName("status")]
    public string Status { get; set; } = "";

    [JsonPropertyName("latestVersion")]
    public string? LatestVersion { get; set; }

    [JsonPropertyName("release")]
    public ReleaseInfo? Release { get; set; }

    [JsonPropertyName("canSelfInstall")]
    public bool? CanSelfInstall { get; set; }
}

public sealed class InstallUpdatePayload
{
    [JsonPropertyName("outcome")]
    public string Outcome { get; set; } = "";

    [JsonPropertyName("installerPath")]
    public string? InstallerPath { get; set; }
}

public static class FormatHelpers
{
    public static string FormatBytes(ulong bytes)
    {
        const double kb = 1_000.0;
        const double mb = 1_000_000.0;
        const double gb = 1_000_000_000.0;
        const double tb = 1_000_000_000_000.0;
        var b = (double)bytes;
        if (bytes < 1_000) return $"{bytes} B";
        if (b < mb) return $"{b / kb:F1} KB";
        if (b < gb) return $"{b / mb:F1} MB";
        if (b < tb) return $"{b / gb:F2} GB";
        return $"{b / tb:F2} TB";
    }

    public static string AbbreviateHome(string path, string? homeDir)
    {
        if (string.IsNullOrEmpty(homeDir)) return path;
        if (string.Equals(path, homeDir, StringComparison.OrdinalIgnoreCase)) return "~";
        if (path.StartsWith(homeDir + "\\", StringComparison.OrdinalIgnoreCase)
            || path.StartsWith(homeDir + "/", StringComparison.OrdinalIgnoreCase))
        {
            return "~" + path[homeDir.Length..];
        }
        return path;
    }
}
