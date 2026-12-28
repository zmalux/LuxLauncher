using System.IO;
using System.Net.Http;
using System.Security.Cryptography;

namespace LuxLauncher.Core;

internal readonly record struct JobProgress(string Text, double? Percent = null);

internal static class Http
{
    internal static HttpClient Client { get; } = Create();

    private static HttpClient Create()
    {
        var client = new HttpClient { Timeout = TimeSpan.FromMinutes(10) };
        client.DefaultRequestHeaders.UserAgent.ParseAdd(AppInfo.UserAgent);
        return client;
    }

    internal static async Task<string> PostJsonAsync(string url, object body, CancellationToken token)
    {
        using var content = new StringContent(System.Text.Json.JsonSerializer.Serialize(body), System.Text.Encoding.UTF8, "application/json");
        using var response = await Client.PostAsync(url, content, token);
        response.EnsureSuccessStatusCode();
        return await response.Content.ReadAsStringAsync(token);
    }

    internal static async Task DownloadAsync(string url, string destination, CancellationToken token,
        string? sha1 = null, string? sha512 = null, Action<double>? progress = null, string? sha256 = null)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var uri) || uri.Scheme != Uri.UriSchemeHttps)
            throw new InvalidDataException("O endereço do download não é seguro.");
        Directory.CreateDirectory(Path.GetDirectoryName(destination)!);
        for (int attempt = 1; ; attempt++)
            try { await TryDownloadAsync(uri, destination, token, sha1, sha512, sha256, progress); return; }
            catch (Exception ex) when (attempt < 3 && ConnectionDropped(ex) && !token.IsCancellationRequested) { await Task.Delay(attempt * 1500, token); }
    }

    /// <summary>A lost connection or a busy server may work the next time; a missing file will not.</summary>
    private static bool ConnectionDropped(Exception ex) =>
        ex is HttpIOException || ex is HttpRequestException { StatusCode: null or >= System.Net.HttpStatusCode.InternalServerError };

    private static async Task TryDownloadAsync(Uri uri, string destination, CancellationToken token, string? sha1, string? sha512, string? sha256, Action<double>? progress)
    {
        string temporary = destination + ".download";
        try
        {
            using var response = await Client.GetAsync(uri, HttpCompletionOption.ResponseHeadersRead, token);
            response.EnsureSuccessStatusCode();
            long? size = response.Content.Headers.ContentLength;
            await using (var input = await response.Content.ReadAsStreamAsync(token))
            await using (var output = File.Create(temporary))
            {
                byte[] buffer = new byte[81920];
                long total = 0;
                int read;
                while ((read = await input.ReadAsync(buffer, token)) > 0)
                {
                    await output.WriteAsync(buffer.AsMemory(0, read), token);
                    total += read;
                    if (size > 0) progress?.Invoke(total * 100.0 / size.Value);
                }
            }
            await using (var check = File.OpenRead(temporary))
            {
                if (sha256 != null && !Matches(await SHA256.HashDataAsync(check, token), sha256)) throw new InvalidDataException("O download chegou corrompido. Tente novamente.");
                if (sha512 != null && !Matches(await SHA512.HashDataAsync(check, token), sha512) ||
                    sha512 == null && sha1 != null && !Matches(await SHA1.HashDataAsync(check, token), sha1))
                    throw new InvalidDataException("O download chegou corrompido. Tente novamente.");
            }
            File.Move(temporary, destination, true);
        }
        finally
        {
            if (File.Exists(temporary)) try { File.Delete(temporary); } catch (IOException) { }
        }
    }

    private static bool Matches(byte[] hash, string expected) =>
        Convert.ToHexString(hash).Equals(expected, StringComparison.OrdinalIgnoreCase);
}
