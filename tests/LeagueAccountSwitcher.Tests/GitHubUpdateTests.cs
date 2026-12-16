using System.Net;
using LeagueAccountSwitcher.Core.Services;

namespace LeagueAccountSwitcher.Tests;

public sealed class GitHubUpdateTests
{
    private static readonly string Current = new('a', 40);
    private static readonly string Latest = new('b', 40);
    private const string Release = """
        {"tag_name":"v2.0","target_commitish":"master","assets":[
          {"name":"LeagueAccountSwitcher-win-x64.zip","state":"uploaded","browser_download_url":"https://example.org/untrusted"}
        ]}
        """;

    private sealed class GitHub(params string[] replies) : HttpMessageHandler
    {
        public List<string> Requests { get; } = [];

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct)
        {
            Assert.Equal(HttpMethod.Get, request.Method);
            Assert.NotEmpty(request.Headers.UserAgent);
            Assert.Null(request.Headers.Authorization);
            var uri = request.RequestUri!;
            Assert.Equal("api.github.com", uri.Host);
            Assert.StartsWith("/repos/lovelyheat/league-account-switcher/", uri.AbsolutePath);
            var reply = replies[Requests.Count];
            Requests.Add(Uri.UnescapeDataString(uri.PathAndQuery));
            var status = int.TryParse(reply, out var code) ? (HttpStatusCode)code : HttpStatusCode.OK;
            return Task.FromResult(new HttpResponseMessage(status) { Content = new StringContent(reply) });
        }
    }

    private static string Commit(string sha) => "[{\"sha\":\"" + sha + "\"}]";

    [Fact]
    public async Task Manual_check_resolves_the_release_tag_and_skips_comparison_for_same_sha()
    {
        var github = new GitHub(Release, Commit(Current));
        using var client = new HttpClient(github);
        var service = new GitHubUpdateService(client);
        Assert.Empty(github.Requests);
        var result = await service.CheckAsync(Current.ToUpperInvariant());
        Assert.Contains("up to date", result.Message);
        Assert.Null(result.Download);
        Assert.Equal(2, github.Requests.Count);
        Assert.EndsWith("/releases/latest", github.Requests[0]);
        Assert.EndsWith("/commits?sha=refs/tags/v2.0&per_page=1", github.Requests[1]);
    }

    [Theory]
    [InlineData("ahead", "Update available")]
    [InlineData("behind", "build is ahead")]
    [InlineData("diverged", "different commit histories")]
    [InlineData("404", "couldn't compare")]
    public async Task Only_a_newer_release_offers_a_download(string status, string message)
    {
        var github = new GitHub(Release, Commit(Latest), status == "404" ? status : "{\"status\":\"" + status + "\"}");
        using var client = new HttpClient(github);
        var result = await new GitHubUpdateService(client).CheckAsync(Current);
        Assert.EndsWith($"/compare/{Current}...{Latest}?per_page=1", github.Requests[2]);
        Assert.Contains(message, result.Message);
        if (status == "ahead")
            Assert.Equal("https://github.com/lovelyheat/league-account-switcher/releases/download/v2.0/LeagueAccountSwitcher-win-x64.zip", result.Download?.AbsoluteUri);
        else
            Assert.Null(result.Download);
    }

    [Fact]
    public async Task Missing_package_still_offers_the_release_page()
    {
        var github = new GitHub("""{"tag_name":"stable/v2"}""", Commit(Latest), """{"status":"ahead"}""");
        using var client = new HttpClient(github);
        var result = await new GitHubUpdateService(client).CheckAsync(Current);
        Assert.Contains("Update available", result.Message);
        Assert.Null(result.Download);
        Assert.EndsWith("/releases/tag/stable%2Fv2", result.ReleasePage!.AbsoluteUri);
    }

    [Theory]
    [InlineData("404", "No stable releases")]
    [InlineData("429", "limited")]
    [InlineData("500", "connection")]
    [InlineData("{}", "Couldn't read")]
    [InlineData("not json", "Couldn't read")]
    public async Task No_release_and_errors_do_not_report_an_update(string reply, string message)
    {
        using var client = new HttpClient(new GitHub(reply));
        var result = await new GitHubUpdateService(client).CheckAsync(Current);
        Assert.Contains(message, result.Message);
        Assert.Null(result.Download);
    }

    [Fact]
    public async Task Unknown_build_does_not_guess_at_commit_order()
    {
        using var client = new HttpClient(new GitHub(Release));
        var result = await new GitHubUpdateService(client).CheckAsync(null);
        Assert.Contains("no commit ID", result.Message);
        Assert.Null(result.Download);
        Assert.NotNull(result.ReleasePage);
    }

    [Fact]
    public async Task Cancellation_propagates()
    {
        using var client = new HttpClient(new GitHub("404"));
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            new GitHubUpdateService(client).CheckAsync(Current, new CancellationToken(true)));
    }
}
