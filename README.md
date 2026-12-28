<div align="center">

<img src="docs/desktop.gif" alt="Weather, clock, planets, calendar, aquarium and music widgets on a desktop, while the sun crosses the dunes" width="100%">

# Dunes

**Widgets that live on your Windows desktop.**<br>
The weather has weather. The fish get hungry. The planets are where they really are.

[![Download](https://img.shields.io/badge/Download-for_Windows_11-f2645c?style=for-the-badge&logo=windows11&logoColor=white)](https://github.com/duneswidgets/dunes/releases/latest/download/Dunes-Setup.exe)
[![Website](https://img.shields.io/badge/Website-duneswidgets.github.io-3a2a63?style=for-the-badge)](https://duneswidgets.github.io)
[![Buy me a coffee](https://img.shields.io/badge/Buy_me_a-coffee-ffdd00?style=for-the-badge&logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/haaardikkk)

![Rust](https://img.shields.io/badge/Rust-no_webview-b5516a) ![One file](https://img.shields.io/badge/one_file-5.2_MB-b5516a) ![License](https://img.shields.io/badge/license-MIT-b5516a) ![Tracking](https://img.shields.io/badge/tracking-none-b5516a)

</div>

<br>

## Give it room, and it tells you more

Every widget comes as a square and as a rectangle. Right-click to switch. The solar system adds distances, the moon adds the nights ahead, the clock adds sunrise and sunset.

<img src="docs/shapes.gif" alt="Widgets growing from squares into rectangles" width="100%">

## Four styles for every widget

Keep the original look, or move a widget into **Dusk**, a harbor at night, **Print**, cut paper under a red sun, or **Metro**, a board of small lights. The scenery is alive and it means something: the candle burns down with your timer, lit windows are memory in use, the ship carries what is on your drive.

<img src="docs/styles.png" alt="Weather, timer, clock and storage in the styles Dusk, Print and Metro" width="100%">

## A calendar worth looking at

Flick through months, jump to any year, pick a day. Today always wears the red circle. White or dark, one click.

<img src="docs/calendar.gif" alt="Clicking through months and years, then switching to dark" width="100%">

## Some of them are just for joy

<img src="docs/aquarium.gif" alt="Fish rushing to food after a click on the tin" width="100%">

<table>
<tr><td width="50%" valign="top">

**Time and sky**<br>
Clocks, word clock, day dial, flip clock, world cities, focus rounds, big days, timer, stopwatch, calendar, year, countdown, weather, next hours, wind, sun path, moon, aurora, solar system

**People and meetings**<br>
Inbox, agenda, next meeting with a Join button, Teams chats, WhatsApp, messages from your phone

</td><td width="50%" valign="top">

**Every day**<br>
To-dos, habits, spending, bills, an invoice maker with PDF, currency, coffee tracker, notes, sketchpad, photos, quote, news, stocks, music in four looks, water, PC rings, battery, CPU, memory, network, storage

**Live from the web**<br>
Flight tracker, planes overhead, space station, GitHub, project stars, YouTube, latest videos, LinkedIn

**Play**<br>
Aquarium, lava lamp, a dog that runs as fast as your CPU, picture slide, match pairs, light grid, dice, breathing, and your own widgets in a few lines of script

</td></tr>
</table>

## Install

<img src="docs/setup.png" alt="The installer in Original, Dusk, Print and Metro" width="100%">

1. Get **[Dunes-Setup.exe](https://github.com/duneswidgets/dunes/releases/latest/download/Dunes-Setup.exe)** and open it. It needs no administrator.
2. Pick one of four styles, your first widgets, and where Dunes appears. Sign in to Outlook or Teams, or skip it.
3. Right-click any widget to change it. Drop one on another to stack them.

> [!NOTE]
> The installer is not signed yet, so Windows may ask first. If you trust it, choose **More info**, then **Run anyway**. Or [build it yourself](docs/GUIDE.md#build-and-test).

To remove it, open **Installed apps** in Windows Settings. You choose whether your widgets and notes go too.

## Light on your PC

Dunes is one Rust program that draws with Win32 and GDI+. There is no browser inside. Measured on a Ryzen 7 7840HS:

| | Whole PC |
| --- | --- |
| Weather, clock and stocks, visible | 0.3% CPU, 32 MB |
| Every widget at once | 1.2% CPU, 60 MB |
| Covered by a window, or the screen off | 0% CPU, 16 MB |

## Yours alone

- No ads, no tracking, no Dunes account.
- Layouts, notes and drawings stay on your PC. Sign-in keys are encrypted with Windows for your user.
- You sign in to Outlook, Teams or Google in your own browser. Dunes never sees your password and never reads the text of a mail.
- Widgets ask public services for weather, prices, news and quotes, and only while you can see them. [What goes where](docs/GUIDE.md).

Google sign-in needs your own free app ID for now. [How to set it up](docs/GUIDE.md#accounts).

## Build it

With stable Rust, the MSVC build tools and the Windows SDK:

```powershell
cargo build --release --locked
cargo test --locked
```

`.\release.ps1` also writes `Dunes-Setup.exe`. Everything else is in the [guide](docs/GUIDE.md): all widgets, accounts, stacks, scripting, tests and limits.

## Say hello

Found a bug or have an idea? [Open an issue](https://github.com/duneswidgets/dunes/issues). Made a widget? Show it there too.

Dunes is built by one person and free for everyone. If it makes your desktop a nicer place, [a coffee](https://buymeacoffee.com/haaardikkk) keeps it growing. A star helps others find it.

[MIT](LICENSE)
