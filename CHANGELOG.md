# Changelog

Notable changes to Aven. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[semantic versioning](https://semver.org/).

## 1.0.8 - 2026-12-23

### Changed

- The download card in the sidebar says how far along and how long is left
  in fewer words ("12.4 / 62.9 MB · 18 sec"); the whole line shows when the
  pointer rests on it.

### Fixed

- Reader mode no longer brings back the adverts the blocker had hidden: it
  leaves out what the page itself does not show.
- The download card no longer cuts short why a download waits or failed, as it
  did in French for one waiting for a game to end.

## 1.0.7 - 2026-12-22

### Added

- Ask Aven can bring a tab you already have open to the front, and close
  tabs for you ("close my YouTube tabs"). It shows the exact list first and
  nothing closes before you approve it; a tab that moved to another page in
  the meantime stays open. Closed tabs can be reopened as usual.
- Aven asks whether to keep the password you just signed in with, in its own
  encrypted vault, and whether to update one that changed. Where you join a
  site it makes a strong password, fills it in and keeps it, and it fills the
  sign-ins you have when you stop at a field. "Never for this site" is one
  click, private windows are never asked about, and Settings, Vault turns it
  all off.
- Your addresses (Settings, Vault) fill a delivery form in one click, in the
  words each site uses. Bank cards are never read nor filled.
- Translate a page (menu, Translate Page) into your language with the AI you
  connected, as you scroll, and go back to the original in one click. Aven
  tells you who the text goes to and asks once; private windows and the bank,
  payment, health and public services it knows are never sent.
- The sidebar is yours to set (Settings, Appearance): expanded, kept as a
  rail of icons, or hidden until the pointer reaches the edge; its width; and
  whether it shows the player and the memory line. The rail now stays when it
  is chosen, and the shortcut goes back to the shape used last.
- Take a picture of a page (`Ctrl` `Shift` `X`): what you see, a part you
  draw, or the whole page to its end. Copy it, or save it to your download
  folder. A picture copied from a private window stays out of the clipboard
  history.
- Reader mode shows the article alone, without the ads and the menus, in the
  text size, width and colors you pick. Its button comes up in the address
  field on pages that read like an article, and read aloud follows it.
- Folders for your tabs: put a tab in one from its menu or by dropping it,
  name it, fold it away. "Close Duplicate Tabs" keeps one tab of each page
  and leaves the ones in use.
- During a game, downloads wait and go on by themselves after it, and
  notifications come once you are done. Each has its switch in Settings.
- Aven stops the pages that hold you ("your computer is infected"): the ones
  that take the screen, open message after message or undo Back. It gives the
  screen back and offers a way out. Pages are checked on your computer and
  nothing is sent; you can trust a site, or turn this off.
- Clean links: tracking tags (utm_, fbclid, gclid and the like) come out of
  an address before its page opens and when you copy a link. Pages never
  need them; the rest of the address stays as it was. On unless turned off
  (Settings, Privacy & security).
- Read aloud: the page in front read by a voice installed on the PC, from
  the page menu or a keyboard shortcut, with pause, resume and stop in the
  sidebar and a choice of speed (Settings, Keyboard & accessibility).
  Nothing is sent anywhere.
- Game by game: game mode keeps a list of the games it saw, and each can
  have its own behaviour (not a game, keep pages awake, or keep pages awake
  with Aven at full speed) and its own network limit (Settings,
  Performance). The list stays on the PC.
- A battery saver: on battery, hidden tabs pause after 10 seconds instead of
  30, Aven slows its processes while its window is not in front, and the
  interface stops its animations. The foot of the sidebar says when it is
  saving power. On unless turned off (Settings, Performance).
- Setups: save how Aven looks and is laid out under a name, switch between
  setups, and carry one to another machine as a file (Settings, Appearance).
  A setup changes appearance and layout only; a file from someone else
  cannot touch privacy, security, search or your data, and is saved rather
  than applied.
- Community setups: a gallery read from this repository when you open it,
  with six setups to start from. Sharing one is a pull request
  ([community/setups](community/setups/README.md)).
- A relay for encrypted sync and for working together, as a Cloudflare
  Worker with no dependencies ([relay](relay/README.md)). It stores and
  passes on only what it cannot read.
- Sync between your devices, with no account: appearance, setups, language
  and search engine, encrypted on the device with a key derived from a code
  you type on the other device (Settings, General). The relay never sees
  the code, the key or anything readable.
- A launch animation, the welcome screen's own: the name rises out of the night
  sky's dots, or the day's under a light theme, holds a moment, then gives way
  to the browser. It is drawn on a thread of its own, so the app starting
  behind it does not make it stutter. A click or a key skips it; it never plays
  with reduced motion or in game mode, and it can be turned off (Settings,
  Appearance).
- A [roadmap](ROADMAP.md).
- A [privacy page](PRIVACY.md) listing every connection Aven makes on its
  own, what it sends and how to turn it off, and a
  [code signing policy](docs/code-signing.md).
- The welcome screen at first launch says that Microsoft Defender SmartScreen
  sends the addresses of the sites you open to Microsoft, with a switch to
  turn it off. Chosen there, it applies from the first page.
- Each published installer comes with GitHub's attestation that this
  repository's release workflow built it: `gh attestation verify
  Aven-Windows-x64-setup.exe --repo OnelightCyber/Aven`.
- The release workflow can give the browser and its installer a Windows code
  signature through SignPath, each after an approver accepts it. Until
  SignPath is set up for the repository, releases are built as before.

### Changed

- Searching a long history no longer sorts every page ever visited first.
- Aven is back at full speed the moment you return to it from a game or
  another app, instead of up to three seconds later.
- Switching between spaces no longer takes the window's glass away and puts
  it back, and a page just loaded is left alone for a moment before its
  picture is taken for the tab switcher.
- A window with many tabs hands its list to the interface faster.
- The first page to load no longer freezes the window for a moment: the ring
  that turns around its icon was the cause, and is drawn like the icons now.
- Agents that run through Claude Code answer sooner: the run for the next
  step starts while Aven carries out the tools asked for, the answer is
  taken as soon as it is written, and the part of the conversation a step
  shares with the one before is read from the provider's cache.
- Aven opens faster: the interface reads every setting in one call at
  startup instead of one call a setting.
- The first opening of Appearance no longer waits for the graphics driver:
  the mode pictures are drawn without a blurred shadow or a slanted cut.
- The first page opens about a second sooner on Windows. With no page open,
  Aven now keeps its page engine ready, so the first page no longer waits
  for the engine to start and for Windows to finish looking for a proxy.
  Closing the last page still ends the engine and gives its memory back; a
  fresh one starts once it has gone. Save memory (Settings, Performance)
  turns this off.

### Fixed

- Importing passwords from a file never writes one sign-in over another: two
  services on one address with different ports, entries without an address
  and several passwords for one site are each kept, and a row without a
  password no longer empties the one you had.
- What you type in the launcher in a private window, or in one profile, no
  longer comes back in another.
- Refusing cookie banners leaves alone the pages where an app asks to use
  your account, which could be declined for you.
- A page reached through a quick redirection is in your history, and Back
  leaves a cleaned redirection instead of falling into it again.
- Closing the front half of a split view keeps the other half on screen.
- Read aloud keeps its controls when you look at another tab, and stops when
  another page is read instead.
- A tab whose volume is back to full stays at full on its next page.
- The home page opens over the settings or the history, not behind them.
- A tab playing sound is never archived.
- A column shown for a moment stays when you choose to keep it, the switches
  for one site cannot show a choice that was not saved, and a bookmark that
  could not be added says so.
- The Windows installer's pictures and the macOS disk image's background show
  Aven's name and its night sky.
- The README said Aven contacts no server. Microsoft Defender SmartScreen,
  on unless turned off, checks the sites you open with Microsoft, and sync
  goes through Aven's relay; both are now said, with the rest, in
  [PRIVACY.md](PRIVACY.md).
- The memory figure at the foot of the sidebar and in the task manager is
  now what Aven holds in memory, the figure Windows' Task Manager adds up
  for the same processes. It used to count everything Aven's processes had
  asked for, touched or not, and read well above what Windows showed.

### Security

- The WebView2 review of December 22 raises the security floor to
  158.0.4370.33 and the recommended version to 159.0.4402.72.

## 1.0.6 - 2026-11-20

### Changed

- The installer and the program's file properties name Aven alone. Where
  the code comes from stays in [NOTICE.md](NOTICE.md).
- The interface does less work each time something changes. Reduced motion
  and game mode cost nothing while they are off, the name on the new tab is
  one shape instead of several hundred, and opening a panel, a tab or a
  settings page no longer has styles checked again across the whole window.

### Fixed

- The repository's own checks pass again: tests still held values from
  before the code was renamed, and the page reader's boundary check did not
  know the two recipes of the agent's pointer.

## 1.0.5 - 2026-11-19

### Changed

- Aven starts again from a new code base under the MPL-2.0; where it comes
  from and who to credit is in [NOTICE.md](NOTICE.md). Everything is named
  Aven, with its own logo. Accounts and hosted models, which depended on
  servers Aven does not have, are off.
- A new window opens on the tabs you left, instead of a new tab.
- The window's minimize, maximize and close controls are drawn by Aven itself
  and stay inside the window, with pages placed below them.

### Added

**Privacy**

- A vault for sign-ins, notes and two-factor codes, encrypted on disk, with
  its key kept by Windows. It imports the CSV file another browser exports.
- Saved sign-ins filled from the site menu, only on the encrypted site each
  was saved for, and the sign-in typed on a page saved from the same menu.
- Copied passwords and codes stay out of Windows' clipboard history and
  leave the clipboard after 45 seconds.
- A deleted profile takes its vault and the vault's key with it.
- Cookie banners refused automatically when the site offers a refusal, except
  on the sites you leave out.
- Streamer mode, which blurs your e-mail and the vault's contents in the
  interface while you share your screen. It starts by itself while OBS,
  Streamlabs, XSplit or a similar program runs, and holds Aven's
  notifications back.

**Play**

- Game mode: when a game is in front, hidden tabs sleep and Aven runs at low
  priority.
- Limits on memory and processor use, and a network speed limit that applies
  while you play or all the time.
- A task manager that shows what each tab costs and puts a tab to sleep.
- Discord, Twitch, WhatsApp and Spotify in the tools menu, opened beside the
  page in a split.

**Install and update**

- The installer speaks your computer's language, among the thirteen Aven has,
  and so does Aven on its first launch.
- Aven updates itself from its own signed releases on GitHub. A release whose
  signature does not match the key built into the app is never installed. The
  check can be turned off in Settings.

**Pages**

- A dark theme forced on sites that only come in light, except on the sites
  you leave out.
- A volume for each tab, in the site menu.
- The window's size and place are remembered between launches.

**Agents**

- Ask Aven can be sent a picture of what the page shows, of the whole page or
  of your screen, with a model that takes pictures.
- Auto mode in Ask Aven: give it a mission and it searches the web, opens
  and reads pages and acts on them on its own, stopping only for a CAPTCHA,
  a sign-in, a payment or a step that sends, buys or deletes. When Ask Aven
  has a question the open pages do not answer, it looks it up itself.
- Ask Aven is one press away at the foot of the sidebar.
- When Ask Aven acts on a page, a pointer shows where it clicks and types,
  with "Aven is working" on the page. It closes cookie banners and boxes in
  its way by themselves; a CAPTCHA is left to you.
- An MCP server, off until you turn it on, that lets an agent on your computer
  list regular tabs, read a page, picture it and open a tab. It presses, types,
  chooses and ticks on a page only with your yes, asked in the sidebar for
  one action or for the site, and you can stop it at any time. It never sees
  private windows or password, card and code fields.
- Models of a Claude Code install on the same computer, through a local
  endpoint that answers only with its secret.

### Fixed

- Interface texts added for the vault, the task manager, game mode, the
  Claude Code subscription, skills, Windows privacy and site search were in
  English in every language but French; every language is now complete.
- The steps an agent takes were named in English whatever the language.
- A search box that suggests as you type, such as DuckDuckGo's, was read as
  a list, so an agent could not type into it.
- With a Claude Code model, the panel could show raw tool calls or a
  model's own corrections instead of its answer.
- Claude Code models were listed by their identifiers and given a smaller
  context than they read; they show their names and read 200,000 tokens.
- Game mode took any maximized window for a game when the taskbar hides
  itself, and put tabs to sleep while you worked.
- The model card's "own pace" label lay over the model's name, and seven
  components took a stylesheet utility's layout by mistake.
- The hint where kept tabs go took three lines in several languages, and
  the field to keep a site awake was too narrow to read.
- The tab volume showed a level the page had not taken.
- "Put to sleep" in the task manager did nothing.
- A web page covered the lower part of the window controls.
- The Time panel overflowed in some languages; several labels were not
  translated.

### Security

- The vault opens only for the profile the window browses as and never in
  a private window, and looking at a vault that holds nothing no longer
  makes a key in the Credential Manager.
- What the vault holds is wiped from memory once read, a password shown
  hides again after 30 seconds or when the window is put away, and
  generated passwords are drawn and shuffled without bias.
- Both local endpoints turn away a caller without their secret before
  reading what it sends; the MCP server takes 1 MiB per message at most.
- Turning the MCP server off ends its connections and takes back every
  yes given for a site; its address, which holds its secret, is copied out
  of the clipboard history as a password is.
- A label never names a site from what an address carries before an `@`,
  and a search engine's redirect is named by its destination only when
  every address it holds agrees.
- Microsoft announced on 17 November a WebView2 security fix still to
  come. WebView2 updates itself through Windows; the next release of Aven
  will require the fixed runtime.
- The oldest WebView2 runtime Aven treats as up to date is now
  157.0.4341.46, which fixes a flaw Microsoft lists as exploited in the wild.
- The local Claude Code endpoint answers only a caller that holds its secret,
  no longer runs tools that could read files, and keeps page text from posing
  as the person's own message.
- The vault is written to disk safely, keeps the previous version beside it,
  and is never given a new key over an existing file.
- Game mode no longer slows a program that is not Aven's.
