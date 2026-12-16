using System.Net;
using System.Net.Http.Json;
using System.Reflection;
using System.Text.Json;

namespace LeagueAccountSwitcher.Core.Services;

public sealed record UpdateResult(string Message, Uri? ReleasePage = null, Uri? Download = null);

public sealed class GitHubUpdateService(HttpClient? client = null)
{
    private const string Repository = "lovelyheat/league-account-switcher";
    private const string Api = "https://api.github.com/repos/" + Repository;
    private const string Web = "https://github.com/" + Repository;
    private const string Package = "LeagueAccountSwitcher-win-x64.zip";
    private static readonly HttpClient SharedClient = new() { Timeout = TimeSpan.FromSeconds(15) };

    public static string? BuildCommit(Assembly assembly)
    {
        var version = assembly.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion;
        // The .NET SDK appends SourceRevisionId to the informational version.
        var suffix = version?.Split('+', 2);
        return suffix is [_, var metadata] ? metadata.Split('.').FirstOrDefault(IsSha) : null;
    }

    private static bool IsSha(string? value) => value is { Length: 40 } && value.All(Uri.IsHexDigit);

    public async Task<UpdateResult> CheckAsync(string? current, CancellationToken ct = default)
    {
        try
        {
            return await CompareAsync(current, ct);
        }
        catch (OperationCanceledException) when (!ct.IsCancellationRequested)
        {
            return new("GitHub timed out. Try again later.");
        }
        catch (HttpRequestException ex) when (ex.StatusCode is HttpStatusCode.Forbidden or HttpStatusCode.TooManyRequests)
        {
            return new("GitHub limited this request. Try again later.");
        }
        catch (HttpRequestException)
        {
            return new("Couldn't reach GitHub. Check your connection and try again.");
        }
        catch (Exception ex) when (ex is JsonException or InvalidOperationException or KeyNotFoundException)
        {
            return new("Couldn't read the release information from GitHub.");
        }
    }

    private async Task<UpdateResult> CompareAsync(string? current, CancellationToken ct)
    {
        var release = await GetAsync("releases/latest", ct);
        if (release is null)
            return new("No stable releases have been published yet.");

        var tag = release.Value.GetProperty("tag_name").GetString();
        if (string.IsNullOrWhiteSpace(tag) || tag is "." or "..")
            throw new JsonException();

        var escaped = Uri.EscapeDataString(tag);
        var page = new Uri($"{Web}/releases/tag/{escaped}");
        if (!IsSha(current))
            return new($"Latest release: {tag}. This build has no commit ID to compare.", page);

        // target_commitish can be a moving branch. Resolve the actual tag, including annotated tags.
        var reference = Uri.EscapeDataString($"refs/tags/{tag}");
        var commits = await GetAsync($"commits?sha={reference}&per_page=1", ct);
        if (commits is null || commits.Value.GetArrayLength() == 0)
            return new($"Couldn't resolve the commit for {tag}.", page);

        var sha = commits.Value[0].GetProperty("sha").GetString();
        if (!IsSha(sha))
            throw new JsonException();

        var label = $"{tag} ({sha![..8]})";
        if (string.Equals(sha, current, StringComparison.OrdinalIgnoreCase))
            return new($"You're up to date. Latest release: {label}.");

        var comparison = await GetAsync($"compare/{current}...{sha}?per_page=1", ct);
        switch (comparison?.GetProperty("status").GetString())
        {
            case "ahead":
                var hasPackage = release.Value.TryGetProperty("assets", out var assets)
                    && assets.EnumerateArray().Any(a => a.GetProperty("name").GetString() == Package
                        && a.GetProperty("state").GetString() == "uploaded");
                var download = hasPackage ? new Uri($"{Web}/releases/download/{escaped}/{Package}") : null;
                return new($"Update available: {label}.", page, download);
            case "behind":
                return new($"This build is ahead of {label}.");
            case "diverged":
                return new($"This build and {label} have different commit histories.", page);
            default:
                return new($"GitHub couldn't compare this build with {label}.", page);
        }
    }

    private async Task<JsonElement?> GetAsync(string path, CancellationToken ct)
    {
        using var request = new HttpRequestMessage(HttpMethod.Get, $"{Api}/{path}");
        request.Headers.UserAgent.ParseAdd("LeagueAccountSwitcher/1.0");
        using var response = await (client ?? SharedClient).SendAsync(request, ct);
        if (response.StatusCode == HttpStatusCode.NotFound)
            return null;

        response.EnsureSuccessStatusCode();
        return await response.Content.ReadFromJsonAsync<JsonElement>(cancellationToken: ct);
    }
}
