using LeagueAccountSwitcher.Core.Models;

namespace LeagueAccountSwitcher.ViewModels;

public sealed record DecayBadge(string Label, string Hint, int? Days)
{
    public static DecayBadge Hidden { get; } = new("", "", null);

    public bool IsVisible => Label.Length > 0;
    public bool IsUrgent => Days is 0 or 1;
    public bool IsWarning => Days is 2 or < 0;
    public bool IsNormal => Days > 2;

    public static DecayBadge For(RankedSoloInfo rank, DateOnly today)
    {
        if (rank.MaxDecayDays == 0)
            return Hidden;

        var days = rank.DaysToDecay(today);
        if (days is null)
            return new("Decay —", "Decay time unknown. Sync with League or enter days in Edit Details.", null);
        if (days < 0)
            return new("Recheck", $"The decay estimate ({rank.EstimatedDecayDate:D}) has passed. Sync with League to verify.", days);

        var label = days == 0 ? "Decay today" : $"Decay {days}d";
        var hint = $"Estimated Solo/Duo decay: {rank.EstimatedDecayDate:D}.";
        if (days <= 2)
            hint += " Play Solo/Duo to bank more days.";
        return new(label, hint, days);
    }
}
