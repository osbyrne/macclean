using System.Text.Json;
using Microsoft.UI;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;
using Windows.Storage.Pickers;
using Windows.UI;

namespace MacClean;

public sealed partial class MainWindow : Window
{
    internal readonly CoreClient Core = new();

    internal AppConfig Config = new();
    internal List<string> SuggestedFolders = [];
    internal string AppVersion = "0.8.1";
    internal string InstallChannel = "windowsMsi";
    internal string InstallChannelDisplayName = "Windows Installer";
    internal bool SupportsInAppInstall = true;
    internal string SchedulerBackend = "Task Scheduler";
    internal string? HomeDir;

    internal List<WorkerRepo> Repos = [];
    internal List<WorkerSystemItem> SystemItems = [];
    internal DiskSpace? DiskSpace;

    internal bool IsScanning;
    internal bool IsCleaning;
    internal bool LastCleanupTrashed;
    internal string StatusMessage = "Ready to scan";

    internal string SearchQuery = "";
    internal RepoSort SortOrder = RepoSort.SizeDesc;
    internal readonly HashSet<string> ExpandedRepoIds = [];
    internal bool IsRootExpanded = true;
    internal bool IsReposExpanded = true;
    internal bool IsSystemExpanded = true;
    internal bool LowDiskBannerDismissed;

    internal string UpdatePhase = "idle";
    internal string? UpdateLatestVersion;
    internal ReleaseInfo? AvailableRelease;
    internal bool CanSelfInstallUpdate;
    internal ulong UpdateDownloadedBytes;
    internal ulong? UpdateTotalBytes;
    internal string? UpdateInstallerPath;
    internal string? UpdateErrorMessage;
    internal string? NotificationFeedback;
    internal bool NotificationFeedbackIsError;

    internal event Action? UpdateUiChanged;

    public MainWindow()
    {
        InitializeComponent();
        AppWindow.Resize(new SizeInt32(980, 680));
        Closed += (_, _) => Core.Dispose();
        _ = BootstrapAsync();
    }

    private async Task BootstrapAsync()
    {
        try
        {
            var (state, _) = await Core.CallDecodedAsync<WorkerStatePayload>("get_state");
            ApplyState(state);
            RefreshUi();

            if (Config.WatchedFolders.Count > 0)
            {
                _ = ScanNowAsync();
            }
            if (state.ShouldAutoCheckUpdates)
            {
                _ = CheckForUpdatesAsync(manual: false);
            }
        }
        catch (Exception ex)
        {
            StatusMessage = $"Core error: {ex.Message}";
            RefreshUi();
        }
    }

    private void ApplyState(WorkerStatePayload state)
    {
        Config = state.Config;
        SuggestedFolders = state.SuggestedFolders;
        AppVersion = state.AppVersion;
        InstallChannel = state.InstallChannel;
        InstallChannelDisplayName = state.InstallChannelDisplayName;
        SupportsInAppInstall = state.SupportsInAppInstall;
        SchedulerBackend = state.SchedulerBackend;
        HomeDir = state.HomeDir;
    }

    // MARK: - Derived Properties

    internal List<WorkerRepo> FilteredRepos()
    {
        var query = SearchQuery.Trim().ToLowerInvariant();
        var list = Repos.Where(r =>
        {
            if (Config.ShowStaleOnly && !r.HasStaleArtifacts) return false;
            if (!string.IsNullOrEmpty(query))
            {
                var matchesName = r.DisplayName.Contains(query, StringComparison.OrdinalIgnoreCase);
                var matchesPath = r.RootPath.Contains(query, StringComparison.OrdinalIgnoreCase);
                if (!matchesName && !matchesPath) return false;
            }
            return true;
        }).ToList();

        switch (SortOrder)
        {
            case RepoSort.SizeDesc:
                list.Sort((a, b) =>
                {
                    var cmp = b.TotalSizeBytes.CompareTo(a.TotalSizeBytes);
                    return cmp != 0 ? cmp : string.Compare(a.DisplayName, b.DisplayName, StringComparison.OrdinalIgnoreCase);
                });
                break;
            case RepoSort.AgeDesc:
                list.Sort((a, b) =>
                {
                    var cmp = b.DaysSinceActivity.CompareTo(a.DaysSinceActivity);
                    return cmp != 0 ? cmp : b.TotalSizeBytes.CompareTo(a.TotalSizeBytes);
                });
                break;
            case RepoSort.NameAsc:
                list.Sort((a, b) => string.Compare(a.DisplayName, b.DisplayName, StringComparison.OrdinalIgnoreCase));
                break;
        }
        return list;
    }

    internal List<WorkerSystemItem> AvailableSystemItems() =>
        SystemItems.Where(i => i.IsAvailable).ToList();

    internal int SelectedArtifactCount() =>
        FilteredRepos().Sum(r => r.Artifacts.Count(a => a.IsSelected));

    internal int SelectedSystemCount() =>
        SystemItems.Count(i => i.IsAvailable && i.IsSelected);

    internal ulong SelectedBytes()
    {
        var repoBytes = FilteredRepos().Aggregate(0UL, (acc, r) => acc + r.SelectedSizeBytes);
        var sysBytes = SystemItems
            .Where(i => i.IsAvailable && i.IsSelected && i.EstimatedSizeBytes.HasValue)
            .Aggregate(0UL, (acc, i) => acc + i.EstimatedSizeBytes!.Value);
        return repoBytes + sysBytes;
    }

    internal bool HasSelection() => SelectedArtifactCount() > 0 || SelectedSystemCount() > 0;

    internal bool IsDiskSpaceLow() =>
        Config.Notifications.Enabled
        && Config.Notifications.LowDiskThresholdGb > 0
        && DiskSpace is not null
        && DiskSpace.AvailableBytes < Config.Notifications.LowDiskThresholdBytes;

    internal ulong TotalReclaimableStaleBytes()
    {
        var repoBytes = Repos
            .Where(r => !r.IsPinned)
            .SelectMany(r => r.Artifacts)
            .Where(a => a.IsStale)
            .Aggregate(0UL, (acc, a) => acc + a.SizeBytes);
        var sysBytes = SystemItems
            .Where(i => i.IsAvailable && !i.IsCliTask && i.EstimatedSizeBytes.HasValue)
            .Aggregate(0UL, (acc, i) => acc + i.EstimatedSizeBytes!.Value);
        return repoBytes + sysBytes;
    }

    internal bool? RootCheckboxState(List<WorkerRepo> visible, List<WorkerSystemItem> availSys)
    {
        var total = visible.Sum(r => r.Artifacts.Count) + availSys.Count;
        if (total == 0) return false;
        var selected = visible.Sum(r => r.Artifacts.Count(a => a.IsSelected)) + availSys.Count(i => i.IsSelected);
        if (selected == 0) return false;
        if (selected == total) return true;
        return null;
    }

    internal bool? ReposCheckboxState(List<WorkerRepo> visible)
    {
        var total = visible.Sum(r => r.Artifacts.Count);
        if (total == 0) return false;
        var selected = visible.Sum(r => r.Artifacts.Count(a => a.IsSelected));
        if (selected == 0) return false;
        if (selected == total) return true;
        return null;
    }

    internal bool? SystemCheckboxState(List<WorkerSystemItem> availSys)
    {
        if (availSys.Count == 0) return false;
        var selected = availSys.Count(i => i.IsSelected);
        if (selected == 0) return false;
        if (selected == availSys.Count) return true;
        return null;
    }

    internal static bool? RepoCheckboxState(WorkerRepo repo)
    {
        if (repo.Artifacts.Count == 0) return false;
        var selected = repo.Artifacts.Count(a => a.IsSelected);
        if (selected == 0) return false;
        if (selected == repo.Artifacts.Count) return true;
        return null;
    }

    // MARK: - Core Operations

    internal async Task PersistConfigAsync(bool syncScheduler = false)
    {
        try
        {
            var (resp, _) = await Core.CallDecodedAsync<SaveConfigResponsePayload>(
                "save_config",
                new Dictionary<string, object?>
                {
                    ["config"] = Config,
                    ["syncScheduler"] = syncScheduler
                });
            if (syncScheduler)
            {
                if (!string.IsNullOrEmpty(resp.SchedulerError))
                {
                    NotificationFeedback = resp.SchedulerError;
                    NotificationFeedbackIsError = true;
                }
                else if (!string.IsNullOrEmpty(resp.SchedulerMessage))
                {
                    NotificationFeedback = resp.SchedulerMessage;
                    NotificationFeedbackIsError = false;
                }
            }
        }
        catch (Exception ex)
        {
            if (syncScheduler)
            {
                NotificationFeedback = $"Save error: {ex.Message}";
                NotificationFeedbackIsError = true;
            }
        }
    }

    internal void RecomputeStaleness()
    {
        foreach (var repo in Repos)
        {
            foreach (var art in repo.Artifacts)
            {
                art.IsStale = art.AgeDays >= Config.Thresholds.MaxAgeDays(art.Kind);
            }
        }
        foreach (var item in SystemItems.Where(i => i.Id == "nixGc"))
        {
            if (item.IsAvailable)
            {
                item.Subtitle = $"Delete generations older than {Config.Thresholds.NixGcDays} days";
            }
            item.CommandDescription = $"nix-collect-garbage --delete-older-than {Config.Thresholds.NixGcDays}d";
        }
    }

    internal async Task ScanNowAsync()
    {
        if (IsScanning) return;
        IsScanning = true;
        StatusMessage = "Scanning repositories and caches...";
        RefreshUi();

        try
        {
            var (payload, message) = await Core.CallDecodedAsync<WorkerScanPayload>(
                "scan",
                onProgress: data =>
                {
                    if (data.TryGetProperty("message", out var msgEl))
                    {
                        var msg = msgEl.GetString();
                        if (!string.IsNullOrEmpty(msg))
                        {
                            DispatcherQueue.TryEnqueue(() =>
                            {
                                if (IsScanning)
                                {
                                    StatusMessage = msg;
                                    StatusSubtitleText.Text = msg;
                                }
                            });
                        }
                    }
                });

            IsScanning = false;
            DiskSpace = payload.DiskSpace;
            if (payload.Cancelled)
            {
                StatusMessage = "Scan cancelled";
            }
            else
            {
                Repos = payload.Repos;
                SystemItems = payload.SystemItems;
                StatusMessage = message;
            }
        }
        catch (Exception ex)
        {
            IsScanning = false;
            StatusMessage = $"Scan failed: {ex.Message}";
        }
        RefreshUi();
    }

    internal async Task CleanSelectedAsync()
    {
        if (IsCleaning || !HasSelection()) return;
        IsCleaning = true;
        LastCleanupTrashed = false;
        StatusMessage = "Cleaning selected items...";
        RefreshUi();

        var artifacts = FilteredRepos()
            .SelectMany(r => r.Artifacts.Where(a => a.IsSelected))
            .Select(a => new Dictionary<string, object?>
            {
                ["path"] = a.Path,
                ["relativePath"] = a.RelativePath,
                ["sizeBytes"] = a.SizeBytes
            })
            .ToList();
        var sysIds = SystemItems
            .Where(i => i.IsAvailable && i.IsSelected)
            .Select(i => i.Id)
            .ToList();

        try
        {
            var (payload, message) = await Core.CallDecodedAsync<WorkerCleanPayload>(
                "clean",
                new Dictionary<string, object?>
                {
                    ["artifacts"] = artifacts,
                    ["systemIds"] = sysIds,
                    ["cleanMode"] = Config.CleanMode
                },
                onProgress: data =>
                {
                    if (data.TryGetProperty("message", out var msgEl))
                    {
                        var msg = msgEl.GetString();
                        if (!string.IsNullOrEmpty(msg))
                        {
                            DispatcherQueue.TryEnqueue(() =>
                            {
                                if (IsCleaning)
                                {
                                    StatusMessage = msg;
                                    StatusSubtitleText.Text = msg;
                                }
                            });
                        }
                    }
                });

            IsCleaning = false;
            LastCleanupTrashed = payload.AnyTrashed;
            StatusMessage = message;
            RefreshUi();
            _ = ScanNowAsync();
        }
        catch (Exception ex)
        {
            IsCleaning = false;
            StatusMessage = $"Cleanup failed: {ex.Message}";
            RefreshUi();
        }
    }

    internal async Task<string?> PickFolderAsync()
    {
        var picker = new FolderPicker
        {
            SuggestedStartLocation = PickerLocationId.ComputerFolder
        };
        picker.FileTypeFilter.Add("*");
        var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
        WinRT.Interop.InitializeWithWindow.Initialize(picker, hwnd);
        var folder = await picker.PickSingleFolderAsync();
        return folder?.Path;
    }

    internal async Task AddWatchedFolderAsync(string path)
    {
        if (string.IsNullOrWhiteSpace(path)) return;
        if (!Config.WatchedFolders.Contains(path, StringComparer.OrdinalIgnoreCase))
        {
            Config.WatchedFolders.Add(path);
            await PersistConfigAsync();
            await ScanNowAsync();
        }
    }

    internal async Task CheckForUpdatesAsync(bool manual)
    {
        if (UpdatePhase is "checking" or "downloading" or "verifying" or "installing") return;
        if (manual && Config.Updates.SkippedVersion is not null)
        {
            Config.Updates.SkippedVersion = null;
        }
        UpdatePhase = "checking";
        UpdateErrorMessage = null;
        RefreshUi();
        UpdateUiChanged?.Invoke();

        try
        {
            var (payload, _) = await Core.CallDecodedAsync<CheckUpdatesPayload>(
                "check_updates",
                new Dictionary<string, object?> { ["manual"] = manual });
            if (payload.Status == "available" && payload.Release is not null)
            {
                AvailableRelease = payload.Release;
                CanSelfInstallUpdate = payload.CanSelfInstall == true;
                UpdatePhase = "available";
            }
            else
            {
                UpdateLatestVersion = payload.LatestVersion ?? AppVersion;
                UpdatePhase = "upToDate";
            }
        }
        catch (Exception ex)
        {
            if (manual)
            {
                UpdatePhase = "error";
                UpdateErrorMessage = ex.Message;
            }
            else
            {
                UpdatePhase = "idle";
            }
        }

        RefreshUi();
        UpdateUiChanged?.Invoke();
    }

    internal async Task StartUpdateInstallAsync()
    {
        if (AvailableRelease is null || !CanSelfInstallUpdate) return;
        UpdatePhase = "downloading";
        UpdateDownloadedBytes = 0;
        UpdateTotalBytes = AvailableRelease.Asset?.Size;
        UpdateErrorMessage = null;
        RefreshUi();
        UpdateUiChanged?.Invoke();

        try
        {
            var (payload, _) = await Core.CallDecodedAsync<InstallUpdatePayload>(
                "install_update",
                new Dictionary<string, object?> { ["release"] = AvailableRelease },
                onProgress: data =>
                {
                    var phase = data.TryGetProperty("phase", out var pEl) ? pEl.GetString() ?? "" : "";
                    ulong dl = data.TryGetProperty("downloadedBytes", out var dlEl) && dlEl.TryGetUInt64(out var dVal) ? dVal : 0;
                    ulong? tot = data.TryGetProperty("totalBytes", out var totEl) && totEl.TryGetUInt64(out var tVal) ? tVal : null;
                    DispatcherQueue.TryEnqueue(() =>
                    {
                        if (phase == "downloading")
                        {
                            UpdatePhase = "downloading";
                            UpdateDownloadedBytes = dl;
                            UpdateTotalBytes = tot;
                        }
                        else if (phase == "verifying")
                        {
                            UpdatePhase = "verifying";
                        }
                        else if (phase == "installing")
                        {
                            UpdatePhase = "installing";
                        }
                        RefreshUi();
                        UpdateUiChanged?.Invoke();
                    });
                });

            if (payload.Outcome == "restarting")
            {
                StatusMessage = "Installing update and restarting...";
                Close();
            }
            else if (payload.Outcome == "openedInstaller")
            {
                UpdatePhase = "openedInstaller";
                UpdateInstallerPath = payload.InstallerPath;
            }
            else if (payload.Outcome == "cancelled")
            {
                UpdatePhase = "available";
            }
        }
        catch (Exception ex)
        {
            UpdatePhase = "error";
            UpdateErrorMessage = ex.Message;
        }

        RefreshUi();
        UpdateUiChanged?.Invoke();
    }

    // MARK: - Event Handlers

    private void OnSearchToggleClicked(object sender, RoutedEventArgs e)
    {
        var expanded = SearchToggleButton.IsChecked == true;
        SearchBox.Visibility = expanded ? Visibility.Visible : Visibility.Collapsed;
        if (expanded)
        {
            SearchBox.Focus(FocusState.Programmatic);
        }
        else
        {
            SearchBox.Text = "";
            SearchQuery = "";
            RefreshUi();
        }
    }

    private void OnSearchTextChanged(object sender, TextChangedEventArgs e)
    {
        SearchQuery = SearchBox.Text;
        RefreshUi();
    }

    private void OnRescanClicked(object sender, RoutedEventArgs e) => _ = ScanNowAsync();

    private void OnCancelClicked(object sender, RoutedEventArgs e)
    {
        StatusMessage = "Cancelling...";
        RefreshUi();
        _ = Core.CallAsync("cancel", new Dictionary<string, object?> { ["target"] = "active" });
    }

    private async void OnSettingsClicked(object sender, RoutedEventArgs e)
    {
        await Dialogs.ShowSettingsAsync(this);
    }

    private async void OnToolbarUpdateClicked(object sender, RoutedEventArgs e)
    {
        await Dialogs.ShowUpdateAsync(this);
    }

    private void OnLowDiskDismissed(InfoBar sender, object args)
    {
        LowDiskBannerDismissed = true;
    }

    private void OnCleanModeToggleClicked(object sender, RoutedEventArgs e)
    {
        Config.CleanMode = Config.IsPermanentDelete ? "moveToTrash" : "deletePermanently";
        _ = PersistConfigAsync();
        RefreshUi();
    }

    private void OnOpenTrashClicked(object sender, RoutedEventArgs e)
    {
        _ = Core.CallAsync("open_trash");
    }

    private async void OnCleanSelectedClicked(object sender, RoutedEventArgs e)
    {
        await Dialogs.ShowConfirmCleanAsync(this);
    }

    // MARK: - UI Rendering

    internal void RefreshUi()
    {
        StatusSubtitleText.Text = StatusMessage;
        var busy = IsScanning || IsCleaning;
        BusyPanel.Visibility = busy ? Visibility.Visible : Visibility.Collapsed;
        BusyRing.IsActive = busy;
        RescanButton.Visibility = busy ? Visibility.Collapsed : Visibility.Visible;
        RescanButton.IsEnabled = Config.WatchedFolders.Count > 0;

        // Toolbar update button
        var showUpdateBtn = UpdatePhase switch
        {
            "available" => AvailableRelease is not null && Config.Updates.SkippedVersion != AvailableRelease.Version,
            "downloading" or "verifying" or "installing" or "openedInstaller" => true,
            _ => false
        };
        ToolbarUpdateButton.Visibility = showUpdateBtn ? Visibility.Visible : Visibility.Collapsed;
        if (showUpdateBtn)
        {
            ToolbarUpdateButton.Content = UpdatePhase switch
            {
                "available" => CanSelfInstallUpdate
                    ? $"Update v{AvailableRelease!.Version}"
                    : $"v{AvailableRelease!.Version} available",
                "verifying" => "Verifying...",
                "installing" => "Installing...",
                "openedInstaller" => "Installer ready",
                _ => "Updating..."
            };
        }

        // Low disk InfoBar
        if (IsDiskSpaceLow() && !LowDiskBannerDismissed && DiskSpace is not null)
        {
            var free = FormatHelpers.FormatBytes(DiskSpace.AvailableBytes);
            var thresh = Config.Notifications.LowDiskThresholdGb;
            var reclaimable = TotalReclaimableStaleBytes();
            LowDiskInfoBar.Message = reclaimable > 0
                ? $"{free} free (below {thresh} GB threshold). {FormatHelpers.FormatBytes(reclaimable)} stale ready to clean."
                : $"{free} free (below {thresh} GB threshold).";
            LowDiskInfoBar.IsOpen = true;
        }
        else
        {
            LowDiskInfoBar.IsOpen = false;
        }

        // Footer summary
        var selectedCount = SelectedArtifactCount() + SelectedSystemCount();
        var selectedBytes = SelectedBytes();
        SelectedSummaryText.Text = selectedCount > 0
            ? $"{FormatHelpers.FormatBytes(selectedBytes)} selected ({selectedCount} item{(selectedCount == 1 ? "" : "s")})"
            : $"{FormatHelpers.FormatBytes(0)} selected";
        CleanModeButton.Content = Config.CleanModeDisplayName;

        if (DiskSpace is not null)
        {
            DiskFreeText.Text = Config.IsPermanentDelete && selectedBytes > 0
                ? $"{FormatHelpers.FormatBytes(DiskSpace.AvailableBytes)} -> {FormatHelpers.FormatBytes(DiskSpace.AvailableBytes + selectedBytes)} free"
                : $"{FormatHelpers.FormatBytes(DiskSpace.AvailableBytes)} free";
            DiskFreeText.Visibility = Visibility.Visible;
        }
        else
        {
            DiskFreeText.Visibility = Visibility.Collapsed;
        }

        if (Config.Notifications.Enabled)
        {
            ScheduleHintText.Text = Config.Notifications.Schedule switch
            {
                "off" => "· Low-disk alerts active",
                "daily" => "· Daily check active",
                "weekly" => "· Weekly check active",
                _ => "· Custom cron active"
            };
            ScheduleHintText.Visibility = Visibility.Visible;
        }
        else
        {
            ScheduleHintText.Visibility = Visibility.Collapsed;
        }

        OpenTrashButton.Visibility = LastCleanupTrashed && !IsCleaning ? Visibility.Visible : Visibility.Collapsed;
        CleanSelectedButton.Content = IsCleaning ? "Cleaning..." : "Clean Selected";
        CleanSelectedButton.IsEnabled = HasSelection() && !busy;

        RebuildTree(busy);
    }

    private void RebuildTree(bool busy)
    {
        TreeContainer.Children.Clear();
        var filtered = FilteredRepos();
        var availSys = AvailableSystemItems();
        var filteredTotal = filtered.Aggregate(0UL, (acc, r) => acc + r.TotalSizeBytes);
        var sysTotal = SystemItems.Where(i => i.EstimatedSizeBytes.HasValue).Aggregate(0UL, (acc, i) => acc + i.EstimatedSizeBytes!.Value);

        var cardStack = new StackPanel();

        // Root Header
        var rootGrid = CreateRowGrid(14, 12);
        var rootLeft = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
        var rootChev = CreateChevronButton(IsRootExpanded, () => { IsRootExpanded = !IsRootExpanded; RefreshUi(); });
        var rootCb = CreateTriCheckBox(RootCheckboxState(filtered, availSys), filtered.Count == 0 && availSys.Count == 0, () =>
        {
            var shouldSelect = RootCheckboxState(filtered, availSys) != true;
            var ids = filtered.Select(r => r.Id).ToHashSet();
            foreach (var r in Repos.Where(r => ids.Contains(r.Id)))
            {
                foreach (var a in r.Artifacts) a.IsSelected = shouldSelect;
            }
            foreach (var item in SystemItems.Where(i => i.IsAvailable)) item.IsSelected = shouldSelect;
            RefreshUi();
        });
        rootLeft.Children.Add(rootChev);
        rootLeft.Children.Add(rootCb);
        rootLeft.Children.Add(new TextBlock
        {
            Text = "All Cleanup Targets",
            FontWeight = FontWeights.SemiBold,
            VerticalAlignment = VerticalAlignment.Center
        });
        Grid.SetColumn(rootLeft, 0);
        rootGrid.Children.Add(rootLeft);

        var rootTotal = new TextBlock
        {
            Text = FormatHelpers.FormatBytes(filteredTotal + sysTotal),
            FontWeight = FontWeights.SemiBold,
            VerticalAlignment = VerticalAlignment.Center
        };
        Grid.SetColumn(rootTotal, 1);
        rootGrid.Children.Add(rootTotal);
        cardStack.Children.Add(rootGrid);

        if (IsRootExpanded)
        {
            cardStack.Children.Add(CreateDivider(0));
            BuildRepositoriesSection(cardStack, filtered, filteredTotal, busy);
            cardStack.Children.Add(CreateDivider(28));
            BuildSystemSection(cardStack, availSys, sysTotal);
        }

        var card = new Border
        {
            CornerRadius = new CornerRadius(8),
            BorderThickness = new Thickness(1),
            BorderBrush = (Brush)Application.Current.Resources["CardStrokeColorDefaultBrush"],
            Background = (Brush)Application.Current.Resources["CardBackgroundFillColorDefaultBrush"],
            Child = cardStack
        };
        TreeContainer.Children.Add(card);
    }

    private void BuildRepositoriesSection(StackPanel parent, List<WorkerRepo> filtered, ulong totalBytes, bool busy)
    {
        var header = CreateRowGrid(28, 10);
        var left = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
        left.Children.Add(CreateChevronButton(IsReposExpanded, () => { IsReposExpanded = !IsReposExpanded; RefreshUi(); }));
        left.Children.Add(CreateTriCheckBox(ReposCheckboxState(filtered), filtered.Count == 0, () =>
        {
            var shouldSelect = ReposCheckboxState(filtered) != true;
            var ids = filtered.Select(r => r.Id).ToHashSet();
            foreach (var r in Repos.Where(r => ids.Contains(r.Id)))
            {
                foreach (var a in r.Artifacts) a.IsSelected = shouldSelect;
            }
            RefreshUi();
        }));
        left.Children.Add(new TextBlock
        {
            Text = $"Repositories ({filtered.Count})",
            FontWeight = FontWeights.SemiBold,
            VerticalAlignment = VerticalAlignment.Center
        });
        Grid.SetColumn(left, 0);
        header.Children.Add(left);

        var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, VerticalAlignment = VerticalAlignment.Center };
        var staleBtn = new ToggleButton
        {
            Content = Config.ShowStaleOnly ? "Stale" : "All",
            IsChecked = Config.ShowStaleOnly
        };
        staleBtn.Click += (_, _) =>
        {
            Config.ShowStaleOnly = staleBtn.IsChecked == true;
            _ = PersistConfigAsync();
            RefreshUi();
        };
        right.Children.Add(staleBtn);

        var sortBtn = new Button { Content = SortOrder.Label() };
        sortBtn.Click += (_, _) =>
        {
            SortOrder = SortOrder.Next();
            RefreshUi();
        };
        right.Children.Add(sortBtn);

        var allExpanded = filtered.Count > 0 && filtered.All(r => ExpandedRepoIds.Contains(r.Id));
        var expandBtn = new Button
        {
            Content = allExpanded ? "Collapse" : "Expand",
            IsEnabled = filtered.Count > 0
        };
        expandBtn.Click += (_, _) =>
        {
            if (allExpanded)
            {
                foreach (var r in filtered) ExpandedRepoIds.Remove(r.Id);
            }
            else
            {
                foreach (var r in filtered) ExpandedRepoIds.Add(r.Id);
            }
            RefreshUi();
        };
        right.Children.Add(expandBtn);

        right.Children.Add(new TextBlock
        {
            Text = FormatHelpers.FormatBytes(totalBytes),
            VerticalAlignment = VerticalAlignment.Center,
            Margin = new Thickness(6, 0, 0, 0)
        });
        Grid.SetColumn(right, 1);
        header.Children.Add(right);
        parent.Children.Add(header);

        if (!IsReposExpanded) return;

        if (filtered.Count == 0)
        {
            parent.Children.Add(BuildEmptyReposView());
            return;
        }

        for (var idx = 0; idx < filtered.Count; idx++)
        {
            var repo = filtered[idx];
            BuildRepoRow(parent, repo, busy);
            if (idx < filtered.Count - 1)
            {
                parent.Children.Add(CreateDivider(44));
            }
        }
    }

    private void BuildRepoRow(StackPanel parent, WorkerRepo repo, bool busy)
    {
        var isExpanded = ExpandedRepoIds.Contains(repo.Id);
        var grid = CreateRowGrid(44, 9);

        var left = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
        left.Children.Add(CreateChevronButton(isExpanded, () =>
        {
            if (!ExpandedRepoIds.Remove(repo.Id)) ExpandedRepoIds.Add(repo.Id);
            RefreshUi();
        }));
        left.Children.Add(CreateTriCheckBox(RepoCheckboxState(repo), false, () =>
        {
            var allSel = repo.Artifacts.All(a => a.IsSelected);
            foreach (var a in repo.Artifacts) a.IsSelected = !allSel;
            RefreshUi();
        }));

        var info = new StackPanel { Spacing = 2 };
        var titleLine = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        titleLine.Children.Add(new TextBlock
        {
            Text = repo.DisplayName,
            FontWeight = FontWeights.Medium,
            VerticalAlignment = VerticalAlignment.Center
        });
        if (repo.IsPinned)
        {
            titleLine.Children.Add(CreateBadge("Pinned"));
        }
        if (!isExpanded)
        {
            foreach (var kind in repo.Artifacts.Select(a => a.KindDisplayName).Distinct())
            {
                titleLine.Children.Add(CreateBadge(kind));
            }
        }
        info.Children.Add(titleLine);
        info.Children.Add(new TextBlock
        {
            Text = FormatHelpers.AbbreviateHome(repo.ParentPath, HomeDir),
            FontSize = 12,
            Foreground = (Brush)Application.Current.Resources["TextFillColorSecondaryBrush"]
        });
        left.Children.Add(info);
        Grid.SetColumn(left, 0);
        grid.Children.Add(left);

        var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
        right.Children.Add(CreateBadge($"{repo.DaysSinceActivity}d ago"));
        var sizeText = repo.SelectedSizeBytes > 0 && repo.SelectedSizeBytes < repo.TotalSizeBytes
            ? $"{FormatHelpers.FormatBytes(repo.SelectedSizeBytes)} / {FormatHelpers.FormatBytes(repo.TotalSizeBytes)}"
            : FormatHelpers.FormatBytes(repo.TotalSizeBytes);
        right.Children.Add(new TextBlock
        {
            Text = sizeText,
            MinWidth = 72,
            TextAlignment = TextAlignment.Right,
            VerticalAlignment = VerticalAlignment.Center
        });

        var excludeBtn = new Button
        {
            Content = new FontIcon { Glyph = "\uED1A", FontSize = 13 },
            IsEnabled = !busy
        };
        ToolTipService.SetToolTip(excludeBtn, "Never clean (add .noclean file)");
        excludeBtn.Click += async (_, _) => await Dialogs.ShowExcludeConfirmAsync(this, repo);
        right.Children.Add(excludeBtn);

        var pinBtn = new ToggleButton
        {
            Content = new FontIcon { Glyph = "\uE718", FontSize = 13 },
            IsChecked = repo.IsPinned
        };
        ToolTipService.SetToolTip(pinBtn, repo.IsPinned ? "Unpin repo" : "Pin repo (never auto-select)");
        pinBtn.Click += (_, _) =>
        {
            repo.IsPinned = pinBtn.IsChecked == true;
            if (repo.IsPinned)
            {
                if (!Config.PinnedRepoPaths.Contains(repo.Id)) Config.PinnedRepoPaths.Add(repo.Id);
                foreach (var a in repo.Artifacts) a.IsSelected = false;
            }
            else
            {
                Config.PinnedRepoPaths.Remove(repo.Id);
            }
            _ = PersistConfigAsync();
            RefreshUi();
        };
        right.Children.Add(pinBtn);

        Grid.SetColumn(right, 1);
        grid.Children.Add(right);
        parent.Children.Add(grid);

        if (isExpanded)
        {
            foreach (var art in repo.Artifacts)
            {
                var leaf = CreateRowGrid(84, 6);
                var leafLeft = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
                var cb = CreateTriCheckBox(art.IsSelected, false, () =>
                {
                    art.IsSelected = !art.IsSelected;
                    RefreshUi();
                });
                leafLeft.Children.Add(cb);
                leafLeft.Children.Add(new TextBlock
                {
                    Text = art.RelativePath,
                    FontFamily = new FontFamily("Cascadia Mono, Consolas"),
                    VerticalAlignment = VerticalAlignment.Center
                });
                leafLeft.Children.Add(CreateBadge(art.KindDisplayName));
                if (!art.IsStale)
                {
                    leafLeft.Children.Add(CreateBadge("Recent"));
                }
                Grid.SetColumn(leafLeft, 0);
                leaf.Children.Add(leafLeft);

                var leafRight = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
                leafRight.Children.Add(new TextBlock
                {
                    Text = FormatHelpers.FormatBytes(art.SizeBytes),
                    Foreground = (Brush)Application.Current.Resources["TextFillColorSecondaryBrush"],
                    VerticalAlignment = VerticalAlignment.Center
                });
                var revealBtn = new Button
                {
                    Content = new FontIcon { Glyph = "\uE8A7", FontSize = 12 }
                };
                ToolTipService.SetToolTip(revealBtn, "Reveal in Explorer");
                revealBtn.Click += (_, _) =>
                {
                    _ = Core.CallAsync("reveal_path", new Dictionary<string, object?> { ["path"] = art.Path });
                };
                leafRight.Children.Add(revealBtn);
                Grid.SetColumn(leafRight, 1);
                leaf.Children.Add(leafRight);
                parent.Children.Add(leaf);
            }
        }
    }

    private UIElement BuildEmptyReposView()
    {
        var stack = new StackPanel
        {
            HorizontalAlignment = HorizontalAlignment.Center,
            Spacing = 8,
            Padding = new Thickness(20, 24, 20, 24)
        };

        string headline;
        string hint;
        if (IsScanning)
        {
            headline = "Scanning...";
            hint = "Inspecting repositories and caches...";
        }
        else if (Config.WatchedFolders.Count == 0)
        {
            headline = "Choose folders to scan";
            hint = "Pick a parent folder containing your repositories to start.";
        }
        else if (!string.IsNullOrWhiteSpace(SearchQuery))
        {
            headline = "No repositories match your filter";
            hint = "Try clearing the search query.";
        }
        else if (Config.ShowStaleOnly && Repos.Count > 0)
        {
            headline = "All repositories are active";
            hint = "Switch to All to inspect recently active repositories.";
        }
        else
        {
            headline = "No matching build artifacts found";
            hint = "Try adding another watched folder or rescanning.";
        }

        stack.Children.Add(new TextBlock
        {
            Text = headline,
            FontWeight = FontWeights.SemiBold,
            HorizontalAlignment = HorizontalAlignment.Center
        });
        stack.Children.Add(new TextBlock
        {
            Text = hint,
            Foreground = (Brush)Application.Current.Resources["TextFillColorSecondaryBrush"],
            HorizontalAlignment = HorizontalAlignment.Center
        });

        if (!IsScanning)
        {
            var actions = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                Spacing = 8,
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0, 6, 0, 0)
            };

            if (Config.WatchedFolders.Count == 0)
            {
                var addBtn = new Button
                {
                    Content = "Add Folder...",
                    Style = (Style)Application.Current.Resources["AccentButtonStyle"]
                };
                addBtn.Click += async (_, _) =>
                {
                    var picked = await PickFolderAsync();
                    if (picked is not null) await AddWatchedFolderAsync(picked);
                };
                actions.Children.Add(addBtn);

                foreach (var folder in SuggestedFolders.Take(3))
                {
                    var sugBtn = new Button { Content = $"+ {FormatHelpers.AbbreviateHome(folder, HomeDir)}" };
                    sugBtn.Click += async (_, _) => await AddWatchedFolderAsync(folder);
                    actions.Children.Add(sugBtn);
                }
                stack.Children.Add(actions);
            }
            else if (!string.IsNullOrWhiteSpace(SearchQuery))
            {
                var clearBtn = new Button { Content = "Clear filter" };
                clearBtn.Click += (_, _) =>
                {
                    SearchBox.Text = "";
                    SearchQuery = "";
                    RefreshUi();
                };
                actions.Children.Add(clearBtn);
                stack.Children.Add(actions);
            }
            else if (Config.ShowStaleOnly && Repos.Count > 0)
            {
                var allBtn = new Button { Content = $"Show all repositories ({Repos.Count})" };
                allBtn.Click += (_, _) =>
                {
                    Config.ShowStaleOnly = false;
                    _ = PersistConfigAsync();
                    RefreshUi();
                };
                actions.Children.Add(allBtn);
                stack.Children.Add(actions);
            }
        }

        return stack;
    }

    private void BuildSystemSection(StackPanel parent, List<WorkerSystemItem> availSys, ulong sysTotal)
    {
        var header = CreateRowGrid(28, 10);
        var left = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
        left.Children.Add(CreateChevronButton(IsSystemExpanded, () => { IsSystemExpanded = !IsSystemExpanded; RefreshUi(); }));
        left.Children.Add(CreateTriCheckBox(SystemCheckboxState(availSys), availSys.Count == 0, () =>
        {
            var shouldSelect = SystemCheckboxState(availSys) != true;
            foreach (var item in SystemItems.Where(i => i.IsAvailable)) item.IsSelected = shouldSelect;
            RefreshUi();
        }));
        left.Children.Add(new TextBlock
        {
            Text = $"System & Package Managers ({availSys.Count})",
            FontWeight = FontWeights.SemiBold,
            VerticalAlignment = VerticalAlignment.Center
        });
        Grid.SetColumn(left, 0);
        header.Children.Add(left);

        if (sysTotal > 0)
        {
            var tot = new TextBlock
            {
                Text = FormatHelpers.FormatBytes(sysTotal),
                VerticalAlignment = VerticalAlignment.Center
            };
            Grid.SetColumn(tot, 1);
            header.Children.Add(tot);
        }
        parent.Children.Add(header);

        if (!IsSystemExpanded) return;

        if (availSys.Count == 0)
        {
            parent.Children.Add(new TextBlock
            {
                Text = IsScanning
                    ? "Checking package manager caches..."
                    : "No package manager caches or cleanup tools detected.",
                Margin = new Thickness(64, 10, 14, 14),
                Foreground = (Brush)Application.Current.Resources["TextFillColorSecondaryBrush"]
            });
            return;
        }

        for (var idx = 0; idx < availSys.Count; idx++)
        {
            var item = availSys[idx];
            var row = CreateRowGrid(64, 9);

            var rowLeft = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
            rowLeft.Children.Add(CreateTriCheckBox(item.IsSelected, !item.IsAvailable, () =>
            {
                item.IsSelected = !item.IsSelected;
                RefreshUi();
            }));

            var details = new StackPanel { Spacing = 2 };
            var titleRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            titleRow.Children.Add(new TextBlock { Text = item.Title, FontWeight = FontWeights.Medium });
            if (item.IsCliTask) titleRow.Children.Add(CreateBadge("CLI"));
            details.Children.Add(titleRow);
            if (!string.IsNullOrEmpty(item.Subtitle) && !item.CommandDescription.Contains(item.Subtitle))
            {
                details.Children.Add(new TextBlock
                {
                    Text = item.Subtitle,
                    FontSize = 12,
                    Foreground = (Brush)Application.Current.Resources["TextFillColorSecondaryBrush"]
                });
            }
            details.Children.Add(new TextBlock
            {
                Text = item.CommandDescription,
                FontSize = 11,
                FontFamily = new FontFamily("Cascadia Mono, Consolas"),
                Foreground = (Brush)Application.Current.Resources["TextFillColorSecondaryBrush"]
            });
            rowLeft.Children.Add(details);
            Grid.SetColumn(rowLeft, 0);
            row.Children.Add(rowLeft);

            var sizeLbl = new TextBlock
            {
                Text = item.EstimatedSizeBytes.HasValue
                    ? FormatHelpers.FormatBytes(item.EstimatedSizeBytes.Value)
                    : "CLI task",
                VerticalAlignment = VerticalAlignment.Center
            };
            Grid.SetColumn(sizeLbl, 1);
            row.Children.Add(sizeLbl);
            parent.Children.Add(row);

            if (idx < availSys.Count - 1)
            {
                parent.Children.Add(CreateDivider(64));
            }
        }
    }

    private static Grid CreateRowGrid(double leftPadding, double verticalPadding)
    {
        var g = new Grid
        {
            Padding = new Thickness(leftPadding, verticalPadding, 14, verticalPadding),
            ColumnSpacing = 10
        };
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        return g;
    }

    private static Border CreateDivider(double leftMargin) => new()
    {
        Height = 1,
        Margin = new Thickness(leftMargin, 0, 0, 0),
        Background = (Brush)Application.Current.Resources["DividerStrokeColorDefaultBrush"]
    };

    private static Button CreateChevronButton(bool expanded, Action onClick)
    {
        var btn = new Button
        {
            Content = new FontIcon { Glyph = expanded ? "\uE70D" : "\uE76C", FontSize = 11 },
            Padding = new Thickness(4),
            Background = new SolidColorBrush(Colors.Transparent),
            BorderThickness = new Thickness(0)
        };
        btn.Click += (_, _) => onClick();
        return btn;
    }

    private static CheckBox CreateTriCheckBox(bool? state, bool disabled, Action onClick)
    {
        var cb = new CheckBox
        {
            IsThreeState = true,
            IsChecked = state,
            IsEnabled = !disabled,
            MinWidth = 0,
            Padding = new Thickness(0)
        };
        cb.Click += (_, _) => onClick();
        return cb;
    }

    private static Border CreateBadge(string text) => new()
    {
        CornerRadius = new CornerRadius(4),
        Padding = new Thickness(6, 2, 6, 2),
        Background = (Brush)Application.Current.Resources["SubtleFillColorSecondaryBrush"],
        Child = new TextBlock { Text = text, FontSize = 11 }
    };
}
