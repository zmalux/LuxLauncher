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

    internal static async Task DownloadAsync(string url, string destination, CancellationToken token,
        string? sha1 = null, string? sha512 = null, Action<double>? progress = null)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var uri) || uri.Scheme != Uri.UriSchemeHttps)
            throw new InvalidDataException("O endereço do download não é seguro.");
        Directory.CreateDirectory(Path.GetDirectoryName(destination)!);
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
