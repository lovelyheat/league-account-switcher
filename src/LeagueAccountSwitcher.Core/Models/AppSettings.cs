namespace LeagueAccountSwitcher.Core.Models;

public enum LaunchTarget
{
    LeagueOfLegends = 0,
    RiotClientOnly = 1
}

public enum AppThemePreference
{
    System = 0,
    Dark = 1,
    Light = 2
}

public sealed class AppSettings
{
    public string? RiotClientPathOverride { get; set; }
    public string? LeagueClientPathOverride { get; set; }
    public LaunchTarget LaunchTarget { get; set; } = LaunchTarget.LeagueOfLegends;
    public AppThemePreference Theme { get; set; } = AppThemePreference.System;
    public bool AutoSyncWithLcu { get; set; } = true;
    public bool MinimizeToTrayOnClose { get; set; }
    public bool ColoredRankText { get; set; }
    public bool DecayAlerts { get; set; }
    public DateTimeOffset? LastDecayAlertAt { get; set; }
    public string? ActiveAccountId { get; set; }
    public string? ProtectedRiotApiKey { get; set; }

    public string? DecayReminder(IEnumerable<AccountRecord> accounts, DateTimeOffset now)
    {
        if (!DecayAlerts || now - LastDecayAlertAt < TimeSpan.FromDays(1))
            return null;

        var today = DateOnly.FromDateTime(now.Date);
        var due = accounts.Select(a => (a.DisplayName, Days: a.RankedSolo.DaysToDecay(today)))
            .Where(a => a.Days is >= 0 and <= 2).OrderBy(a => a.Days).ToList();
        if (due.Count == 0)
            return null;

        var first = due[0];
        var when = first.Days switch { 0 => "today", 1 => "tomorrow", _ => "in 2 days" };
        var others = due.Count > 1 ? $" (+{due.Count - 1} more at risk)" : "";
        return $"{first.DisplayName} may lose LP {when}{others}. Check Solo/Duo in League.";
    }
}
