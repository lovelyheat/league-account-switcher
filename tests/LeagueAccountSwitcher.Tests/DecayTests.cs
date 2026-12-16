using System.Text.Json;
using LeagueAccountSwitcher.Core.Models;
using LeagueAccountSwitcher.Core.Services.Lcu;

namespace LeagueAccountSwitcher.Tests;

public sealed class DecayTests
{
    private static readonly DateTimeOffset Now = new(2026, 12, 16, 12, 0, 0, TimeSpan.Zero);
    private static readonly DateOnly Today = DateOnly.FromDateTime(Now.Date);

    [Theory]
    [InlineData("EMERALD", 0)]
    [InlineData("UNRANKED", 0)]
    [InlineData("Diamond", 28)]
    [InlineData("MASTER", 14)]
    [InlineData("GRANDMASTER", 14)]
    [InlineData("CHALLENGER", 14)]
    public void Only_placed_diamond_and_above_have_a_decay_bank(string tier, int max)
    {
        var rank = new RankedSoloInfo { Tier = tier };
        Assert.Equal(max, rank.MaxDecayDays);
        Assert.Equal(0, (rank with { IsProvisional = true }).MaxDecayDays);
        Assert.Null(rank.WithDecayDays(max + 1, Today).EstimatedDecayDate);
        Assert.Null(rank.WithDecayDays(-1, Today).EstimatedDecayDate);
        Assert.Equal(max > 0 ? (int?)max : null, rank.WithDecayDays(max, Today).DaysToDecay(Today));
    }

    [Theory]
    [InlineData("0", 0)]
    [InlineData("12", 12)]
    [InlineData("null", null)]
    [InlineData("-1", null)]
    [InlineData("false", null)]
    [InlineData("15", null)]
    public void Client_warning_is_specific_to_solo_queue(string value, int? expected)
    {
        var rank = LcuResponseParser.ParseRankedSolo("""
            {"queues":[
              {"queueType":"RANKED_FLEX_SR","tier":"DIAMOND","warnings":{"daysUntilDecay":3}},
              {"queueType":"RANKED_SOLO_5x5","tier":"MASTER","warnings":{"daysUntilDecay":VALUE}}
            ]}
            """.Replace("VALUE", value));
        Assert.Equal(expected, rank!.DaysToDecay(DateOnly.FromDateTime(DateTime.Today)));
    }

    [Fact]
    public void Missing_warning_does_not_reset_the_clock_or_carry_it_across_games()
    {
        var rank = new RankedSoloInfo { Tier = "DIAMOND" };
        var saved = rank.WithDecayDays(3, Today);
        Assert.Equal(2, rank.PreserveDecayFrom(saved).DaysToDecay(Today.AddDays(1)));
        Assert.Null((rank with { Wins = 1 }).PreserveDecayFrom(saved).EstimatedDecayDate);
        Assert.Null((rank with { Tier = "MASTER" }).PreserveDecayFrom(saved).EstimatedDecayDate);
    }

    [Fact]
    public void Alerts_are_opt_in_grouped_and_throttled_across_restarts()
    {
        var settings = new AppSettings();
        var rank = new RankedSoloInfo { Tier = "MASTER" };
        var first = new AccountRecord { Alias = "First", RankedSolo = rank.WithDecayDays(2, Today) };
        var urgent = new AccountRecord { Alias = "Urgent", RankedSolo = rank.WithDecayDays(0, Today) };
        Assert.Null(settings.DecayReminder([first], Now));
        settings.DecayAlerts = true;
        Assert.Null(settings.DecayReminder([first], Now.AddDays(-1)));
        Assert.Null(settings.DecayReminder([first], Now.AddDays(3)));
        Assert.Null(settings.DecayReminder([new AccountRecord { RankedSolo = rank }], Now));
        var message = settings.DecayReminder([first, urgent], Now);
        Assert.Contains("Urgent", message);
        Assert.Contains("+1", message);
        settings.LastDecayAlertAt = Now;
        var restored = JsonSerializer.Deserialize<AppSettings>(JsonSerializer.Serialize(settings))!;
        Assert.Null(restored.DecayReminder([first], Now.AddHours(23)));
        Assert.NotNull(restored.DecayReminder([first], Now.AddHours(24)));
    }
}
