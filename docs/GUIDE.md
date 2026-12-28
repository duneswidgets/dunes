# Dunes, the whole guide

[Back to the front page](../README.md)

A small, ad-free Windows 11 widget app. Version 0.8 uses Rust, Win32 layered windows and GDI+. It runs without a webview, a local web server or an account.

Dunes is free, open source and built by one person. If it makes your desktop a nicer place, you can [buy me a coffee](https://buymeacoffee.com/haaardikkk).

![Dunes widget gallery](gallery.png)

![The glass pane](glass.png)

## Install

Run `Dunes-Setup.exe`. It asks how everything should look (one of [four styles](#styles), light or dark, squares or rectangles, your first widgets and your city), where Dunes should appear (Start menu, desktop icon, taskbar button, start with Windows) and whether you want to sign in to Outlook, Teams or Google. Everything can be skipped and changed later. The program is not signed yet, so Windows SmartScreen may ask before it opens.

![The installer in its four styles](setup.png)

The window wears the style you pick, and so do your widgets. If you update, your widgets keep the style they have until you pick one here.

Dunes goes to `%LOCALAPPDATA%\Programs\Dunes` for your user only, without an administrator. Running a newer installer updates it and keeps your widgets. To remove it, open **Installed apps** in Windows Settings. The removal asks whether your widgets, notes and sign-ins should be deleted too.

The installer is `Dunes.exe` under another name. Any copy whose file name contains `setup`, or that gets `--setup`, installs itself. `Dunes-Setup.exe --quiet` installs or updates without questions, and `Dunes.exe --uninstall --quiet` removes the program and keeps your data. To use Dunes without installing, build it yourself and start `dunes.exe`.

## Two shapes

Every widget comes as a square and as a rectangle. The rectangle shows more: the calendar adds the day you picked and its events, the solar system lists how far away each planet is, the clock adds sunrise, sunset and the week. Choose **Mixed**, **Squares** or **Rectangles** at the top of the gallery before adding one. Right-click a widget on the desktop to change its shape, or use **Shape** under **Appearance**.

### Styles

Every widget can also wear one of three other styles. Choose **Original**, **Dusk**, **Print** or **Metro** at the top of the gallery before adding one, or above the preview when you edit a widget. The same buttons on the **On the desktop** and **Glass pane** pages restyle everything there at once, and **Original** brings the first look back.

- **Dusk** is a harbor at night: lamps, boats and water that repeats what stands above it.
- **Print** is cut paper in four inks. The sun stands where it stands outside.
- **Metro** is a board of small lights with a train passing below.

Thirteen widgets have a scene of their own, and what moves in it means something: lit windows are memory in use, the skyline is the last minute of the processor, the candle or the hourglass is the time that is left, containers on the ship are the space in use on the drive, and boats, paper planes or trains follow the speed of your network. **Motion → Still** stops the scenery of a widget.

![The rectangles](shapes.png)

## What moves, and why

- **Weather, Wind, Sun path and Next hours** paint the sky of your city at its own local time, from its real sunrise and sunset. The sun goes down behind the ridge, cabin windows light up at dusk, and the moon shows its current phase. Cloud cover, rain, snow, fog, storms and wind speed all act on the scene.
- **Digital clock, World clock, Photos and the gallery banner** use the same sky for your local time.
- **Battery** is a tank that fills to the current charge, changes color as it runs low and bubbles while charging.
- **Wind turbines** creep below about 9 km/h and turn faster with every bit of wind above it. **Humidity** fogs the glass: dry air leaves a few beads, damp air leaves many, and each drop shows the view behind it upside down.
- **Orbit clock** places the Sun and all eight planets from NASA JPL's orbital elements, within a tenth of a degree of NASA Horizons. Planets go anticlockwise as seen from the north, the Moon sits at its true angle, and distances are evened out so every orbit is a circle centered on the Sun. Click a planet for a close-up, its distance from Earth right now and its day and year. In close-ups the planets spin at their real relative rates and directions, sped up 600 times.
- **CPU pup** runs faster as the processor works harder.

![One scene from dawn to night](sky.png)

## Taskbar button and glass pane

In the gallery banner, set **Dunes in your taskbar** to **Left** or **Beside the clock**. It is off by default. Click the button to open a frosted glass pane with all your widgets, and click it again, click elsewhere or press Esc to close it. **All widgets** in the pane switches between everything and only the widgets you placed in the pane. The notification area icon opens the same pane, and its right-click menu has the same options.

The frost is a softened copy of what was behind the pane when it opened. It stays in memory, is never saved or sent, and is released when the pane closes. Turning off **Transparency effects** in Windows gives a solid pane.

The button exists while Dunes is running. Dunes starts with Windows unless you turn that off (see below).

## Try it

1. Start Dunes. In the gallery, choose **Desktop** or **Glass pane** from **Add to** at the top right. Click a widget to place it. Scroll with the mouse wheel, arrow keys, Page Up or Page Down.
2. Close the gallery to keep Dunes running. Move other windows aside to see your desktop widgets. Drag a widget to reposition it. A left click animates the widget and performs its action in place. Right-click for editing, sizing, removal and the gallery. The **On the desktop** and **Glass pane** tabs also offer these actions.
3. Left-click the Dunes icon in the Windows notification area to open the glass pane. It may be in the overflow menu. Right-click for the gallery or **Quit Dunes**. Launching the executable again reopens the gallery. The optional `--tray` flag starts it hidden.

### Marketplace and JavaScript

Get a `.dunes` file, for example from `examples/community`, and choose **Import file** in the gallery. Review the code and import only widgets from creators you trust. Choose **Installed**, select **Desktop** or **Glass pane**, then click the tile. Reimporting identical bytes reuses the entry. The gallery keeps its own copy under `%LOCALAPPDATA%\Dunes\Gallery`. Removing a tile from your desktop leaves the package available in Installed.

![Installed widgets](installed.png)

The creator studio accepts a square, flattened PNG from Photoshop or another editor (up to 1024 px, 1 MiB) plus a JavaScript file up to 16 KiB. A .dunes file is UTF-8 JSON with version 1, name, art (base64 PNG), script (source) and fps (0 for minute updates, 1 or 15). Try the examples in `examples/community`. JavaScript runs inside embedded QuickJS via rquickjs. This is a language-level sandbox in the application process. It exposes no host file, network, shell or module bindings. Each frame uses a fresh context, an 8 MiB heap limit, a 16 ms interrupt budget and at most 128 commands. These limits reduce risk and cannot guarantee safety against malicious code. The website's previews run scripts in a sandboxed frame with its own origin, no network and a time limit. Native import verifies the first frame.

Define `function draw(w)` returning an array of drawing commands in a 180 by 180 square. Inputs include local hour, minute, second, t (Unix seconds), cpu (0–100), taps, x and y (last tap), dark, accent and title. Colors use #RRGGBB. Commands are `["text", string, centerX, centerY, size, color]`, `["dot", x, y, radius, color]`, `["line", x1, y1, x2, y2, width, color]` and `["rect", x, y, width, height, radius, color]`. The package is separate from the existing Rhai AI studio.

### Customize

Use the moon or sun button in the gallery header to switch themes. Right-click a widget for **Appearance and size** or choose it through **Desktop** or **Glass pane**. Set its theme, desktop size, animation and colors. The options depend on the widget. The glass pane uses a fixed grid. In the editor, use **Update preview** before saving if you want to check changes.

- Click an analog clock to rotate through classic, minimal and Roman faces. Select standard ticks, smooth sweeping hands or hide the second hand. Click a digital clock to change between 12- and 24-hour time. Optional seconds are in **Appearance**.
- Right-click Weather and choose **Set location**, enter a city such as `Paris, FR` or `Springfield, Illinois`, then save. Right-click again to change it. Click the body to cycle the overview, next hours, US AQI, wind and humidity. Wind, Sun path and Next hours use the same city unless you give them their own. Choose metric or imperial units from the style menu. The city goes to [Open-Meteo geocoding](https://open-meteo.com/en/docs/geocoding-api) and its coordinates to [weather](https://open-meteo.com/en/docs) and [air quality](https://open-meteo.com/en/docs/air-quality-api) endpoints when the tile is visible. Data from Open-Meteo, GeoNames and CAMS, with modeled air quality. Refreshes about every 15 minutes while visible. Missing AQI is shown as a dash. Review the service terms before commercial distribution.
- Try **Create** with `a dog running according to CPU speed`. CPU pup uses total processor utilization, independent of clock frequency. Click to pause or resume. Smooth motion runs at up to 25 frames per second and eco at up to 10. The dog, background and puzzles are original procedural drawings.

![New widgets in dark mode](dark.png)

### 67 built-in widgets and Custom studio

| Widget | Behavior |
| --- | --- |
| Clock, Digital clock | Windows local time, with a ticking second hand on the analog clock |
| Calendar | Today wears a red circle. Arrows or the wheel go through the months, a click on the title opens the months of a year and then the years. Click a day to pick it, and the moon or sun in the corner for dark or white. With a connected account, days with events carry a dot and the rectangle lists them. It returns to today after five minutes. |
| Timer, Stopwatch | Click to run or pause. Right-click to reset. A countdown plays the system notification sound when finished while Dunes is running. |
| World clock, Day progress | Local time alongside a fixed UTC offset in minutes, or the fraction of today that has elapsed |
| Reminders | Press **+** and type. Enter adds the task and stays ready for the next one, up to twelve. Click a task and it is crossed out, then leaves the list. |
| Notes | Edit text and colors locally. |
| Quote | A new quote every day, from the [ZenQuotes API](https://zenquotes.io/). Without a connection Dunes uses its own shelf of twelve. Write your own text to keep it fixed. |
| Sketchpad | Click to draw. Nine inks, three brushes, six papers, eraser and undo. The drawing becomes the widget. |
| Photos | Choose a local JPEG, PNG or BMP. Cancel the initial picker to use the built-in landscape. Click to show file details. Right-click to choose another image. |
| Battery, Memory | Windows power and physical memory readings |
| Weather, Next hours, Wind, Sun path | Live scenes for a city of your choice |
| Moon | Current phase. Click to look ahead day by day. |
| Flip clock, Orbit clock, Year | Falling split digits in seven colors (click to change, **Sky** follows the time of day), the real Solar System, and a dot for every day of the year |
| Now playing | Title, cover and controls for whatever Windows reports as playing. Read locally, only while visible. Four looks: vinyl, cassette, aura and spectrum. |
| Aquarium, Aurora, Lava lamp | Click the food tin and every fish comes to eat, then swims on. Click to change the northern lights or cycle eight lava colors. |
| Network | Current download and upload speed with a one-minute graph |
| CPU pup, CPU load | Animated runner and percent utilization |
| Storage, Uptime | Click to alternate free and used disk space or hours and days |
| Countdown, Tally, Hydration | Target date, configurable counting step, daily glass goal. Click left or right to subtract or add. |
| Breathe | Breathing animation with adjustable duration. Click to pause or resume. |
| Picture slide, Match pairs, Light grid, Dice | Slide 3 × 3 or 4 × 4 pieces or swap any two, over seven scenes or your own photo (each new game brings the next scene), find matching pictures, switch off lights by toggling neighbors, or roll a die. Use the eye to reveal the original landscape and tap it again to continue. Use the circular arrow to restart. |
| Stocks | Multiple symbols, exchange hours, intraday prices and daily percentage change |
| News | Picture, headline and source, styled like the player. Click to read the article in your browser, use the arrows for the next one. See [News](#news). |
| Messages | Texts from your phone through Windows Phone Link, and chats from apps such as WhatsApp or Telegram. See below. |
| Inbox, Agenda, Next meeting, Teams chats, WhatsApp | Your accounts on the desktop. Inbox, Agenda and Teams chats are tall cards that scroll and load more as you go. A click opens the message or event in the browser, the small arrow answers from the desktop. See [Accounts](#accounts). |
| Word clock, World cities, Day dial | The time in words, up to four cities with their daylight saving, and the whole day as one ring |
| Focus rounds | 25 minutes of work, a short break, and a long one after every fourth round. Click to start or pause. |
| Big days | Birthdays, trips and exams in order, with the days until each |
| Coffee tracker | Tap what you drank. It shows the caffeine still active, using a half-life of five hours, and when it falls low enough for sleep. A rule of thumb, not medical advice. |
| Spending, Bills, Habits | Press **+** and type "Lunch 13.50" or "Rent 900 1". Budgets, days until a payment, and streaks are worked out on your PC and stay there. |
| Invoice maker | Set the customer, add items, press **Save PDF**. The file lands in `Documents\Dunes invoices`. Check the tax rules of your country yourself. |
| Currency | The rate of two currencies and its last six weeks |
| PC rings | Processor, memory, storage and battery as four rings |
| Flight tracker, Planes overhead, Space station | Live positions. See [Web and travel](#web-and-travel). |
| GitHub, Project stars, YouTube, Latest videos, LinkedIn | Public numbers of a profile, project or channel. See [Web and travel](#web-and-travel). |
| Custom studio | Editable scripts for new interactive or animated widgets |

### Web and travel

These widgets ask public services, only while you can see them. None needs an account.

| Widget | You type | Asked service |
| --- | --- | --- |
| Flight tracker | A flight number such as LH400 | [adsbdb](https://www.adsbdb.com/) for the route, [adsb.lol](https://www.adsb.lol/) for the position |
| Planes overhead | A city | adsb.lol, with Open-Meteo for the city |
| Space station | Nothing | [wheretheiss.at](https://wheretheiss.at/) |
| GitHub, Project stars | A user name, or owner/project | GitHub, public pages only |
| YouTube, Latest videos | A channel's @name or link | YouTube's public feed |
| Currency | Two currency codes | [Frankfurter](https://frankfurter.dev/) |

A plane is only visible while volunteers receive its signal, so there are gaps over oceans. Some routes are missing or out of date. Do not plan a trip by it.

**Subscribers.** YouTube gives the exact figure only to people with their own free key for the YouTube Data API. Click the YouTube widget to paste one. It is encrypted with Windows for your user. Without a key the widget shows the latest video and its views.

**LinkedIn.** LinkedIn has no public way to read followers. You note the number down now and then, and the widget draws how it grows and opens your page.

### Watchlists

Press **+** on the widget and type a company, index, coin, currency or commodity. The panel opens beside the card and lists what you follow with its price. **+** adds, **×** removes and a click on a name shows it, up to 12. The **×** in the corner or Esc closes it. Click the widget for the next symbol and its left edge for the previous one. **Edit watchlist** in the right-click menu takes symbols separated by commas. The initial watchlist contains the NIFTY 50, SENSEX, Apple and S&P 500.

What you type in the search goes to the public Yahoo Finance search endpoint. The symbols on your list are sent to its chart endpoint when the widget or editor preview is active. While a market trades and the widget is in view, prices arrive over one encrypted connection to Yahoo's public stream and the card updates every second. It closes within seconds when nothing needs it. Minute bars are fetched at the opening bell and every five minutes to fill gaps (every 20 seconds for symbols the stream does not cover), and every 15 minutes while markets are closed. The line starts at the left edge with the opening bell, follows the session and reaches the right edge at the close, whose time is shown there. The dashed line is the previous close. Session labels compare your computer’s time with the provider’s regular session timestamps. They do not reflect trading halts. The quote time is shown in local time. When the newest price is more than two minutes old, the card shows **As of** and its time. Yahoo sends some exchanges about 15 minutes late, SENSEX among them. Missing or stale data is marked. The feed is unofficial and may be delayed, rate limited or unavailable. This is not a real-time trading feed. Check market data rights before redistribution.

### News

Without a topic the widget shows the news of the country set in Windows. Right-click and choose **Choose topic** for anything else, such as `cricket`, `technology` or your city. Every News widget can have its own.

Headlines come from Microsoft's Bing News RSS feed, which needs no account or key and states no request limit. Dunes shows up to ten stories, prefers those of the past day, and looks again every 15 minutes while a News widget is visible. The topic, or the name of your country, and your market (such as en-IN) are sent to www.bing.com. If Bing has nothing for your country, the [BBC News feed](https://feeds.bbci.co.uk/news/rss.xml) steps in. Pictures load only from these two services. Articles open only over HTTPS.

Microsoft allows this feed for personal, non-commercial use in a feed reader. Anything else needs its written permission. The BBC has [its own terms](https://www.bbc.co.uk/usingthebbc/terms-of-use/). Check both before you sell Dunes or a service built on it.

### Stacks

Drag a widget onto another of the same width and drop it when the card says **Drop to stack**. They now share one spot, up to ten. Roll the wheel over it to go through them. Right-click to take one out, split the stack, or use **Stack with** instead of dragging. Five minutes before a meeting the stack brings its **Next meeting** card to the front, and a timer that ends comes forward too. Only the card on top is drawn.

### Accounts

![Accounts page](accounts.png)

Open **Accounts** in the gallery, or press **Connect** on one of these widgets. The page follows along by itself: when you finish in the browser, the card turns to connected and the widgets fill.

![Mail, agenda, meeting, Teams and WhatsApp](people.png)

| Service | Dunes sees | You can |
| --- | --- | --- |
| Google | Sender, subject, date and labels of mail. Events of your main calendar | Answer a mail, join a Meet call |
| Outlook | Sender, subject and date of mail. Calendar events | Answer a mail, join a call |
| Teams (work or school) | Your recent chats and their last message | Send a chat message, open a call in Teams |
| WhatsApp | New messages and calls that Windows shows as notifications | Write to favorites, open their chat to call |

**Google and Microsoft need an app ID.** Each build needs its own registration, which is free and belongs to you.

- *Google:* create a project in [Google Cloud](https://console.cloud.google.com/projectcreate), enable the Gmail API and the Google Calendar API, set up the consent screen as **External** and add yourself as a test user. Create a client of type **Desktop app**, download its JSON, and select it with **Choose file** in Dunes. In testing mode Google ends the sign-in after seven days. Publishing the app avoids that, and Google shows an "unverified app" warning until it has reviewed it.
- *Microsoft:* register an app in [Microsoft Entra](https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade) for any organization and personal accounts, add the platform **Mobile and desktop** with `http://localhost`, copy the client ID and press **Paste ID**. Some organizations need an administrator to agree to Teams chats.

Builds can carry IDs through the environment variables `DUNES_GOOGLE_ID`, `DUNES_GOOGLE_SECRET` and `DUNES_MICROSOFT_ID` at compile time. `release.ps1` also reads them from a file named `.env` beside it, which Git ignores.

**WhatsApp** offers no sign-in to other apps for personal accounts. Dunes shows its Windows notifications, leaves those of other apps alone unless you also use **Messages**, and opens the installed WhatsApp with your text filled in. You press Send there. It cannot read older chats.

How sign-in is protected:

- It happens in your own browser, with PKCE, a random state and a listener on this PC only, open for one answer and five minutes at most. Dunes never sees your password.
- Keys are encrypted with Windows DPAPI for your user in `%LOCALAPPDATA%\Dunes\accounts.dat`. Other people on the PC cannot read them. A program that already runs as you could, as with any desktop app.
- Dunes talks only to fixed Google and Microsoft addresses over HTTPS and follows no redirects. Call links open only for Meet, Teams, Zoom, Webex and Whereby.
- Mail, events and chats stay in memory and are fetched only while a widget shows them. Drafts are lost when Dunes closes. WhatsApp favorites and their numbers are saved in the local layout file.
- **Disconnect** deletes the key and cancels it at Google. For Microsoft, also remove Dunes from the [apps with access](https://account.live.com/consent/Manage).

### Messages from your phone

1. Pair your phone in [Phone Link](https://support.microsoft.com/phone-link), and turn on message notifications there.
2. Add **Messages** and click **Connect**. If Windows asks whether Dunes may read notifications, choose Yes. You can change this later under **Settings → Privacy & security → Notifications**.

Windows gives an app all notifications or none. Dunes keeps only those from Phone Link and known chat apps and ignores the rest. Messages stay in memory while Dunes runs. They are never saved or sent. The widget shows messages that arrive as notifications. It cannot read older conversations or send replies. Click it to open Phone Link.

### Create a widget

![Custom script examples](studio.png)

1. Click **Create**. Choose OpenAI, Claude or Gemini and enter a request and your own API key. Or type the request in **Offline** and use **Copy AI instructions**. Send that text to your AI chat yourself, then paste its reply into **Paste AI**. Existing chat subscriptions work through this manual handoff. Offline commands alone cannot generate arbitrary scripts from prose.
2. Click **Build preview**. Dunes accepts a Rhai program beginning with `// Dunes: Name`, a fenced rhai code block or an existing widget JSON object. Try the preview with a click. Edit the code, select **Update preview**, and review **Appearance** before saving. Preview clicks do not change your saved widget.
3. To start without an AI provider, use **Start with this script** or paste the contents of [Meteor shower](../examples/meteor.rhai) or [Rally](../examples/score.rhai) into **Offline**. The first lets you move a comet and change wind. The second keeps score for two players, including a two-point win rule.
4. The offline command parser also recognizes simple patterns like `15 minute timer`, `clock #2979FF`, `reminders: Stretch|Walk|Read` and `note: {weekday} {time} | RAM {ram} | Battery {battery}`.

AI requests go directly to the chosen provider and include the request, widget instructions and an example. API keys are used per request and kept out of the layout. Provider pricing and data policies apply. Paid generation is unverified.

#### Scripting

The app is Rust and custom widgets use [Rhai](https://rhai.rs/), an embedded interpreter. Each frame draws onto a 180 × 180 logical canvas. Scaling is applied automatically. The host exposes drawing, time, CPU, RAM, battery, theme and tap input. It does not expose arbitrary file, network, process or native Windows calls. Do not run untrusted scripts. Operation, recursion, string, collection and shape limits are safeguards, not process isolation.

- Draw with `bg`, `fade`, `dot`, `rect`, `arc`, `line` and `label`. Colors accept #RRGGBB and #AARRGGBB.
- Use `t` for time in seconds, `x` and `y` during `clicked`, and `read(i)` and `put(i, value)` for 32 numeric memory slots. State is saved with the layout on clicks. Frame-only changes stay in memory until the layout is saved.
- Each script has a 16 KiB source limit, a 20,000-operation frame budget and a maximum of 256 drawing calls per frame. See [the creator instructions](../src/studio.rs) for the complete host interface.
- **Appearance** offers 1 fps, up to 30 fps or still motion for scripts. Desktop sizing ranges from 80% to 225%. Pane cards use fixed dimensions. The editor preview is scaled to fit and displays the desktop pixel dimensions.

![Appearance editor](appearance.png)

## Resource use and storage

An analog clock ticks once per second by default. Scenery moves at 20 to 30 frames per second on **Balanced**, up to 60 on **Fluid**, and not at all on **Still**. On battery power, scenery on the desktop drops to 20. Static widgets have no animation timer. Dials, photos and sprites are cached while something shows them and released afterwards.

Measured on the development PC (Ryzen 7 7840HS, 16 threads), as a share of one core while the widget is visible:

| Widgets | One core |
| --- | --- |
| Weather, aurora, stocks, lava, orbit | 2.7 to 3.3% |
| Next hours, wind, aquarium, water, sun, photos, CPU pup, breathe | 1.5 to 2.2% |
| Battery, moon, digital clock, uptime | about 1% |
| Clock, calendar, notes, games, mail, agenda, chats and other still widgets | about 0% |
| Weather, clock and stocks together | 4.5% (0.3% of the whole PC) |
| All 47 before News was added | 19% (1.2% of the whole PC) |
| The same 47 after five minutes without mouse or keyboard | 1.3% |
| Anything covered by a window, locked, or with the display off | 0% |

The load lasts as long as a moving widget is visible and ends with it. Starting costs about 50 ms of processor time. Memory is 16 MB when everything is covered, 32 MB for three widgets and 60 MB for all. `cargo test --release pace -- --ignored --nocapture` prints the cost of each widget. `soak` and `requests_leak` in its place look for handles and memory that are never given back.

Dunes checks window coverage and listens for window, session and display events. A covered widget skips drawing. A four-second fallback detects visibility changes missed by events. Timers persist absolute deadlines and can finish with the pane closed. The scheduler stops visual updates while locked or when the display is off. Windows sleep and power policy can delay alerts. Dunes does not wake the PC.

Positions, widget contents, timer state and local image paths are stored as plain JSON under `%LOCALAPPDATA%\Dunes\layout.json`. Drawings are in `Sketches` beside it. If that file is ever damaged, Dunes starts with what it can read and keeps the original as `layout-damaged.json`. No telemetry or advertising. **Start with Windows**, in the gallery sidebar and the tray menu, is on by default: it adds a `Dunes` value to your own `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` key, opens the widgets quietly at sign-in and is removed when you switch it off. Builds inside `target` never register themselves.

## Build and test

Use stable Rust with the MSVC toolchain, Visual Studio C++ Build Tools and the Windows SDK, including the resource compiler.

```powershell
cargo build --release --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

The executable is in `target\release\dunes.exe`. To give it to others, build it with `.\release.ps1` instead, which also writes `Dunes-Setup.exe`. Rust otherwise leaves the name of your user folder in it. Never share a build that carries your own `DUNES_GOOGLE_SECRET`, and never commit the JSON file from Google: `.gitignore` already leaves out such files. The `shots` test paints every widget, the gallery, the editor and the pane to `target/shots`. It also compares the planets with stored NASA Horizons positions. The films and pictures of this repository come from the app too: `cargo test --release film -- --ignored` paints them to `target/film` and needs ffmpeg. An optional live weather check runs with `cargo test --bin dunes weather::tests::live -- --ignored`. To exercise the app in an interactive Windows session, close Dunes first and run the following test. It opens a temporary gallery, uses a separate layout and reports process CPU time, working set and private commit for short intervals.

```powershell
cargo test --release --locked --test desktop -- --ignored --nocapture
```

## Draft limitations

- The glass pane belongs to Dunes. Integration with the [Windows Widgets Board](https://learn.microsoft.com/en-us/windows/apps/develop/widgets/) needs a packaged provider and a separate card renderer. The current executable does not install one or change Microsoft's feed.
- Desktop widgets attach as child windows to Explorer’s desktop icon view. This uses an implementation detail of the Windows shell. If that host is unavailable, Dunes falls back to bottom-positioned windows that Show Desktop can hide. Shell transitions, virtual desktops, translucent windows and mixed-DPI screens can affect positioning or visibility detection. The gallery chooses one scale at startup.
- The taskbar button is a child window of the Windows taskbar. A Windows update may affect it. The button appears on the main taskbar only.
- More templates, live feeds, full keyboard navigation, screen reader support, per-monitor sizing and signed distribution are future work. The program and its installer are unsigned.

## License

[MIT](../LICENSE)
