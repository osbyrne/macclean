using System.Diagnostics;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace MacClean;

internal static class Dialogs
{
    public static async Task ShowConfirmCleanAsync(MainWindow win)
    {
        var artifacts = win.FilteredRepos().SelectMany(r => r.Artifacts.Where(a => a.IsSelected)).ToList();
        var sysItems = win.SystemItems.Where(i => i.IsAvailable && i.IsSelected).ToList();

        var body = new StackPanel { Spacing = 10, MinWidth = 440 };
        body.Children.Add(new TextBlock
        {
            Text = $"Estimated size: {FormatHelpers.FormatBytes(win.SelectedBytes())}. Mode: {win.Config.CleanModeDisplayName}.",
            TextWrapping = TextWrapping.Wrap
        });

        var list = new StackPanel { Spacing = 4 };
        foreach (var art in artifacts.Take(12))
        {
            list.Children.Add(new TextBlock
            {
                Text = $"{FormatHelpers.AbbreviateHome(art.Path, win.HomeDir)}  ({FormatHelpers.FormatBytes(art.SizeBytes)})",
                FontFamily = new FontFamily("Cascadia Mono, Consolas"),
                FontSize = 12,
                TextTrimming = TextTrimming.CharacterEllipsis
            });
        }
        if (artifacts.Count > 12)
        {
            list.Children.Add(new TextBlock
            {
                Text = $"... and {artifacts.Count - 12} more folder(s)",
                FontSize = 12
            });
        }
        foreach (var item in sysItems)
        {
            list.Children.Add(new TextBlock
            {
                Text = item.IsCliTask
                    ? $"[CLI] {item.CommandDescription}"
                    : $"{item.Title}  ({(item.EstimatedSizeBytes.HasValue ? FormatHelpers.FormatBytes(item.EstimatedSizeBytes.Value) : "CLI")})",
                FontSize = 12
            });
        }

        body.Children.Add(new Border
        {
            Padding = new Thickness(10),
            CornerRadius = new CornerRadius(6),
            BorderThickness = new Thickness(1),
            BorderBrush = (Brush)Application.Current.Resources["CardStrokeColorDefaultBrush"],
            Child = new ScrollViewer { MaxHeight = 200, Content = list }
        });

        body.Children.Add(new TextBlock
        {
            Text = win.Config.IsPermanentDelete
                ? "Permanent deletion cannot be undone."
                : "Folders and directory caches move to Recycle Bin (empty Recycle Bin to reclaim disk space). CLI tasks run immediately.",
            TextWrapping = TextWrapping.Wrap,
            Foreground = (Brush)Application.Current.Resources["TextFillColorSecondaryBrush"]
        });

        var dialog = new ContentDialog
        {
            XamlRoot = win.Content.XamlRoot,
            Title = $"Clean {artifacts.Count} folder(s) and {sysItems.Count} system task(s)?",
            Content = body,
            PrimaryButtonText = win.Config.CleanModeDisplayName,
            CloseButtonText = "Cancel",
            DefaultButton = ContentDialogButton.Close
        };

        var result = await dialog.ShowAsync();
        if (result == ContentDialogResult.Primary)
        {
            await win.CleanSelectedAsync();
        }
    }

    public static async Task ShowExcludeConfirmAsync(MainWindow win, WorkerRepo repo)
    {
        var dialog = new ContentDialog
        {
            XamlRoot = win.Content.XamlRoot,
            Title = "Never clean this repo?",
            Content = new TextBlock
            {
                Text = $"MacClean will add an empty .noclean file to {repo.RootPath}. Git may show it as untracked. MacClean will skip this repo until you remove the file and scan again.",
                TextWrapping = TextWrapping.Wrap
            },
            PrimaryButtonText = "Add .noclean",
            CloseButtonText = "Cancel",
            DefaultButton = ContentDialogButton.Close
        };

        if (await dialog.ShowAsync() != ContentDialogResult.Primary) return;

        try
        {
            await win.Core.CallAsync("exclude_repo", new Dictionary<string, object?> { ["rootPath"] = repo.RootPath });
            win.Repos.RemoveAll(r => r.Id == repo.Id);
            win.ExpandedRepoIds.Remove(repo.Id);
            win.StatusMessage = $"Excluded {repo.DisplayName} from cleanup";
            win.RefreshUi();
        }
        catch (Exception ex)
        {
            var errDialog = new ContentDialog
            {
                XamlRoot = win.Content.XamlRoot,
                Title = "Couldn't add .noclean",
                Content = new TextBlock { Text = ex.Message, TextWrapping = TextWrapping.Wrap },
                CloseButtonText = "OK"
            };
            await errDialog.ShowAsync();
        }
    }

    public static async Task ShowSettingsAsync(MainWindow win)
    {
        var root = new StackPanel { Spacing = 16, MinWidth = 480 };

        // 1. Watched folders
        root.Children.Add(SectionHeading("Watched Folders"));
        var foldersPanel = new StackPanel { Spacing = 6 };
        void RebuildFolders()
        {
            foldersPanel.Children.Clear();
            if (win.Config.WatchedFolders.Count == 0)
            {
                foldersPanel.Children.Add(new TextBlock
                {
                    Text = "No folders selected",
                    Foreground = (Brush)Application.Current.Resources["TextFillColorSecondaryBrush"]
                });
            }
            else
            {
                foreach (var folder in win.Config.WatchedFolders.ToList())
                {
                    var row = new Grid { ColumnSpacing = 8 };
                    row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                    row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                    var lbl = new TextBlock
                    {
                        Text = FormatHelpers.AbbreviateHome(folder, win.HomeDir),
                        FontFamily = new FontFamily("Cascadia Mono, Consolas"),
                        VerticalAlignment = VerticalAlignment.Center
                    };
                    var rmBtn = new Button { Content = "Remove" };
                    rmBtn.Click += async (_, _) =>
                    {
                        win.Config.WatchedFolders.Remove(folder);
                        RebuildFolders();
                        await win.PersistConfigAsync();
                        _ = win.ScanNowAsync();
                    };
                    Grid.SetColumn(lbl, 0);
                    Grid.SetColumn(rmBtn, 1);
                    row.Children.Add(lbl);
                    row.Children.Add(rmBtn);
                    foldersPanel.Children.Add(row);
                }
            }
        }
        RebuildFolders();
        root.Children.Add(foldersPanel);

        var addFolderBtn = new Button { Content = "Add Folder..." };
        addFolderBtn.Click += async (_, _) =>
        {
            var picked = await win.PickFolderAsync();
            if (picked is not null)
            {
                await win.AddWatchedFolderAsync(picked);
                RebuildFolders();
            }
        };
        root.Children.Add(addFolderBtn);

        // 2. Age thresholds
        root.Children.Add(SectionHeading("Age Thresholds (Days)"));
        root.Children.Add(ThresholdRow("JS / Bun", win.Config.Thresholds.JsDays, v => { win.Config.Thresholds.JsDays = v; win.RecomputeStaleness(); _ = win.PersistConfigAsync(); win.RefreshUi(); }));
        root.Children.Add(ThresholdRow("Rust", win.Config.Thresholds.RustDays, v => { win.Config.Thresholds.RustDays = v; win.RecomputeStaleness(); _ = win.PersistConfigAsync(); win.RefreshUi(); }));
        root.Children.Add(ThresholdRow("Android", win.Config.Thresholds.AndroidDays, v => { win.Config.Thresholds.AndroidDays = v; win.RecomputeStaleness(); _ = win.PersistConfigAsync(); win.RefreshUi(); }));
        root.Children.Add(ThresholdRow("Swift", win.Config.Thresholds.SwiftDays, v => { win.Config.Thresholds.SwiftDays = v; win.RecomputeStaleness(); _ = win.PersistConfigAsync(); win.RefreshUi(); }));
        root.Children.Add(ThresholdRow("Python", win.Config.Thresholds.PythonDays, v => { win.Config.Thresholds.PythonDays = v; win.RecomputeStaleness(); _ = win.PersistConfigAsync(); win.RefreshUi(); }));
        root.Children.Add(ThresholdRow("Nix GC", win.Config.Thresholds.NixGcDays, v => { win.Config.Thresholds.NixGcDays = v; win.RecomputeStaleness(); _ = win.PersistConfigAsync(); win.RefreshUi(); }));

        // 3. Cleanup
        root.Children.Add(SectionHeading("Cleanup"));
        var modeCombo = new ComboBox { Header = "Cleanup mode", HorizontalAlignment = HorizontalAlignment.Stretch };
        modeCombo.Items.Add("Move to Recycle Bin");
        modeCombo.Items.Add("Delete Permanently");
        modeCombo.SelectedIndex = win.Config.IsPermanentDelete ? 1 : 0;
        modeCombo.SelectionChanged += (_, _) =>
        {
            win.Config.CleanMode = modeCombo.SelectedIndex == 1 ? "deletePermanently" : "moveToTrash";
            _ = win.PersistConfigAsync();
            win.RefreshUi();
        };
        root.Children.Add(modeCombo);

        var staleToggle = new ToggleSwitch
        {
            Header = "Stale repos only",
            IsOn = win.Config.ShowStaleOnly
        };
        staleToggle.Toggled += (_, _) =>
        {
            win.Config.ShowStaleOnly = staleToggle.IsOn;
            _ = win.PersistConfigAsync();
            win.RefreshUi();
        };
        root.Children.Add(staleToggle);

        var autoCargoInterval = new NumberBox
        {
            Header = "Cargo cleanup interval (days)",
            Minimum = 1,
            Maximum = 90,
            Value = win.Config.AutoClean.CargoIntervalDays,
            SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Inline,
            IsEnabled = win.Config.AutoClean.CargoEnabled
        };
        autoCargoInterval.ValueChanged += (sender, args) =>
        {
            if (!double.IsNaN(args.NewValue))
            {
                win.Config.AutoClean.CargoIntervalDays = Math.Clamp((int)args.NewValue, 1, 90);
                _ = win.PersistConfigAsync();
            }
        };

        var autoCargoToggle = new ToggleSwitch
        {
            Header = "Automatically clean Cargo builds (moves stale target/ dirs to Recycle Bin)",
            IsOn = win.Config.AutoClean.CargoEnabled
        };
        autoCargoToggle.Toggled += (_, _) =>
        {
            win.Config.AutoClean.CargoEnabled = autoCargoToggle.IsOn;
            autoCargoInterval.IsEnabled = autoCargoToggle.IsOn;
            _ = win.PersistConfigAsync(syncScheduler: true);
            win.RefreshUi();
        };
        root.Children.Add(autoCargoToggle);
        root.Children.Add(autoCargoInterval);

        // 4. Proactive Alerts
        root.Children.Add(SectionHeading($"Proactive Alerts ({win.SchedulerBackend})"));

        var lowDiskBox = new NumberBox
        {
            Header = "Low disk space alert (GB)",
            Minimum = 5,
            Maximum = 500,
            SmallChange = 5,
            Value = win.Config.Notifications.LowDiskThresholdGb,
            SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Inline,
            IsEnabled = win.Config.Notifications.Enabled
        };
        lowDiskBox.ValueChanged += (sender, args) =>
        {
            if (!double.IsNaN(args.NewValue))
            {
                win.Config.Notifications.LowDiskThresholdGb = Math.Clamp((int)args.NewValue, 5, 500);
                win.LowDiskBannerDismissed = false;
                _ = win.PersistConfigAsync();
                win.RefreshUi();
            }
        };

        var cronBox = new TextBox
        {
            Header = "Custom cron (min hour day month weekday)",
            Text = win.Config.Notifications.CustomCron,
            Visibility = win.Config.Notifications.Schedule == "custom" ? Visibility.Visible : Visibility.Collapsed,
            IsEnabled = win.Config.Notifications.Enabled
        };
        cronBox.TextChanged += async (_, _) =>
        {
            var expr = cronBox.Text.Trim();
            try
            {
                var (val, _) = await win.Core.CallDecodedAsync<ValidateCronPayload>(
                    "validate_cron",
                    new Dictionary<string, object?> { ["expr"] = expr });
                if (val.Valid)
                {
                    win.Config.Notifications.CustomCron = expr;
                    await win.PersistConfigAsync();
                }
            }
            catch
            {
            }
        };

        var schedCombo = new ComboBox
        {
            Header = "Periodic reminder",
            HorizontalAlignment = HorizontalAlignment.Stretch,
            IsEnabled = win.Config.Notifications.Enabled
        };
        schedCombo.Items.Add("Off");
        schedCombo.Items.Add("Daily");
        schedCombo.Items.Add("Weekly");
        schedCombo.Items.Add("Custom");
        schedCombo.SelectedIndex = win.Config.Notifications.Schedule switch
        {
            "off" => 0,
            "daily" => 1,
            "weekly" => 2,
            _ => 3
        };
        schedCombo.SelectionChanged += (_, _) =>
        {
            win.Config.Notifications.Schedule = schedCombo.SelectedIndex switch
            {
                0 => "off",
                1 => "daily",
                2 => "weekly",
                _ => "custom"
            };
            cronBox.Visibility = win.Config.Notifications.Schedule == "custom" ? Visibility.Visible : Visibility.Collapsed;
            _ = win.PersistConfigAsync();
            win.RefreshUi();
        };

        var minCombo = new ComboBox
        {
            Header = "Ignore small cleanups",
            HorizontalAlignment = HorizontalAlignment.Stretch,
            IsEnabled = win.Config.Notifications.Enabled
        };
        minCombo.Items.Add("Any");
        minCombo.Items.Add("1 GB");
        minCombo.Items.Add("5 GB");
        minCombo.SelectedIndex = win.Config.Notifications.MinReclaimableGb switch
        {
            0 => 0,
            1 => 1,
            _ => 2
        };
        minCombo.SelectionChanged += (_, _) =>
        {
            win.Config.Notifications.MinReclaimableGb = minCombo.SelectedIndex switch
            {
                0 => 0,
                1 => 1,
                _ => 5
            };
            _ = win.PersistConfigAsync();
        };

        var notifToggle = new ToggleSwitch
        {
            Header = "Enable background checks",
            IsOn = win.Config.Notifications.Enabled
        };
        notifToggle.Toggled += (_, _) =>
        {
            win.Config.Notifications.Enabled = notifToggle.IsOn;
            win.LowDiskBannerDismissed = false;
            lowDiskBox.IsEnabled = notifToggle.IsOn;
            schedCombo.IsEnabled = notifToggle.IsOn;
            cronBox.IsEnabled = notifToggle.IsOn;
            minCombo.IsEnabled = notifToggle.IsOn;
            _ = win.PersistConfigAsync(syncScheduler: true);
            win.RefreshUi();
        };
        root.Children.Add(notifToggle);
        root.Children.Add(lowDiskBox);
        root.Children.Add(schedCombo);
        root.Children.Add(cronBox);
        root.Children.Add(minCombo);

        var feedbackText = new TextBlock { FontSize = 12 };
        var testNotifBtn = new Button { Content = "Send test notification" };
        testNotifBtn.Click += async (_, _) =>
        {
            var parameters = new Dictionary<string, object?>
            {
                ["reclaimableBytes"] = win.TotalReclaimableStaleBytes()
            };
            if (win.DiskSpace is not null) parameters["availableBytes"] = win.DiskSpace.AvailableBytes;
            try
            {
                var resp = await win.Core.CallAsync("send_test_notification", parameters);
                feedbackText.Text = resp.Message;
            }
            catch (Exception ex)
            {
                feedbackText.Text = ex.Message;
            }
        };
        var testRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
        testRow.Children.Add(testNotifBtn);
        testRow.Children.Add(feedbackText);
        root.Children.Add(testRow);

        // 5. Updates
        root.Children.Add(SectionHeading($"Updates (v{win.AppVersion} · {win.InstallChannelDisplayName})"));
        var autoUpdateToggle = new ToggleSwitch
        {
            Header = "Check for updates automatically",
            IsOn = win.Config.Updates.AutoCheck
        };
        autoUpdateToggle.Toggled += (_, _) =>
        {
            win.Config.Updates.AutoCheck = autoUpdateToggle.IsOn;
            _ = win.PersistConfigAsync();
        };
        root.Children.Add(autoUpdateToggle);

        var updateStatusLbl = new TextBlock
        {
            Text = win.UpdatePhase switch
            {
                "checking" => "Checking GitHub Releases...",
                "upToDate" => $"Up to date (v{win.UpdateLatestVersion ?? win.AppVersion})",
                "available" => $"MacClean v{win.AvailableRelease?.Version} is available",
                "error" => $"Update check failed: {win.UpdateErrorMessage}",
                _ => $"Current version: v{win.AppVersion}"
            },
            VerticalAlignment = VerticalAlignment.Center
        };
        var checkNowBtn = new Button { Content = "Check now" };
        checkNowBtn.Click += async (_, _) =>
        {
            checkNowBtn.IsEnabled = false;
            await win.CheckForUpdatesAsync(manual: true);
            updateStatusLbl.Text = win.UpdatePhase switch
            {
                "upToDate" => $"Up to date (v{win.UpdateLatestVersion ?? win.AppVersion})",
                "available" => $"MacClean v{win.AvailableRelease?.Version} is available",
                "error" => $"Update check failed: {win.UpdateErrorMessage}",
                _ => $"Current version: v{win.AppVersion}"
            };
            checkNowBtn.IsEnabled = true;
        };
        var updRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
        updRow.Children.Add(checkNowBtn);
        updRow.Children.Add(updateStatusLbl);
        root.Children.Add(updRow);

        var dialog = new ContentDialog
        {
            XamlRoot = win.Content.XamlRoot,
            Title = "Settings",
            Content = new ScrollViewer { MaxHeight = 520, Content = root },
            CloseButtonText = "Done"
        };
        await dialog.ShowAsync();
    }

    public static async Task ShowUpdateAsync(MainWindow win)
    {
        var rel = win.AvailableRelease;
        var releaseUrl = rel?.HtmlUrl ?? "https://github.com/osbyrne/macclean/releases/latest";

        var body = new StackPanel { Spacing = 12, MinWidth = 440 };
        if (rel is not null)
        {
            body.Children.Add(new TextBlock
            {
                Text = $"v{win.AppVersion} -> v{rel.Version} ({win.InstallChannelDisplayName})",
                FontWeight = FontWeights.SemiBold
            });

            body.Children.Add(new Border
            {
                Padding = new Thickness(10),
                CornerRadius = new CornerRadius(6),
                BorderThickness = new Thickness(1),
                BorderBrush = (Brush)Application.Current.Resources["CardStrokeColorDefaultBrush"],
                Child = new ScrollViewer
                {
                    MaxHeight = 160,
                    Content = new TextBlock { Text = rel.Body, TextWrapping = TextWrapping.Wrap }
                }
            });
        }

        var statusText = new TextBlock { TextWrapping = TextWrapping.Wrap };
        var progressBar = new ProgressBar { Visibility = Visibility.Collapsed };
        body.Children.Add(statusText);
        body.Children.Add(progressBar);

        void SyncUpdateControls()
        {
            switch (win.UpdatePhase)
            {
                case "downloading":
                    statusText.Text = win.UpdateTotalBytes is > 0
                        ? $"Downloading ({FormatHelpers.FormatBytes(win.UpdateDownloadedBytes)} / {FormatHelpers.FormatBytes(win.UpdateTotalBytes.Value)})"
                        : $"Downloading ({FormatHelpers.FormatBytes(win.UpdateDownloadedBytes)})";
                    progressBar.Visibility = Visibility.Visible;
                    progressBar.IsIndeterminate = !(win.UpdateTotalBytes is > 0);
                    if (win.UpdateTotalBytes is > 0)
                    {
                        progressBar.Maximum = win.UpdateTotalBytes.Value;
                        progressBar.Value = win.UpdateDownloadedBytes;
                    }
                    break;
                case "verifying":
                    statusText.Text = "Verifying SHA-256 checksum...";
                    progressBar.Visibility = Visibility.Visible;
                    progressBar.IsIndeterminate = true;
                    break;
                case "installing":
                    statusText.Text = "Installing update and restarting MacClean...";
                    progressBar.Visibility = Visibility.Visible;
                    progressBar.IsIndeterminate = true;
                    break;
                case "openedInstaller":
                    statusText.Text = $"Verified installer opened ({win.UpdateInstallerPath}).";
                    progressBar.Visibility = Visibility.Collapsed;
                    break;
                case "error":
                    statusText.Text = $"Update failed: {win.UpdateErrorMessage}";
                    progressBar.Visibility = Visibility.Collapsed;
                    break;
                default:
                    statusText.Text = win.CanSelfInstallUpdate
                        ? "MacClean will download the installer, verify its SHA-256 checksum, and launch the upgrade."
                        : "Open GitHub Releases to download the latest installer.";
                    progressBar.Visibility = Visibility.Collapsed;
                    break;
            }
        }

        SyncUpdateControls();
        win.UpdateUiChanged += SyncUpdateControls;

        var dialog = new ContentDialog
        {
            XamlRoot = win.Content.XamlRoot,
            Title = rel is not null ? $"MacClean v{rel.Version} is available" : "Software Update",
            Content = body,
            PrimaryButtonText = win.CanSelfInstallUpdate ? "Download & Install" : "Open Release Page",
            SecondaryButtonText = "Skip Version",
            CloseButtonText = "Later",
            DefaultButton = ContentDialogButton.Primary
        };

        var result = await dialog.ShowAsync();
        win.UpdateUiChanged -= SyncUpdateControls;

        if (result == ContentDialogResult.Primary)
        {
            if (win.CanSelfInstallUpdate)
            {
                _ = win.StartUpdateInstallAsync();
            }
            else
            {
                Process.Start(new ProcessStartInfo(releaseUrl) { UseShellExecute = true });
            }
        }
        else if (result == ContentDialogResult.Secondary && rel is not null)
        {
            win.Config.Updates.SkippedVersion = rel.Version;
            await win.PersistConfigAsync();
            win.RefreshUi();
        }
    }

    private static TextBlock SectionHeading(string text) => new()
    {
        Text = text,
        FontWeight = FontWeights.SemiBold,
        FontSize = 15,
        Margin = new Thickness(0, 4, 0, 0)
    };

    private static Grid ThresholdRow(string label, int initialDays, Action<int> onChanged)
    {
        var grid = new Grid { ColumnSpacing = 8 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var lbl = new TextBlock { Text = label, VerticalAlignment = VerticalAlignment.Center };
        var box = new NumberBox
        {
            Minimum = 1,
            Maximum = 365,
            Value = initialDays,
            Width = 110,
            SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Inline
        };
        box.ValueChanged += (sender, args) =>
        {
            if (!double.IsNaN(args.NewValue))
            {
                onChanged(Math.Clamp((int)args.NewValue, 1, 365));
            }
        };

        Grid.SetColumn(lbl, 0);
        Grid.SetColumn(box, 1);
        grid.Children.Add(lbl);
        grid.Children.Add(box);
        return grid;
    }
}
