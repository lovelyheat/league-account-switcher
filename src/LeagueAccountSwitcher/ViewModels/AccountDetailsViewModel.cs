using CommunityToolkit.Mvvm.ComponentModel;
using LeagueAccountSwitcher.Core.Models;

namespace LeagueAccountSwitcher.ViewModels;

public sealed partial class AccountDetailsViewModel : ObservableObject
{
    public static IReadOnlyList<string> Regions { get; } = ["Unknown", .. LeagueRegion.All.Select(r => r.DisplayCode), "PBE"];

    public static IReadOnlyList<string> Tiers { get; } =
        ["Unranked", "Iron", "Bronze", "Silver", "Gold", "Platinum", "Emerald", "Diamond", "Master", "Grandmaster", "Challenger"];

    public static IReadOnlyList<string> Divisions { get; } = ["IV", "III", "II", "I"];

    private readonly string _initialAlias;
    private readonly string _initialGameName;
    private readonly string _initialTagLine;
    private readonly string _initialRegion;
    private readonly double _initialLevel;
    private readonly string _initialTier;
    private readonly string? _initialDivision;
    private readonly double _initialLeaguePoints;
    private readonly double _initialWins;
    private readonly double _initialLosses;
    private readonly double _initialDecayDays;
    private readonly bool _provisional;
    [ObservableProperty] private double _decayDays;

    [ObservableProperty] private string _alias;
    [ObservableProperty] private string _gameName;
    [ObservableProperty] private string _tagLine;
    [ObservableProperty] private string? _region;
    [ObservableProperty] private double _level;
    [ObservableProperty] private double _leaguePoints;
    [ObservableProperty] private double _wins;
    [ObservableProperty] private double _losses;
    [ObservableProperty] private string? _division;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsRanked), nameof(HasDivision), nameof(MaxDecayDays), nameof(ShowDecay))]
    private string? _tier;

    public AccountDetailsViewModel(AccountRecord source)
    {
        var rank = source.RankedSolo;

        _initialAlias = _alias = source.Alias ?? string.Empty;
        _initialGameName = _gameName = source.GameName;
        _initialTagLine = _tagLine = source.TagLine;
        _initialRegion = _region = Helpers.Regions.Known(source.Region) ?? "Unknown";
        _initialLevel = _level = source.SummonerLevel ?? double.NaN;
        _initialTier = _tier = rank.FormattedTierName;
        _initialDivision = _division = Divisions.FirstOrDefault(d => d.Equals(rank.Division, StringComparison.OrdinalIgnoreCase));
        _initialLeaguePoints = _leaguePoints = rank.LeaguePoints;
        _initialWins = _wins = rank.Wins;
        _initialLosses = _losses = rank.Losses;
        _provisional = rank.IsProvisional;
        _initialDecayDays = _decayDays = rank.DaysToDecay(DateOnly.FromDateTime(DateTime.Today)) is >= 0 and var days
            ? days : double.NaN;
    }

    public bool IsRanked => Tier is not (null or "Unranked");
    public bool HasDivision => IsRanked && Tier is not ("Master" or "Grandmaster" or "Challenger");

    public double MaxDecayDays => new RankedSoloInfo { Tier = Tier ?? "", IsProvisional = _provisional }.MaxDecayDays;
    public bool ShowDecay => MaxDecayDays > 0;

    private void ApplyDecay(AccountRecord target)
    {
        if (Tier == _initialTier && SameNumber(DecayDays, _initialDecayDays))
        {
            if (!SameNumber(Wins, _initialWins) || !SameNumber(Losses, _initialLosses))
                target.RankedSolo = target.RankedSolo with { EstimatedDecayDate = null };
            return;
        }

        target.RankedSolo = target.RankedSolo.WithDecayDays(
            double.IsFinite(DecayDays) ? ToCount(DecayDays) : null, DateOnly.FromDateTime(DateTime.Today));
    }

    partial void OnTierChanged(string? value)
    {
        DecayDays = value == _initialTier ? _initialDecayDays : double.NaN;
        if (HasDivision)
            Division ??= "IV";
    }

    public void ApplyTo(AccountRecord target)
    {
        var (name, tag) = ParseRiotId();

        target.Alias = string.IsNullOrWhiteSpace(Alias) ? null : Alias.Trim();
        if (!string.IsNullOrWhiteSpace(name) || string.IsNullOrWhiteSpace(target.GameName))
            target.GameName = name;
        if (!string.IsNullOrWhiteSpace(tag) || string.IsNullOrWhiteSpace(target.TagLine))
            target.TagLine = tag;

        if (Helpers.Regions.Known(Region) is { } knownRegion)
            target.Region = knownRegion;
        else if (string.IsNullOrWhiteSpace(target.Region))
            target.Region = "Unknown";

        if (ToCount(Level) is > 0 and var level)
            target.SummonerLevel = level;

        var rankChanged = HasRankChanged();
        if (rankChanged || IsRanked || ToCount(Wins) > 0 || ToCount(Losses) > 0)
        {
            ApplyRankTo(target);
            target.HasRankData = true;
        }
        ApplyDecay(target);
    }

    public void ApplyChangesTo(AccountRecord target)
    {
        if (!string.Equals(Alias, _initialAlias, StringComparison.Ordinal))
            target.Alias = string.IsNullOrWhiteSpace(Alias) ? null : Alias.Trim();

        var nameChanged = !string.Equals(GameName, _initialGameName, StringComparison.Ordinal);
        var tagChanged = !string.Equals(TagLine, _initialTagLine, StringComparison.Ordinal);
        if (nameChanged || tagChanged)
        {
            var rawName = GameName.Trim();
            if (nameChanged && rawName.IndexOf('#') is >= 0 and var hash)
            {
                target.GameName = rawName[..hash].Trim();
                target.TagLine = rawName[(hash + 1)..].Trim();
            }
            else
            {
                if (nameChanged)
                    target.GameName = rawName;
                if (tagChanged)
                    target.TagLine = TagLine.Trim().TrimStart('#');
            }
        }

        if (!string.Equals(Region, _initialRegion, StringComparison.Ordinal) && Region is not null)
            target.Region = Region;

        if (!SameNumber(Level, _initialLevel))
            target.SummonerLevel = ToCount(Level) is > 0 and var level ? level : null;

        var tierChanged = !string.Equals(Tier, _initialTier, StringComparison.Ordinal);
        var divisionChanged = !string.Equals(Division, _initialDivision, StringComparison.Ordinal);
        var lpChanged = !SameNumber(LeaguePoints, _initialLeaguePoints);
        var winsChanged = !SameNumber(Wins, _initialWins);
        var lossesChanged = !SameNumber(Losses, _initialLosses);

        if (tierChanged || divisionChanged || lpChanged || winsChanged || lossesChanged)
        {
            var updated = target.RankedSolo;
            if (tierChanged)
            {
                updated = updated with
                {
                    Tier = IsRanked ? Tier!.ToUpperInvariant() : "UNRANKED",
                    Division = HasDivision ? Division ?? "IV" : string.Empty,
                    LeaguePoints = IsRanked ? (lpChanged ? ToCount(LeaguePoints) : updated.LeaguePoints) : 0,
                };
            }
            else
            {
                if (divisionChanged && updated.IsRanked && !updated.IsApexTier)
                    updated = updated with { Division = Division ?? "IV" };
                if (lpChanged && updated.IsRanked)
                    updated = updated with { LeaguePoints = ToCount(LeaguePoints) };
            }

            if (winsChanged)
                updated = updated with { Wins = ToCount(Wins) };
            if (lossesChanged)
                updated = updated with { Losses = ToCount(Losses) };

            target.RankedSolo = updated;
            target.HasRankData = true;
        }
        ApplyDecay(target);
    }

    private (string Name, string Tag) ParseRiotId()
    {
        var name = GameName.Trim();
        var tag = TagLine.Trim().TrimStart('#');

        if (name.IndexOf('#') is >= 0 and var hash)
            (name, tag) = (name[..hash].Trim(), name[(hash + 1)..].Trim());

        return (name, tag);
    }

    private bool HasRankChanged() =>
        !string.Equals(Tier, _initialTier, StringComparison.Ordinal)
        || !string.Equals(Division, _initialDivision, StringComparison.Ordinal)
        || !SameNumber(LeaguePoints, _initialLeaguePoints)
        || !SameNumber(Wins, _initialWins)
        || !SameNumber(Losses, _initialLosses);

    private void ApplyRankTo(AccountRecord target)
    {
        target.RankedSolo = target.RankedSolo with
        {
            Tier = IsRanked ? Tier!.ToUpperInvariant() : "UNRANKED",
            Division = HasDivision ? Division ?? "IV" : string.Empty,
            LeaguePoints = IsRanked ? ToCount(LeaguePoints) : 0,
            Wins = ToCount(Wins),
            Losses = ToCount(Losses),
        };
    }

    private static bool SameNumber(double a, double b) =>
        (double.IsNaN(a) && double.IsNaN(b)) || Math.Abs(a - b) < 0.0001;

    private static int ToCount(double value) => double.IsFinite(value) ? (int)Math.Clamp(value, 0, 99_999) : 0;
}
