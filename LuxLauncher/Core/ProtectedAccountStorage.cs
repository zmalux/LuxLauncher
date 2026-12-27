using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using XboxAuthNet.Game.Accounts.JsonStorage;

namespace LuxLauncher.Core;

/// <summary>Keeps the Microsoft sessions encrypted for the current Windows user (DPAPI).</summary>
internal sealed class ProtectedAccountStorage(string path) : IJsonStorage
{
    public JsonNode? ReadAsJsonNode()
    {
        if (!File.Exists(path)) return null;
        byte[] clear;
        try { clear = ProtectedData.Unprotect(File.ReadAllBytes(path), null, DataProtectionScope.CurrentUser); }
        catch (CryptographicException) { return null; } // another user's or another PC's file: sign in again
        try { return JsonNode.Parse(Encoding.UTF8.GetString(clear)); }
        finally { CryptographicOperations.ZeroMemory(clear); }
    }

    public void Write(JsonNode node, JsonSerializerOptions? options)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        byte[] clear = Encoding.UTF8.GetBytes(node.ToJsonString(options));
        try
        {
            string temporary = path + ".tmp";
            File.WriteAllBytes(temporary, ProtectedData.Protect(clear, null, DataProtectionScope.CurrentUser));
            File.Move(temporary, path, true);
        }
        finally { CryptographicOperations.ZeroMemory(clear); }
    }
}
