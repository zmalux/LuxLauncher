using System.Net.Http;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using System.Text.RegularExpressions;
using CmlLib.Core.Auth;
using CmlLib.Core.Auth.Microsoft;
using CmlLib.Core.Auth.Microsoft.Sessions;
using XboxAuthNet.Game.Accounts;
using XboxAuthNet.Game.Authenticators;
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
        handler = new JELoginHandlerBuilder().WithAccountManager(OpenAccounts()).Build();
    }

    /// <summary>The library's own list of types leaves out the Minecraft token and profile, and saving an account fails without them.</summary>
    private static JsonXboxGameAccountManager OpenAccounts()
    {
        var known = JsonXboxGameAccountManager.DefaultSerializerOption;
        var options = new JsonSerializerOptions(known) { TypeInfoResolver = JsonTypeInfoResolver.Combine(known.TypeInfoResolver, new DefaultJsonTypeInfoResolver()) };
        return new(new ProtectedAccountStorage(AppPaths.Accounts), JEGameAccount.FromSessionStorage, options);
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

    internal Task<AccountInfo> SignInAsync(CancellationToken token) => SignInAsync(steps =>
    {
        // Always offer the account picker, so a second account can be added.
        steps.AddForceMicrosoftOAuthForJE(oauth => oauth.Interactive(
            new CodeFlowAuthorizationParameter { Prompt = MicrosoftOAuthPromptModes.SelectAccount }));
        steps.AddXboxAuthForJE(xbox => xbox.Basic());
        steps.AddForceJEAuthenticator();
    }, token);

    /// <summary>Runs the steps of a sign-in and keeps the account. The tests bring steps that need no browser.</summary>
    internal async Task<AccountInfo> SignInAsync(Action<NestedAuthenticator> addSteps, CancellationToken token)
    {
        // Reading the list for the first time drops an account that is still being added, so it is read before.
        handler.AccountManager.GetAccounts();
        var authenticator = handler.CreateAuthenticator(handler.AccountManager.NewAccount(), token);
        addSteps(authenticator);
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
        // A game session lasts a day. While it does, playing needs neither the wait nor the internet.
        if (account.Token is { AccessToken.Length: > 0 } saved && saved.ExpiresOn.ToUniversalTime() > DateTime.UtcNow.AddHours(2)) return account.ToLauncherSession();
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
