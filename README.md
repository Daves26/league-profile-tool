# League Profile Tool · Rust + Slint

Customize your League of Legends profile and look up your purchase history on **Windows x64**. This native fork of [MManoah’s League Profile Tool](https://github.com/MManoah/league-profile-tool) brings all ten original sections to Rust and Slint.

**[Download version 3.0.2 for Windows x64](https://github.com/Daves26/league-profile-tool/releases/download/v3.0.2/League-Profile-Tool-x64.zip)** · [Release notes and SHA-256 checksum](https://github.com/Daves26/league-profile-tool/releases/tag/v3.0.2)

![LeBlanc in a gold headdress and violet robes against the Noxian skyline, as seen in the Home banner](assets/leblanc.jpg)

## Getting started

1. Download `League-Profile-Tool-x64.zip`, extract the entire archive and open **League Profile Tool.exe** in the **portable** folder. The app runs without installing Rust, Node.js or Electron.
2. Open League of Legends and sign in. **Client detected** means the tool found the local session file. Available operations depend on the client version.
3. If the app still says **Waiting for League**, open **Help & credits** and check the detected folder. Enter the folder containing `LeagueClient.exe` on a single line in `config/clientPath.txt`, save the file and restart the tool.
4. Choose a section in the sidebar. Selecting an icon or skin sends the change immediately. To set a background, choose a champion first and then a skin.

## Features

- **Home** shows the installed version and checks the latest stable release of this fork. **GitHub** opens Daves26’s repository; **Releases** opens its [release downloads](https://github.com/Daves26/league-profile-tool/releases). Updates are downloaded manually, never installed automatically. The original creator’s channel remains in Help & credits.
- **Status** supports multiple lines. Save an empty message to clear your status.
- **Chibi icons** includes all 30 icons bundled with the original app.
- **Custom icons** lets you search CommunityDragon by title or ID. Chat icon changes are temporary.
- **Profile background** lets you search champions and choose a skin. Chromas are omitted. Some skins may lack a preview.
- **Chat rank** sets the queue, rank and division displayed on your chat card. It leaves your actual ranking unchanged.
- **Practice** creates a custom lobby. Leave the name blank to use “Practice Tool”.
- **My purchases** lists champions you own. Choose one to view owned skins without chromas. Click a column header to sort by name or purchase date. Dates use local time and the YYYY-MM-DD format.
- **Local API** supports GET, POST, PUT, PATCH and DELETE. Enter just the path, such as `/lol-summoner/v1/current-summoner`. The JSON body is optional. Review requests before sending them because they can change your account.
- **Help & credits** shows the detected client folder and project information.

## Data and performance

The app reads the local League session file and sends authenticated requests over HTTPS to 127.0.0.1 with proxies and redirects disabled. Only this local connection accepts the League client’s self-signed certificate. The app retrieves public catalogs separately from Data Dragon and CommunityDragon and checks this fork’s latest published release on GitHub.

The executable includes the interface, artwork and chibi collection. Downloads and image decoding run in the background. Each collection scrolls continuously. Cards and thumbnails load around the visible rows, and leaving a collection discards its pending images.

Public resources are cached in `%LOCALAPPDATA%\LeagueProfileTool\cache-v1`. Periodic cleanup removes the oldest files first when the cache reaches 80 MiB. The app keeps purchases and local API responses out of the disk cache.

The League client may reject changes or stop supporting operations. Integration tests use a simulated session. Compatibility with a live account depends on the installed client.

## Development

Build on Windows x64 with PowerShell 7, stable Rust for `x86_64-pc-windows-msvc`, Visual Studio C++ Build Tools and the Windows SDK.

```powershell
git clone https://github.com/Daves26/league-profile-tool.git
Set-Location league-profile-tool
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked public_catalogs -- --ignored --nocapture
.\package.ps1
```

The packaging script statically links the C runtime, creates the `portable` folder, collects third-party notices and generates `League-Profile-Tool-x64.zip` and its `.sha256` file. The archive always includes a default client configuration.

The catalog test needs internet access on its first run. Run `python tests/mock_lcu.py` with Python 3 and OpenSSL to exercise the interface against a local HTTPS fixture. Set `$env:LPT_PUBLIC_CATALOGS = '1'` before running the fixture to also click Ahri in the public catalog and verify that her skins open. To measure the release build, run `.\tests\measure.ps1 -Seconds 32`. The script approximates startup time with WaitForInputIdle and reports CPU usage across all logical processors.

## Credits

The code retains the [MIT license](LICENSE) from MManoah’s original project. The interface uses [Slint](https://slint.dev/). The [LeBlanc banner](assets/leblanc-prompt.md) was created with ImageGen for this fork.

League of Legends and its game artwork belong to Riot Games. This independent project is not endorsed by Riot Games.
