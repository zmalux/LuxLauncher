using System.Net.Http;
using System.Text.RegularExpressions;
using CmlLib.Core.Auth;
using CmlLib.Core.Auth.Microsoft;
using CmlLib.Core.Auth.Microsoft.Sessions;
using XboxAuthNet.Game.Accounts;
using XboxAuthNet.OAuth.CodeFlow;
using XboxAuthNet.OAuth.CodeFlow.Parameters;

namespace LuxLauncher.Core;

internal sealed record AccountInfo(string Id, string Name, string? SkinUrl, bool Slim);

/// <summary>Microsoft accounts: several can stay signed in and one of them plays.</summary>
internal sealed class AccountService
{
    private readonly LauncherSettings settings;
    private readonly JELoginHandler handler;

    internal AccountService(LauncherSettings settings)
    {
        this.settings = settings;
        // The sign-in window would otherwise write its browser profile next to the executable.
        Environment.SetEnvironmentVariable("WEBVIEW2_USER_DATA_FOLDER", AppPaths.WebView);
        handler = new JELoginHandlerBuilder()
            .WithAccountManager(new JsonXboxGameAccountManager(new ProtectedAccountStorage(AppPaths.Accounts),
                JEGameAccount.FromSessionStorage, JsonXboxGameAccountManager.DefaultSerializerOption))
            .Build();
    }

    internal event Action? Changed;

    private IEnumerable<JEGameAccount> Stored =>
        handler.AccountManager.GetAccounts().OfType<JEGameAccount>().Where(x => !string.IsNullOrEmpty(x.Profile?.Username) && x.Identifier != null);

    internal IReadOnlyList<AccountInfo> Accounts => Stored.Select(Describe).ToArray();

    internal AccountInfo? Current => settings.AccountId == null ? null : Accounts.FirstOrDefault(x => x.Id == settings.AccountId);

    internal string PlayerName => Current?.Name ?? settings.Nickname;

    private static AccountInfo Describe(JEGameAccount account)
    {
        var skin = account.Profile!.Skins?.FirstOrDefault(x => x.State == "ACTIVE") ?? account.Profile.Skins?.FirstOrDefault();
        return new(account.Identifier!, account.Profile.Username!, skin?.Url?.Replace("http://", "https://"),
            string.Equals(skin?.Variant, "SLIM", StringComparison.OrdinalIgnoreCase));
    }

    internal void Select(string? id)
    {
        settings.AccountId = id;
        settings.Save();
        Changed?.Invoke();
    }

    internal async Task<AccountInfo> SignInAsync(CancellationToken token)
    {
        var authenticator = handler.CreateAuthenticator(handler.AccountManager.NewAccount(), token);
        // Always offer the account picker, so a second account can be added.
        authenticator.AddForceMicrosoftOAuthForJE(oauth => oauth.Interactive(
            new CodeFlowAuthorizationParameter { Prompt = MicrosoftOAuthPromptModes.SelectAccount }));
        authenticator.AddXboxAuthForJE(xbox => xbox.Basic());
        authenticator.AddForceJEAuthenticator();
        var session = await authenticator.ExecuteForLauncherAsync();
        var account = Accounts.FirstOrDefault(x => x.Name == session.Username)
            ?? throw new InvalidOperationException("A conta entrou, mas não foi possível salvá-la.");
        Select(account.Id);
        return account;
    }

    /// <summary>Renews the chosen account's session. Null means the offline nickname plays.</summary>
    internal async Task<MSession?> RenewAsync(CancellationToken token)
    {
        if (settings.AccountId == null) return null;
        var account = Stored.FirstOrDefault(x => x.Identifier == settings.AccountId)
            ?? throw new InvalidOperationException("Esta conta não está mais salva. Entre com ela de novo.");
        var session = await handler.AuthenticateSilently(account, token);
        Changed?.Invoke();
        return session;
    }

    internal async Task SignOutAsync(string id)
    {
        if (Stored.FirstOrDefault(x => x.Identifier == id) is { } account) await handler.Signout(account, CancellationToken.None);
        if (settings.AccountId == id) settings.AccountId = Accounts.FirstOrDefault()?.Id;
        settings.Save();
        Changed?.Invoke();
    }

    internal static bool IsValidNickname(string name) => Regex.IsMatch(name, @"\A[A-Za-z0-9_]{3,16}\z");

    internal static string Explain(Exception ex) => ex switch
    {
        OperationCanceledException => "Entrada cancelada.",
        JEAuthException { StatusCode: 404 } => "Esta conta não tem um perfil do Minecraft: Java Edition. Confira se o jogo foi comprado nela e se o nome de jogador já foi criado em minecraft.net.",
        JEAuthException { StatusCode: 429 } => "Muitas tentativas seguidas. Espere alguns minutos e tente de novo.",
        JEAuthException auth => "O serviço do Minecraft recusou a entrada: " + (auth.ErrorMessage ?? auth.Message),
        HttpRequestException => "Sem conexão com os serviços da Microsoft. Confira sua internet.",
        _ when ex.GetType().Name.Contains("WebView2") => "O componente WebView2 da Microsoft não está instalado neste Windows.",
        _ when ex.Message.Contains("cancel", StringComparison.OrdinalIgnoreCase) => "Entrada cancelada.",
        _ => ex.Message
    };
}
