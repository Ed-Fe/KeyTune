# KeyTune Manual

KeyTune is a media player built to be used from the keyboard, with accessibility first. It works well with playlists, with folder browsing, and with picking up where you left off last time.

This project was developed with AI assistance, including GitHub Copilot, OpenAI Codex and Anthropic's Claude Code.

Here you will find the app's features and step-by-step instructions for the most common tasks. If you just want to start listening, read [Getting started](#getting-started) and [How to open media](#how-to-open-media). The rest is for reference.

## What KeyTune offers

- Audio and video playback controlled from the keyboard
- Playlists in tabs, with an independent playback queue
- Folder explorer next to the tabs
- Search in the current playlist or folder, with navigation between results
- Smart library: global search, favorites, ratings, history and per-file resume
- Sleep timer with preset durations or a pause at the end of the track
- Chapters, bookmarks and A-B repeat inside a track, for audiobooks, podcasts, videos and practice
- Equalizer for all tabs or just for one, with presets and your own presets
- Lyrics panel with automatic search and synced lyrics that follow the song
- KeyTube tab, with YouTube Music and YouTube (`Ctrl+Shift+Y`)
- YouTube live broadcasts, with audio and optional video
- Online radio from all over the world (`Ctrl+Shift+N`)
- Podcasts, with search in Apple's directory, subscriptions and resume (`Ctrl+Shift+P`)
- Download of YouTube songs and videos (`Ctrl+Shift+B`)
- Audio and video conversion between formats (`Ctrl+Shift+K`)
- Tag editor: title, artist, album, track number and cover, for one file or several (`Ctrl+I`)
- ReplayGain, which plays each track at the volume stored in its tags
- AutoDJ, which mixes the tracks of the playlist
- Plugins and marketplace
- Restoring what was open in the last session
- Announcements for screen readers

## Getting started

1. Download the latest `KeyTune-Setup.exe` from the [releases](https://github.com/ed-fe/KeyTune/releases) page.
2. Run the installer and follow the steps. On the additional tasks page you can create a desktop shortcut and choose which audio, video and playlist formats to associate with KeyTune. All of this is optional and unchecked by default. Associating a format makes **Open with KeyTune** available in File Explorer. For associated audio and video formats, **Add to KeyTune playlist** appears even when another player is the default. For it to open those files on its own, you still need to set it as the default in the Windows settings.
3. From then on, when a new version is available, KeyTune shows what's new and asks for confirmation before downloading and installing (see [Updates](#updates)).

KeyTune plays media through the MPV runtime, and the installer already includes it. If the player opens but plays nothing, see [Troubleshooting](#troubleshooting).

To run it without an installer, see [Portable version](#portable-version).

## Portable version

`KeyTune-Portable.zip` is KeyTune without an installer. Extract the zip to a folder or a USB drive and open `KeyTune.exe`. The `portable.ini` file in that same folder, even if empty, turns portable mode on. Without it, KeyTune stores its data in Windows, like the installed version.

Settings, the session, the library, logs, plugins, the YouTube account and downloaded resources stay in the `data` folder, next to the executable. Deleting `data` starts over. If you take the whole folder to another computer, that data goes with it.

If the portable folder is read-only, KeyTune warns you on startup and stores its data on this computer in `%APPDATA%\KeyTune`. Each portable folder opens in its own instance, even while the installed version is running.

To update, use **Help > Check for updates**. KeyTune checks that `KeyTune-Portable.zip` is intact and contains the executable before closing. `KeyTuneUpdater.exe` replaces the program files, preserves `portable.ini` and `data`, and reopens KeyTune. If replacement fails, the updater tries to restore the previous files and reopen the old version. If a file cannot be restored, the updater shows where it kept the backup in `data`. The log is at `data/portable-update.log`.

Portable mode does not register KeyTune as the default player on its own. If you ask for that in **Settings > Preferences > General > File association**, with **Register as default player** or **Unregister associations**, KeyTune warns that the option writes to this computer's Windows. File associations registered by the portable copy are separate from those of the installed version. Global shortcuts and the Windows media controls keep working.

## Interface

The first time you open it, the window shows an empty playlist tab. It has these areas:

- **Menu bar**, at the top: **File**, **Playback**, **View**, **Library**, **Tabs**, **Settings** and **Help**.
- **Tab area**, which takes up most of the window. Each tab is a playlist (see [Playlists, folders and tabs](#playlists-folders-and-tabs)) and is split into two parts side by side: on the left, the item browser, which is the playlist list; on the right, the player area. For a video, the player area shows the video frame. For audio, or with nothing loaded, it shows a help text in large print with the most-used shortcuts. `Alt+Enter`, or **View > Full-screen video**, leaves only the player area, filling the screen; `Alt+Enter` or `Esc` go back.
- **Folder explorer**, to the left of the tabs when opened with `Ctrl+E`. It shows the folders and media files on the computer (see [Folder explorer](#folder-explorer)).
- **Time panel**, below the tabs: elapsed time, duration, progress bar and a summary of the main shortcuts.
- **Status bar**, along the bottom edge: the result of the last action.

`Tab` or `Ctrl+B` switch focus between the item browser and the player (with the explorer open, `Tab` goes through it too). `F1`, at any time, opens the quick shortcuts help.

In Preferences and in the dialogs, each field's label has an underlined letter: `Alt` plus that letter moves the focus straight to the field, without going through the others with `Tab`.

## How to open media

There are three ways to put media into KeyTune: open, paste and use the folder explorer. All three work the same way: what comes in goes to the **current playlist** and starts playing. The exception is `Enter` on a file in the folder explorer, which plays the file without adding it to the playlist, in the **Outside the playlist** tab (see [Folder explorer](#folder-explorer)). The same goes for a file opened from Windows File Explorer. With `Shift`, it goes in **without playing**, at the end of the list, and whatever was playing keeps playing.

| To | Playing | Without playing |
| --- | --- | --- |
| Choose files | `Ctrl+O` (**File > Open...**) | `Ctrl+Shift+O` (**File > Open without playing...**) |
| Paste from the clipboard | `Ctrl+V` | `Ctrl+Shift+V` |
| Use the folder explorer | `Enter` | `Shift+Enter` |

- A `.m3u` or `.m3u8` file opened with `Ctrl+O` becomes a playlist.
- `Ctrl+V` accepts links, paths as text, and files or folders copied in Windows File Explorer. From a folder, all the media come in, including those in subfolders. YouTube Music playlist links are recognized by the `list=` parameter and opened as the complete playlist.

To start a separate list, create a new playlist with `Ctrl+T` and open or paste into it. To open a link, copy it and use `Ctrl+V`.

Formats supported directly:

- Audio: `.mp3`, `.wav`, `.flac`, `.aac`, `.ogg`, `.oga`, `.m4a`, `.opus`, `.wma`, `.aiff`, `.aif`, `.ac3`, `.mka`, `.wv`, `.ape`.
- Video: `.mp4`, `.m4v`, `.mkv`, `.avi`, `.mov`, `.webm`, `.flv`, `.wmv`, `.mpg`, `.mpeg`, `.3gp`, `.ts`, `.m2ts`, `.mts`, `.ogv`.

**File > Recent** keeps, in separate lists, the last files, folders and playlists you used.

### Listening to a file straight from Windows File Explorer

With KeyTune set as the default player, `Enter` on an audio file in File Explorer opens the **quick player**: a small window that plays the file right away, without loading tabs, playlists or the previous session.

1. In File Explorer, select the file and press `Enter`.
2. Listen. The screen reader announces the file name in the window title.
3. Press `Esc` or `Alt+F4` to close.

`Enter` on another file, with the quick player open, replaces what is playing with the new file, in the same window. Focus stays in File Explorer, and KeyTune announces nothing: you hear the new file start.

In the context menu of an associated audio or video file (`Shift+F10` in File Explorer), choose **Add to KeyTune playlist**. The option appears even when another player is the default. With KeyTune open, the selected files go to the end of the playlist, the same way as `Ctrl+Shift+V`: the music keeps playing, the tab does not change and the window does not come to the front. You can select several at once, and the screen reader says how many went in. If KeyTune is closed, the files open as they do with **Open with KeyTune**.

| Action | Shortcut |
| --- | --- |
| Play or pause | `Space` |
| Seek back or forward | `Left arrow` / `Right arrow` |
| Seek back or forward 1 minute | `Shift+Left arrow` / `Shift+Right arrow` |
| Volume | `Up arrow` / `Down arrow` |
| Go to the start or the end | `Home` / `End` |
| Speed | `]` faster, `[` slower, `\` back to normal |
| Hear the time, the volume or the status | `T` / `V` / `S` |
| Continue in the full KeyTune | `Ctrl+Enter` (or the **Continue in the full KeyTune** button) |
| Close | `Esc` or `Alt+F4` |

The keys and the announcements are the same as in the main window's player: changing the volume or seeking says nothing, and `V` and `T` tell you the volume and the time when you want them.

`Ctrl+Enter` opens the main window and takes the media to a new playlist. The sound is not interrupted: the media keeps playing from where it was, at the same volume and speed, while the tabs of the last session come back. Opening KeyTune from the Start menu while the quick player is open does the same.

The quick player saves nothing: the file does not enter the recent files, the history or the session, and a volume changed in it lasts only until you close it or continue in the full KeyTune, which keeps it. It starts with the volume of the last session, or with the default volume if the session is not restored.

These open straight in the main window, as before: `.m3u` and `.m3u8` playlists, videos when video output is on, and any file when the full KeyTune is already open. With the full KeyTune open, the file plays in the **Outside the playlist** tab, the same one used by `Enter` in the folder explorer: it is replaced on each file opened, playback stops when the file ends and your playlists stay as they are. To gather files in a playlist, use **Add to KeyTune playlist**. For the file to go into the current playlist, as before, uncheck **Play opened files without adding them to the playlist** in `Ctrl+,` > **Playback**. To always use the main window, uncheck **Use the quick player when opening files from Windows** in `Ctrl+,` > **General**.

## Playback

### Playback shortcuts

| Key | What it does |
| --- | --- |
| `Space` | Play or pause |
| `Enter` | With focus on the player, play the playlist of the tab on screen, from where it stopped |
| `Left arrow` / `Right arrow` | Rewind or fast-forward the media (the step is in **Preferences > Playback**) |
| `Shift+Left arrow` / `Shift+Right arrow` | Rewind or fast-forward 1 minute |
| `Home` / `End` | Go to the start or the end of the media |
| `Page Up` / `Page Down` | Previous or next chapter, when the media has chapters |
| `Ctrl+Alt+P` | Chapter list of the current media |
| `Ctrl+M` | Create a bookmark at the current position |
| `Shift+Page Up` / `Shift+Page Down` | Previous or next bookmark |
| `Ctrl+Alt+M` | Bookmark list of the current media |
| `L` | A-B repeat: mark the start of the section, then the end, then turn it off |
| `Shift+L` | Repeat from the current bookmark to the next one |
| `Up arrow` / `Down arrow` | Raise or lower the monitoring volume when enabled, or the playback volume |
| Unassigned | **Raise broadcast volume** / **Lower broadcast volume**, while monitoring is enabled |
| `Ctrl+.` | Stop |
| `Ctrl+PageUp` / `Ctrl+PageDown` | Previous or next track |
| `Alt+Left arrow` / `Alt+Right arrow` | The same, as an alternative |
| `Alt+Up arrow` / `Alt+Down arrow` | Move the current item up or down in the playlist |
| `Alt+Home` / `Alt+End` | Go to the first or the last item of the playlist |
| `E` | Toggle shuffle |
| `R` | Toggle repeat mode |
| `]` / `[` | Raise or lower the speed |
| `\` | Back to normal speed |
| `Shift+]` / `Shift+[` | Raise or lower the pitch, in semitones |
| `Shift+\` | Back to the original pitch |
| `Ctrl+Alt+S` | Save a copy of the current media with the pitch, speed and effects that are on |
| `Alt+D` | Choose the audio output |
| `Ctrl+Alt+L` | Show or hide the lyrics panel |
| `Ctrl+Alt+V` | Turn video output on or off |
| `Ctrl+Alt+G` | Speak or stop speaking subtitles of a local file |
| `Alt+Enter` | Full-screen video (`Esc` also exits) |
| `Ctrl+Shift+F` | Put the selected item in the queue |
| `Ctrl+Shift+Q` | Manage the queue |
| `Ctrl+Shift+D` | Configure the sleep timer |
| `T`, `V`, `S` | Announce the time, the volume and the status |

The shortcuts for YouTube Music, download, convert and tag editing are in [KeyTube](#keytube-youtube-and-youtube-music), [Download from the internet](#download-from-the-internet), [Convert media](#convert-media) and [Edit tags](#edit-tags).

`Ctrl+W` closes the active tab. `Ctrl+Shift+W` closes, or unloads, only the current media.

### Listen on headphones while broadcasting

On Windows, KeyTune can copy the sound from the main output to another device. The copy includes audio from other apps that use the same Windows output and reaches the headphones with a small delay. The feature is off by default and works in the main window.

1. Press `Ctrl+,` (or open **Settings > Preferences**) and go to the **Playback** tab.
2. Under **Audio device**, choose the sound card that feeds RadioBOSS.
3. In the **Monitoring output** group, check **Enable monitoring**.
4. Under **Monitoring device**, choose headphones or speakers on another Windows output.
5. Adjust **Monitoring volume** and **Broadcast volume**. The broadcast volume starts at 100%.
6. Press **Save**.

The volume keys, including the global shortcuts `Ctrl+Alt+Shift+Up arrow` and `Ctrl+Alt+Shift+Down arrow`, now adjust the headphones. Monitoring notices follow the **Playback** category in **Notices that speak**. `V` and `S` speak both volume levels. To adjust the level feeding RadioBOSS from the keyboard, assign keys to **Raise broadcast volume** and **Lower broadcast volume** in [Customizing the keyboard](#customizing-the-keyboard).

If the headphones disconnect, KeyTune alerts you and the broadcast continues. To return the arrow keys to the main output, uncheck **Enable monitoring** and save. KeyTune announces the volume restored to that output.

### Playback queue

The queue defines what plays after the current track, regardless of the order of the playlist you are looking at. It always belongs to the playlist that is playing.

`Ctrl+Shift+F` (or **Playback > Play queue > Add to playback queue**) puts an item in the queue or takes it out. `Ctrl+Shift+Q` (or **Playback > Play queue > Manage playback queue**) shows the queue and lets you remove, reorder or clear it.

### Sleep timer

The sleep timer pauses playback after an agreed time, good for listening to something before falling asleep. It **pauses** instead of stopping: the position is kept and `Space` continues from where it stopped.

Open it with `Ctrl+Shift+D` or **Playback > Sleep timer**. The options:

- **Preset durations**: 5, 10, 15, 30, 45, 60, 90 or 120 minutes, right in the submenu.
- **Custom time**: from 1 to 720 minutes, in the settings box.
- **At the end of the current track**: playback ends when the track finishes, without advancing, repeating or pulling in related content. Does not apply to live broadcasts.
- **Do not use a timer**: cancels the schedule.

The submenu also has **Time remaining** and **Cancel timer**. The player warns you when 5 minutes are left and when 1 minute is left.

### Lyrics

`Ctrl+Alt+L`, or the **Lyrics** box in the time panel, shows or hides the lyrics panel. When the track changes, KeyTune looks for the lyrics on its own, first on LRCLIB and then on YouTube Music. On LRCLIB, the search uses the artist, the title and the length of the track, which helps find the right version of the song; video title decorations such as *(Official Video)* are left out.

When LRCLIB has synced lyrics, the panel header says *LRCLIB, synced* and the lyrics follow the song:

- **Current line**, right below the lyrics, shows the part that is playing.
- While focus is outside the lyrics field, the cursor moves on its own to the line that is playing, and when you open the panel you land right on it. While you read with the arrows, the cursor stays where you left it.
- **Read the current line aloud** (`Alt+U`) makes the screen reader speak each line as it starts. The option is saved, and it only speaks while the panel is open and accessibility announcements are on.

Without synced lyrics, the panel shows the plain lyrics, from LRCLIB or YouTube Music, and **Current line** says that the lyrics do not follow the song.

Without internet, the panel says it could not look up the lyrics. KeyTune tries again when you reopen the panel with `Ctrl+Alt+L`.

In the lyrics field, `Down Arrow` on the last line goes to **Read the current line aloud** and from there to the **Copy full lyrics** button (`Alt+C`), which copies the text to the clipboard; `Up Arrow` goes back. `Esc` closes the panel from any of them.

### Chapters

M4B audiobooks, MP3 podcasts and many videos split the media into chapters. `Page Up` and `Page Down` (or **Playback > Chapters, bookmarks and A-B repeat**) go to the previous or the next chapter, and KeyTune says the chapter's name and position, like "Interview, chapter 3 of 8". After 3 seconds into a chapter, `Page Up` goes back to its start; pressed right at the start, it goes to the one before. These keys work with focus on the player; in a list of items, `Page Up` and `Page Down` still scroll the list, and the same goes for bookmarks with `Shift`.

`Ctrl+Alt+P` (or **View chapters of the current media...**) opens the list with the name and start of each chapter, already on the chapter that is playing. `Enter` goes straight to the chosen one.

While the media plays, KeyTune says the name of each chapter that starts. This announcement has its own category in **Announcements that speak**, **Chapter that started during playback**, so you can turn off just that one.

Chapters come from the file itself: M4B and M4A, MP3 with chapters, MKV, OGG and whatever else MPV reads. For YouTube videos with no chapters in the file, KeyTune gets the ones on the video page. With the YouTube.js resolver on, this happens on its own when the video starts; without it, only when you ask, because it is slower, and KeyTune says "Loading the chapters" until it finishes. Live broadcasts have no chapters.

### Bookmarks

A bookmark keeps a point in the track for you to come back to later: the audiobook page where you stopped, the interview question, the passage to study.

- `Ctrl+M` (or **Playback > Chapters, bookmarks and A-B repeat > Create bookmark at current position**) creates a bookmark where the media is. Within 1 second of an existing bookmark, KeyTune tells you and does not create another.
- `Shift+Page Down` and `Shift+Page Up` go to the next and the previous bookmark, and KeyTune says its name and time.
- `Ctrl+Alt+M` (or **View all bookmarks...**) opens the bookmark list of the current media. There, `Enter` or **Go to bookmark** goes to the chosen one, **New bookmark here** creates one at the current position, **Rename...** (or `F2`) gives it a name and **Delete** (or `Delete`) removes it.

Without a name, a bookmark is called "Bookmark 1", "Bookmark 2" and so on, by its order in the track. To go back to the automatic name, rename it with the field empty.

Bookmarks are saved in the `bookmarks.json` file, in KeyTune's data folder, for each file or link. The ones of a YouTube video work for any link to the same video, including on YouTube Music. A file that is moved or renamed loses its bookmarks. Live broadcasts don't take bookmarks.

### A-B repeat

A-B repeat plays a section of the track over and over until you turn it off: the chorus to learn the lyrics, the solo to work out on your instrument, a sentence from a language course. The key is `L`, with focus on the player, and the same commands are in **Playback > Chapters, bookmarks and A-B repeat**.

1. At the start of the section, press `L`. KeyTune says the position and asks for the end.
2. At the end of the section, press `L` again. The media goes back to the start of the section and keeps repeating it.
3. To turn it off, press `L` once more (or **Turn off A-B repeat**). The media keeps playing from there.

The section must be at least half a second long. If you mark the end before the start, KeyTune swaps them.

With bookmarks, `Shift+L` (or **Repeat between bookmarks**) repeats from the bookmark the media is at to the next one. Before the first bookmark, it repeats from the start of the track to it. See [Bookmarks](#bookmarks).

- While the section repeats, the track never reaches its end: the next one doesn't start, and neither the crossfade nor AutoDJ kicks in.
- Changing tracks turns the repeat off and forgets the marked start.
- `S` (announce status) says the section that is repeating, or the start already marked.
- Live broadcasts don't take A-B repeat.

## Playlists, folders and tabs

Each playlist lives in a tab, which helps separate contexts: a list to listen to now, an organized collection, one for tests. The tab on screen decides what shows in the item browser.

Switching tabs does not touch what is playing: you can walk through the playlists, or create a new one with `Ctrl+T`, without interrupting the music. A playlist only takes over playback when you play something in it.

- `Enter` on an item plays that item, and its playlist becomes the one that plays.
- Each playlist keeps the track and the position where it stopped. `Enter` on that track, in a playlist that is not the one playing, resumes from that point instead of starting over.
- `Space`, the seek and volume arrows, **Next** and **Previous** always act on what is playing, whatever tab is on screen. If nothing is loaded, `Space` resumes the playlist on screen.
- `Enter`, with focus on the player, hands playback to the playlist on screen: it plays again from where it had stopped, and the one that was playing keeps its position.
- Shuffle and repeat also apply to the playlist that is playing. If nothing is loaded, they apply to the playlist on screen. Repeat mode has four options: off, repeat the current track, repeat the playlist and **Play this track only**, which plays the current track or video to the end and stops. With **Autoplay** off (Preferences, or the Playback menu), what you choose plays to the end and stops, without playing the next one.
- The window title and the status (`S`) tell what is playing. `S` also names the tab on screen when it is another one.

### Tab and item shortcuts

- `Ctrl+T`: new playlist tab
- `Ctrl+W`: close the current tab
- `Ctrl+Tab` / `Ctrl+Shift+Tab`: next tab or previous tab
- `Ctrl+Shift+E`: equalizer
- `Ctrl+Alt+.` and `Ctrl+Alt+,`: next and previous equalizer preset, like turning the dial
- `Ctrl+C`: copy the selection as text and, for files on the computer, also as files. You can paste into another playlist, into a text field or into Windows Explorer
- `Ctrl+Shift+C`: copy the link or the path of the current media (in the folder explorer, the path of the selection)
- `Ctrl+Shift+S`: save the current playlist
- `Ctrl+B`: switch focus between the item browser and the player
- `Ctrl+F`: find an item in the current playlist or folder
- `Ctrl+G`: search the whole library
- `Ctrl+D`: favorite or unfavorite the selection
- `Ctrl+0` to `Ctrl+5`: rate the selection from zero to five stars
- `Ctrl+Shift+H`: playback history
- `Ctrl+Shift+R`: continue listening to what was left halfway
- `F3` / `Shift+F3`: next or previous search result

### Item browser

The browser sits on the left of each tab and lists the playlist items. What is playing has `▶` at the start of the line.

- `Enter`: plays the selected item.
- `Delete`: takes the item out of the playlist.
- `Shift+F10`: opens the context menu of the item or the selection. Besides copy, paste (playing or not) and remove, the menu brings the YouTube actions when the selection has items from that source: **Like**, **Dislike**, **View details**, **View comments** and **Add to YouTube Music playlist...**. When the tab is one of your YouTube Music playlists, **Remove from YouTube Music playlist** also appears. See [Manage YouTube Music playlists](#manage-youtube-music-playlists).
- `Tab` or `Esc`: gives focus back to the player.

### How lists work

The folder explorer, KeyTube, online radio and podcasts navigate the same way: you go into items, see what is inside and go back. The keys are the same in all of them.

- `Enter`: goes into the item when it holds other items (a folder, a channel, an artist, a country) and **plays** when it plays (a file, a track, a video, a radio station). Albums and playlists go whole into the current playlist.
- `Shift+Enter`: adds to the current playlist **without playing**.
- `Right arrow`: shows what is inside the item, in the same list, even when `Enter` would play.
- `Backspace`: goes back to the previous list, with the selection on the item you had opened. In KeyTube, online radio and podcasts, `Left arrow` and `Alt+Left arrow` also go back.
- `Down arrow` or `Page Down` on the last item: loads more, in KeyTube, online radio and podcasts.
- Letters: jump to the item that starts with them.
- `Shift+F10`, the Applications key or the right mouse button: open the item's actions menu.
- Multiple selection: `Shift+arrows` select a range and `Ctrl+arrows` move focus without changing the selection. `Ctrl+Space` selects or deselects the item in focus (in the explorer, `Ctrl+Space` opens sorting).

### Folder explorer

`Ctrl+E` (or **File > Folder Explorer**) opens, to the left of the tabs, the list of folders and media files on the computer. It does not take up a tab: it sits next to any playlist and is meant for building it little by little, without interrupting what is playing. With focus on it, `Ctrl+E` closes the list; with focus elsewhere, it moves focus to it.

It starts at **This PC**, with the Music, Videos, Downloads, Desktop and Documents folders and the disk drives. The folder where you stopped and the chosen sort order are kept for the next time you open it, and the folders from **File > Recent > Recent folders** also open here.

In addition to the keys in [How lists work](#how-lists-work):

- `Enter` goes into the folder or plays the file. The file plays in the **Outside the playlist** tab, without going into the current playlist: each `Enter` replaces that tab with the new file, so when it ends playback stops instead of going on through the ones you heard before. The visible tab and the focus stay in the explorer. With video output on, a video goes into the current playlist, as before, so the picture shows. `Ctrl+Shift+W` closes the file playing in **Outside the playlist** without touching the visible playlist. If you change the **Outside the playlist** tab (add, remove or load something else into it), it becomes a regular playlist and the next `Enter` creates another one.
- `Shift+Enter` puts the file, or all the media in a folder, including those in subfolders, at the end of the current playlist, without playing. To build a playlist from the explorer, use `Shift+Enter`. If you prefer `Enter` to add the file to the current playlist and play it, as before, uncheck **Play opened files without adding them to the playlist** in `Ctrl+,` > **Playback**.
- `Ctrl+Shift+F` adds the selection to the queue, `Ctrl+Shift+K` converts the selected files (see [Convert media](#convert-media)) and `Ctrl+I` edits their tags (see [Edit tags](#edit-tags)).
- `Backspace` goes up to the parent folder.
- `Ctrl+C` copies the selected files or folders, to paste into a playlist or into Windows Explorer. `Ctrl+Shift+C` copies the paths as text.
- `Ctrl+Space` opens the sort menu: by name, date modified, date created, type or size, in ascending or descending order.
- `F5` refreshes the folder.
- `Shift+F10` opens the menu with all the actions: **Play now**, **Add to playlist without playing**, **Add to playback queue**, **Open in new playlist**, **Add the whole current folder to the playlist**, **Convert...**, **Edit tags...**, **Index folder in the library**, **Copy**, **Copy path**, **Show in Windows File Explorer**, sorting, **Refresh** and **Close explorer**.
- `Esc` gives focus back to where it was before you opened the explorer.

### Finding items

**Quick typing.** In the playlist and in the explorer, typing letters or numbers moves the selection to the first item whose name starts with what you typed. The search ignores accents and letter case. After one second without typing, the next letter starts a new search.

**Full search.** For long lists, use `Ctrl+F` (or **View > Find item...**), which finds the text in **any part** of the name, not just at the start.

- `Ctrl+F` opens the **Find item** box. Type the text and confirm with `Enter` or with the **Find** button.
- `F3` goes to the next result and `Shift+F3` to the previous one. The **View** menu has the same commands.
- The search goes through the items of the active tab: playlists, folders and KeyTube lists.
- `F3` repeats the last search without opening the box. If there has been no search yet, it opens the box.

## Download and convert

### Download from the internet

`Ctrl+Shift+B` downloads songs and videos from YouTube, YouTube Music and other sites that KeyTune plays. It follows the same rule as `Ctrl+Shift+K` (convert): with focus on a list (the playlist or the KeyTube results), it downloads the **selection**; with focus on the player, it downloads the **current media**. The same commands are in **File > Download from the internet**: **Download current media**, **Download selection** and **Download whole playlist**. The download uses `yt-dlp`, the same tool that already plays this media, and it happens in the background: playback continues normally.

1. Select what you want to download, or leave focus on the player to download the current media.
2. Press `Ctrl+Shift+B`.
3. In the dialog, choose **Audio** or **Video**, the quality, the sample rate (only for converted audio) and the folder. Your last choice becomes the default in Preferences.
4. Confirm.

Things worth knowing:

- **No dialog.** Uncheck **Always show this dialog when downloading** so the next downloads start right away, with the options from the **Download** tab in Preferences.
- **Quality not available.** If the chosen quality does not exist for that media, KeyTune downloads the original quality and tells you.
- **File name.** In the download dialog, select **Number in playlist order** to put the original position at the start of the name, as in `01 - Artist - Song.mp3`. This is selected by default for a whole playlist. To rearrange the fields, select **Customize file name** and use **Insert field** or enter a template such as `{number} - {title}`. Check the **Preview** before downloading. KeyTune adds the extension for the final format. With both options off, the file gets the same name KeyTune shows for the track (`Artist — Title.mp3`). A download never replaces a file that is already in the folder: if the name exists, the new one gets " (2)", " (3)" and so on.
- **Progress.** Press `Ctrl+Shift+B` again during a download to hear the progress or cancel.
- **FFmpeg.** Converting the audio (MP3, FLAC, M4A from a site that doesn't have it ready, or another sample rate) and downloading high-resolution video require FFmpeg. If it isn't found, KeyTune asks whether it can download it (about 90 MB). If you refuse, the download continues in the original quality, without conversion. An FFmpeg already installed on the system is also used.

**Several items at once.** **Download selection** downloads the selected items, and **Download whole playlist** downloads all the items in the tab into a subfolder named after the playlist. Both are in **File > Download from the internet** and in the list's context menu. KeyTune asks for confirmation before starting.

Items are downloaded three at a time, with the same options, and the status bar shows the position in the queue. At the end, the player summarizes how many succeeded and how many failed, and `Ctrl+Shift+B` tells you the position and lets you cancel. An item that fails does not interrupt the others, and KeyTune offers a list with each failure and its reason, with the **Copy list** button.

**Other sites.** An address from another site that KeyTune plays can also be downloaded, and so can a direct link to an audio or video file. Radios and live broadcasts are left out, because they never end. If the address is a list, only the first item is downloaded. The YouTube account is not used on other sites.

### Convert media

KeyTune converts audio and video files from your computer without leaving the player. `Ctrl+Shift+K` follows the same rule as `Ctrl+Shift+B`: with focus on a list (the playlist or the folder explorer), it converts the **selection**; with focus on the player, it converts the **current media**. The same commands are in **File > Convert** (**Convert current media** and **Convert selection**) and in the lists' context menu.

KeyTune asks what to do and shows only the options that suit the file type:

- **Audio to video**: creates a video from the audio, with a still image. Choose MP4, MKV or WebM and the resolution (480p, 720p or 1080p). If the audio has embedded album art, it becomes the image; without art, the background is black.
- **Video to audio**: extracts the sound from the video to MP3, M4A (AAC), OGG (Vorbis), Opus, FLAC or WAV.
- **Audio to another audio format**: converts between MP3, M4A (AAC), OGG (Vorbis), Opus, FLAC and WAV. Cover art and track information come along when converting to MP3, M4A and FLAC.
- **Video to another video format**: changes only the format (MP4, MKV, WebM, AVI or MOV). Tracks that are compatible with the new format are copied without re-encoding, which is fast and loses no quality; incompatible ones are re-encoded. Subtitles are only kept in MKV.

In the dialog, besides the format, you set:

- the quality of lossy formats (128, 192, 256 or 320 kbps);
- the sample rate (original, 44100 or 48000 Hz; Opus always uses 48000 Hz);
- where to save: **Same folder as the original file** (the default) or **Another folder**, which enables the folder field and the **Choose folder** button.

The dialog remembers your last choices. The original file is never changed or overwritten: if a file with the same name already exists, the new one gets " (1)", " (2)" and so on.

**Several files.** Select them in the playlist or in the explorer and press `Ctrl+Shift+K`. KeyTune asks for the mode and shows how many files each one applies to. Only files of the right type are converted. The options apply to all of them. With **Same folder as the original file**, each file goes to its own original's folder; with **Another folder**, all go to the chosen folder. Files are converted one at a time, with a summary at the end. An error in one file does not interrupt the others, and the list of failures can be opened and copied, as with downloads.

Conversion runs in the background, and playback continues. Press `Ctrl+Shift+K` during a conversion to hear the progress or cancel; an incomplete file is never left behind.

Conversion uses FFmpeg, the same one as the download. If it isn't found, KeyTune asks whether it can download it, as described in [Download from the internet](#download-from-the-internet). Only files on the computer are converted; for media from the internet, use `Ctrl+Shift+B`.

### Save a copy with the effects

Found the right pitch or speed for a song? `Ctrl+Alt+S` (or **Playback > Speed and pitch > Save a copy with the current effects**) saves a copy of the file that is playing with the sound you are hearing: pitch, speed, the tab's equalizer, special effect, volume normalization, compressor and ReplayGain. Left out: crossfade, AutoDJ mixing, skip silence, the player volume and the announcer.

1. Play the file and adjust the pitch (`Shift+]` / `Shift+[`), the speed (`]` / `[`) or the effects.
2. Press `Ctrl+Alt+S`. The **Save copy** dialog opens in the **Effects in the copy** group. The first field is **Pitch in semitones**, from -12 to +12, which starts at the player's pitch. Change it to save the copy at another pitch without touching the player; 0 keeps the original pitch. Below it comes a checked box for each other effect that is on, such as **Speed: 1.25x** or **Equalizer: Rock**. Uncheck what you don't want in the copy; the player stays as it is.
3. In **Save in**, choose **Same folder as the original** or **Another folder...** and use **Choose folder...**.
4. Press **Save**. KeyTune announces "Copy saved" with the file name.

The copy keeps the original's format and quality: a FLAC stays lossless, and an MP3 keeps its bitrate. Lossless audio in a format that can't be re-encoded that way, such as WMA Lossless, becomes FLAC. Cover art and tags come along, and the name and title get what changed, like `Song (pitch +2, 1.25x).mp3`; other effects show up as "effects". The original is never changed or replaced. In a video, the picture is copied without loss unless the speed changes: then the video is re-encoded at the new pace, which takes longer, and subtitles are left out. Only the first audio track goes into the copy.

The dialog opens even with no effect on, so you can save with only a different pitch. Press `Ctrl+Alt+S` again while the copy runs to hear the progress or cancel. Only files on the computer can be copied this way; for online media, download first with `Ctrl+Shift+B`.

The copy uses FFmpeg, like conversion. The FFmpeg KeyTune installs has everything it needs. A system FFmpeg without the rubberband filter can't change pitch or speed, and **8D audio** and **Immersive cinema** need FFmpeg 7 or newer; in those cases KeyTune explains what is missing.

## Edit tags

Tags are the information stored inside a music file: title, artist, album, track number and cover. Other players, your phone and your car show the track by them. KeyTune edits these five in MP3, FLAC, Ogg, Opus and M4A files (also M4B and MP4).

`Ctrl+I` follows the same rule as `Ctrl+Shift+K`: with focus on a list (the playlist or the folder explorer), it edits the **selection**; with focus on the player, it edits the **current media**. The command is also in **File > Edit tags...** and in the context menu of the lists.

1. Select one file or several and press `Ctrl+I`.
2. Change the **Title**, **Artist**, **Album** and **Track number** fields. The number can be just the track, like `3`, or the track and the total, like `3/12`.
3. In **Cover**, leave **Keep as it is**, choose **Remove the cover** or use **Choose image...** to add a JPEG or PNG image of up to 10 MB.
4. Press **Save** (or `Enter`). `Esc` cancels without writing anything.

Only what you changed is written. Leaving a field empty keeps its tag unchanged. To remove it, tick **Clear** next to that field. Replacing or removing the cover applies to every image stored in the file. The tags go into the file itself, not into a copy.

**Several files.** Each field shows the value they all share. When the values differ, the field opens empty and the screen reader says so; left empty, each file keeps its own. A value you type applies to all of them. Under **Apply to**, choose a track by name to edit only that file. **Number the tracks in list order** gives each file the number of its position in the selection: the first becomes track 1, the second track 2, and so on. The total the file already had, like the 12 in `3/12`, stays. Files in other formats are left out, and KeyTune says how many. If a file can't be written, the others are written anyway, and the list of failures can be opened and copied, as with conversions.

**The file that is playing.** KeyTune releases it before writing and then plays it again from the same point, paused if it was paused. The playlist then shows the new title and artist.

Only files on the computer have editable tags: YouTube links, radio stations and podcast episodes are left out. A write-protected file, or one open in another program, isn't written, and KeyTune says why.

## Smart library

While `Ctrl+F` searches the list that is open, the **smart library** remembers what you have opened and listened to and makes it all searchable at once. It also keeps favorites, ratings, the playback history and the point where each long media stopped.

Everything lives in a local database (`smart_library.db`), in the same data folder as the preferences. Nothing leaves your computer, and the whole feature can be turned off in `Ctrl+,` > **Library**. The **Library** menu gathers the commands.

### What goes into the index

- The media of any playlist or folder you open goes into the index, in the background.
- **Library > Index a folder into the library...** scans a folder and its subfolders.
- **Library > Refresh indexed folders** scans the already indexed folders again and drops files that no longer exist.
- **Library > Library summary** announces how many media items, folders, favorites and plays are stored.
- **Library > Clear the library...** erases everything (index, favorites, ratings, history and resume), with confirmation.

If you prefer that only the folders you choose go into the index, turn off **Automatically index folders opened in the browser** in the preferences. Browsing in the explorer does not index anything on its own: the folders opened from Recent and the ones you index from the explorer's context menu go into the index.

### Global search

`Ctrl+G` opens the **Search the library** box. Type the text and confirm with `Enter` or with the **Search** button.

- The search ignores accents and letter case, and each word you type must appear somewhere in the item's or folder's name.
- The **Filter** field limits the search to **Everything in the library**, **Favorites only**, **Rated only** or **Already played only**. The last three work even with the text empty.
- Results come in a list with item, rating and folder columns.
- The search is instant even with tens of thousands of files. It matches the start of each word ("estrad" finds "Estrada") and, if nothing turns up, it also looks in the middle of words ("onita" finds "Bonita").
- `Enter` (or the **Play** button) opens **all** the results in a new playlist and starts from the selected track, so a search becomes a usable list.
- **Add to queue** queues only the selected item, in the playlist that is playing.

### Favorites and ratings

The commands act on what is selected in the list; with no selection, they act on the media that is playing.

- `Ctrl+D`: favorites or unfavorites.
- `Ctrl+0` to `Ctrl+5`: gives from zero to five stars.
- **Library > Announce the selection's marks**: reads the item's favorite status, rating and play count.
- **Library > Open favorites in a new playlist**: builds a playlist with everything you favorited.

The same commands are in the list's context menu (`Shift+F10`).

Favorite status and rating appear next to the name, in the list itself, for example `Estrada — favorite, 5 stars`, both in playlists and in the folder explorer. That way the screen reader speaks the mark together with the item.

### Playback history

The history shows what you listened to and watched in KeyTune, from the most recent to the oldest, like YouTube's history. It covers music and videos from the library, YouTube and YouTube Music, podcast episodes and radio stations.

Press `Ctrl+Shift+H` (or **Library > Playback history...**). The dialog opens on **Recent**, with the focus on the newest item. The **View** field chooses between three views, and the columns change with it:

- **Recent**: one line per item. Playing it again moves it to the top instead of repeating the line. The columns are **When**, **Type** and **Plays**.
- **All plays**: one line for each time the item played, with **When**, **Stopped at** and **Type**.
- **Most played**: one line per item, from the most played to the least played, with the **Plays**, the **Last time** and the **Marks**.

**When** gives the day in words up to a week back, for example "today, 14:32", "yesterday, 09:10" or "Monday, 20:15"; after that, the date. **Type** is local file, YouTube video, YouTube Music, podcast, radio or link.

**Filter by text** narrows the list. `Enter` (or **Play**) plays again, and **Add to queue** queues it. In **Recent** and **Most played**, **Remove from history** deletes every play of that item; in **All plays** the button becomes **Remove entry** and takes out only the selected play. Neither deletes the media from the index. **Clear history** erases everything, with confirmation.

An item only enters the history after playing long enough to count as listened (20 seconds or a quarter of its length, whichever comes first), and the oldest entries drop out when the history goes over the limit in the preferences.

This history is local and has no relation to **Save what I listened to and watched in the YouTube history**, which records to your YouTube account.

### Year in review

**Library > Year in review...** builds a summary of the year from the playback history: how many plays, the estimated listening time, the 10 most played tracks and 5 most played artists, the month and weekday with the most music and the first track of the year. If there is history from other years, KeyTune asks which year to show. The text opens in KeyTune's reader, in short sections. Artists come from titles in the "Artist - Track" format, and the time only counts tracks with a known length.

### Resume where you stopped

Podcasts, audiobooks and long videos pick up from the point where they stopped. The rule is deliberately conservative:

- it only applies to local files and podcast episodes, because streams don't have a stable timeline between sessions;
- it only applies to media longer than the configured **minimum duration** (5 minutes by default);
- stopping within the configured **margin** (30 seconds by default) of the start or the end does not create a resume point;
- reaching the end of the track erases the mark, and the next time it starts from the beginning.

**Library > Continue listening** (`Ctrl+Shift+R`) opens a playlist with everything left halfway, from the most recent to the oldest, and each item shows where it stopped. **Library > Clear resume positions** clears them all at once.

### Smart playlists

A smart playlist is a saved rule, not a fixed list. It is built every time you open it, so it follows changes in ratings and history: "five stars that I haven't played in 30 days" is still right a month later, on its own.

**Library > Smart playlists** lists the saved rules, to open with a single command, and **Manage smart playlists...** creates, edits and removes them. In the editor, everything is a keyboard field, with no visual builder:

- **Favorites only** and **Minimum rating** filter by your marks.
- **Not played for at least (days)** finds what has been forgotten, and **Include media never played** decides whether what never played comes along.
- **Minimum plays** goes the other way: only what you have listened to a lot.
- **Limit to folder** restricts to one folder and everything below it.
- **Include remote media** also brings YouTube Music links and radio stations, which are left out by default.
- **Sort by** and **Maximum number of items** define what comes out and in what order.

Each change updates the **Rule summary**, at the end of the box, in one sentence: the fastest way to check what the rule will gather before saving.

## KeyTube: YouTube and YouTube Music

KeyTube is KeyTune's hub for YouTube Music and regular YouTube. In versions up to 2.0.6 it was called YouTube Music and handled music only; today it also brings together YouTube videos, channels, subscriptions and comments. Open it with `Ctrl+Shift+Y` (or **View > KeyTube per tab**). It is a separate tab, so you can keep the local library in one and KeyTube in another.

For the tab to work, turn on the integration in `Ctrl+,` > **Additional resources** and connect a YouTube account. The same account serves YouTube and YouTube Music.

The integration depends on how the site changes and on how `yt-dlp` reads those pages. Because of that, errors, temporary failures and stops with no apparent explanation can happen. When that happens, updating the dependencies or trying again later is usually enough.

### Account and library

The tab has two parts. At the top, the **Account and library** section; below it, the search field and **a single list**, through which everything else passes: your library, the search and what is inside each item.

**Account and library** shows the connected account, the summary of the loaded library and the last operation message. The buttons:

- **Connect account...**: opens the dialog to connect an account or renew the saved authentication.
- **Disconnect account**: removes the saved authentication on this installation.
- **Refresh library**: searches again for the account's playlists and mixes and updates the ratings of songs visible in the account.
- **New playlist...**: creates a playlist in your account. The player asks for the name and the privacy (see [Manage YouTube Music playlists](#manage-youtube-music-playlists)).

**Like** and **Dislike** are sent to the connected account, so they also show up in YouTube Music on your phone and other devices. KeyTune removes tracks marked as disliked from the account's playlists and radios. A rating made outside KeyTune is only noticed when the track shows up again; **Refresh library** forces the check.

### The list

The list works like the folder explorer (see [How lists work](#how-lists-work)) and starts at **Home**, with four items: the **YouTube** and **YouTube Music** folders, plus **Trending** and **Moods and genres**. **YouTube** holds Recommended on YouTube, Watch later, Liked YouTube videos, YouTube history, Subscription videos, Subscribed channels, Shorts and Notifications; with no account connected, it shows only **Connect YouTube account...**, which opens the connection, and the folders take that row's place as soon as the account connects. **YouTube Music** holds For you on YouTube Music, Your playlists and mixes, Liked and YouTube Music history; without the account, the three account folders give way to the same **Connect YouTube account...** row. Each one of them:

- **Your playlists and mixes**: those of the connected account. `Enter` opens the playlist in its own tab, where you can edit it in the account; `Right arrow` shows the tracks in the list itself. Requires a connected account.
- **Liked songs**: the tracks you liked (the *Liked Music* playlist of your account). Requires a connected account.
- **YouTube Music history**: your YouTube Music playback history. Requires a connected account.
- **YouTube history**: the videos you watched on YouTube, newest first. Requires a connected account and YouTube.js turned on. When you press `Enter` on a long video you stopped halfway, KeyTune starts where the account left off.
- **Recommended on YouTube**: what YouTube suggests for you on its home page. Requires a connected account and YouTube.js turned on.
- **For you on YouTube Music**: the rows of the YouTube Music home (*Quick picks*, mixes, new releases...). Each row opens as a folder. With a connected account they are personalized.
- **Watch later**: your account's *Watch later* playlist. In a video's **Actions...** menu, **Save to Watch later** adds the video to it, and **Remove from Watch later** removes it while you are in this list. Requires a connected account and YouTube.js turned on.
- **Liked YouTube videos**: the videos you liked on YouTube. Requires a connected account and YouTube.js turned on.
- **Shorts**: `Enter` opens a **Shorts** tab and plays the first short of the sequence YouTube suggests to the account. As on a phone, each short **repeats until you move on**: the next-item key goes to the following one, and KeyTune fetches more shorts when the queue is running out. The screen reader speaks each one's title and channel. Requires a connected account and YouTube.js turned on.
- **Videos from subscriptions**: the new videos from the channels you are subscribed to, with duration, views and date. Requires a connected account and YouTube.js turned on.
- **Subscribed channels**: the channels you are subscribed to. Each one opens like any channel, so you can choose between videos, Shorts, live broadcasts, playlists and posts. Requires a connected account and YouTube.js turned on. To subscribe, unsubscribe or change what a channel notifies you of, see [A channel's subscription and notifications](#a-channel-s-subscription-and-notifications).
- **Notifications**: your YouTube account's notification inbox. Requires a connected account and YouTube.js turned on. See [YouTube notifications](#youtube-notifications).
- **Trending**: *Global* and the continents. Go into a continent, choose the country, and the charts and highlights that are trending appear as playlists you can play, open or save to the library. Does not require an account.
- **Moods and genres**: YouTube Music's mood and genre categories (*Focus*, *Workout*, *Pop*, *Rock*...). Go into a category to see its playlists. Does not require an account.

In KeyTube, also:

- `Backspace` goes back one level at a time, down to **Home**. You can chain: from an artist to an album, from a channel to one of its playlists.
- `Esc` closes the tab. When you open it again, the list comes back where it was, on the same item. A search does not come back: it is cleared, along with what you opened from it, and the search field is empty. If the focus was on the list when you closed it, it goes back to the list, not to the search field.
- Each list brings part of the items at a time (25, or whatever is set in **Items loaded at a time**, in the preferences). At the end, going further down brings the next part. **Load the whole list**, in the **Actions...** menu, brings what is missing all at once; in a search or a channel, which have no known end, it stops at 1000 items at a time.
- The **Actions...** button (or `Shift+F10`) opens the item's menu, with only what applies to it, in blocks. First, what `Enter` and the arrows do: **Play** and **Add without playing** on a video, a track or a playlist; **Open** on a folder, a channel or an artist; **View contents** on a playlist or an album. Then, what else you can do with the item: **View comments**, **View details** and **Go to the channel** (or **Go to the artist**, followed by the name) on a video or a track; **Channel subscription and notifications...** and **About the channel** on a YouTube channel; the actions of a comment, a post or a notification, described further down. Next, where to take the selection: **Add selection...** (to a new playlist or an open one), **Download selection...**, **Save to YouTube Music** (compatible playlists or tracks) and, on a playlist you created, **Delete YouTube Music playlist...**, with confirmation. Last, what applies to the list on screen: **Write a comment...** in a comments list, **Load the whole list** when there are still items to bring and **Back to the previous list**.
- `Shift+Enter` on one of your playlists adds the tracks to the current playlist without playing.
- `Ctrl+Shift+B` (or **Download selection...**) downloads what is selected. With a **playlist or an album**, KeyTune fetches all the tracks inside and downloads everything. You choose the destination folder; each playlist or album becomes a **subfolder with its name**, and standalone tracks and videos stay in the folder itself, even in a mixed selection. Two lists with the same name get separate folders (*Mix* and *Mix (2)*), and a track that is in two playlists is downloaded in both, so each folder is complete.

Just above the list, a line tells you where you are and how many items there are (for example, *Trending — Europe: 24 items*).

### Search and open links

- **Search or paste a link** (`Alt+E`): type what you are looking for and press `Enter`. The results appear on top of **Home**, and `Backspace` goes back to it.
- **Paste a link**: a YouTube Music or YouTube playlist, mix or video link pasted into that field is opened with `Enter`, instead of being searched.
- **Where to search** (`Alt+W`) and **Type** (`Alt+T`): two boxes next to the field. **Where to search** chooses where to search (*YouTube Music* or *YouTube*) and **Type**, what to search for there. In both, the first letter jumps to the option.
    - In *YouTube Music*: *Songs* (tracks from the catalog), *Videos* (music videos and YouTube Music videos), *Albums* (albums, singles and EPs), *Artists* and *Playlists* (from the YouTube Music catalog).
    - In *YouTube*: *Videos* (in general, no account required), *Channels* and *Playlists*.
- **Inside a channel or artist**: when you go in, the list shows what there is to see first. In a YouTube channel: *Videos*, *Shorts*, *Live*, *Playlists* and *Posts*, followed by **Search in this channel...**, **Channel subscription and notifications...** and **About the channel**. **Search in this channel...** asks for a text and lists the channel's videos that match it. In a YouTube Music artist: *Songs*, *Albums*, *Singles and EPs*, *Videos* and *Similar artists*. Go into whichever you like; `Backspace` goes back to choose another.

### Open YouTube links clicked in other programs in KeyTune

On Windows, KeyTune can open the YouTube and YouTube Music links you click in WhatsApp, email or any other program: the video starts playing in the player, without going through the browser.

Keep in mind that this is a workaround. Windows does not let a program open only the links of one site: it either gets every `http` and `https` link, or none. So KeyTune registers as a browser. When it is the default browser, every link goes through it, and KeyTune keeps only the YouTube ones. Every other link still goes, as usual, to the browser you used before, or to the one you choose in **Browser for other links**. The difference you may notice is a split second more for the browser to open.

KeyTune plays video links (`watch`, `youtu.be`, Shorts, live) and playlist links (`playlist?list=`). A video opened from inside a playlist plays only the video. Channels, searches and the YouTube home page open in the browser.

To turn it on:

1. Open the preferences with `Ctrl+,` and stay on the **General** tab.
2. Under **YouTube links**, choose in **Browser for other links** who gets the rest. **The previous default browser** is the one that was the default before KeyTune.
3. Press **Make KeyTune the default browser...** and confirm. The Windows **Default apps** settings open on the KeyTune page.
4. Choose KeyTune for **HTTP** and **HTTPS**.
5. Go back to KeyTune and press **Save**.

In the installer, the **Offer KeyTune as a browser** option does the registration during installation; it is unchecked by default. Even with it checked, KeyTune only becomes the default when you choose it in Windows.

To undo it, choose another browser as the default in Windows **Settings > Apps > Default apps**. To also take KeyTune off the browser list, use **Stop receiving links** in **Preferences > General**.

If no browser takes a link that is not from YouTube, KeyTune warns you and asks you to choose another default browser.

### Video and song details

**View details**, in the **Actions...** menu (or in the playlist's context menu, for a YouTube item), opens a reading box with title, channel and subscribers, duration, views, likes, publication date and the whole description. For the media that is playing, use `Ctrl+Shift+I` (**Playback > YouTube > View details of the current media**). The **Go to the channel** button, or **Go to the artist** on a YouTube Music track, opens the channel or the artist in KeyTube; the same command is in the **Actions...** menu.

### Comments

**View comments**, in the **Actions...** menu of a video or a song, opens the comments in the list itself, on top of what you were looking at; `Backspace` goes back. For the media that is playing, use `Ctrl+Shift+M` (**Playback > YouTube > View comments on the current media**), which opens the tab already on the comments.

- Each line has the author, the text, the date, the likes and how many replies there are. The comment pinned by the channel is marked as *pinned*.
- `Enter` opens the whole comment in a reading box; `Esc` closes it.
- `Right arrow`, on a comment with replies, opens the replies.

With YouTube.js turned on (**Preferences > Additional resources**), comments arrive in under a second, in the content language, with pagination and replies. Without it, KeyTune uses yt-dlp, which is slower, brings only the first 20 comments, without replies, and with dates in English.

### Writing, replying to and rating comments

With the account connected and YouTube.js turned on, comments come through your account and the **Actions...** menu gains what you can do with it. What you write is published on YouTube under your name.

- **Write a comment...**: it is the first line of the comments list. `Enter` opens a box for the text and posts it on the video, song or post the list is about. The same command is at the end of the **Actions...** menu, for when you are already further down the list. The line only appears where your account can comment.
- **Reply...**: posts a reply to the selected comment.
- **Like the comment** and **Dislike the comment**: rate the comment. Afterwards the line says *you liked it* or *you disliked it*, and the menu offers **Remove the like** or **Remove the dislike**.
- **Edit my comment...** and **Delete my comment...**: appear only on comments YouTube recognizes as yours, marked *your comment*. Deleting asks for confirmation and cannot be undone.

In the text box, `Enter` breaks the line; go to **OK** with `Tab` to send, or press `Esc` to give up. Some comments do not accept replies, and on those **Reply...** does not appear. Without the account, or when YouTube refuses the account, comments still appear, read-only.

**Sort by newest**, at the end of the **Actions...** menu of a comments list, swaps the top comments for the newest ones; **Sort by top comments** goes back. It only works with YouTube.js turned on.

### YouTube notifications

**Notifications**, in KeyTube's **Home** (or **View > YouTube notifications**), shows your account's notification inbox: new videos from channels with the bell on, replies to your comments and whatever else YouTube notifies you of. Requires a connected account and YouTube.js turned on.

- Each line has the notification text, when it arrived and *unread*, when that is the case.
- `Enter` plays the video the notification is about and marks it as read. `Shift+Enter` adds the video to the playlist without playing.
- `Right arrow`, on the notification of a comment or a reply, opens the video's comments starting at the conversation it is about.
- In the **Actions...** menu: **Mark as read**, **Hide this notification** (which removes it from your inbox on YouTube), **View comments** and **View details**.

KeyTune also tells you when a new notification arrives: it checks the inbox every 15 minutes and speaks what came in, for example *New YouTube notification: Channel uploaded the video...*. The interval is in **Preferences > KeyTube > Announce new notifications**, where you can also turn the announcement off. YouTube does not deliver notifications to KeyTune as they happen, so the announcement can take up to the chosen interval. On the very first check, it only takes note of what was already in the inbox, without speaking. With KeyTune minimized, in the tray or behind another window, the notice comes as a Windows notification: it stays in the notification center, the screen reader reads it from there, and activating it opens the notifications list. To always hear it from KeyTune, turn off **Use the Windows notification while KeyTune is in the background**.

The **YouTube notifications** command has no default shortcut; to give it one, use **Settings > Customize keyboard**.

### A channel's subscription and notifications

**Channel subscription and notifications...** checks your subscription to a YouTube channel and lets you change it. The command is one of the lines inside the channel, after **Posts**, and is also in the channel's **Actions...** menu, in a search or in **Subscribed channels**. From a video, use **Go to the channel** and pick the line. Requires a connected account and YouTube.js turned on.

- If you are not subscribed, KeyTune asks whether you want to subscribe.
- If you are, it shows what the channel notifies you of and lets you choose between **Receive all notifications**, **Receive personalized notifications**, **Receive no notifications** and **Unsubscribe**.

**About the channel**, in the same places, opens a reading box with the channel's description, subscribers, number of videos, views, country, join date and links.

### Channel posts

Inside a YouTube channel, **Posts** lists what the channel published in its posts tab (the former community tab). It needs no account, only YouTube.js turned on.

- Each line has the channel, the text, the date, the likes and how many comments there are. A post with a video, a poll or an image says so on the line.
- `Enter` opens the whole post in a reading box, with the buttons **View comments** and, when there is a video, **Play the post's video**.
- `Right arrow` opens the post's comments, which work like a video's.

With the account connected, a post with a poll has **Vote in the poll...**, in the **Actions...** menu and in the post's reading box: choose the option and confirm. Voting for another option changes your vote. Post images are not shown.

### Chapters and transcript

In the **Actions...** menu of a YouTube video, **View chapters** opens its chapters in the list itself; `Enter` on a chapter plays the video from that point. **View transcript** opens the video's subtitles as text, with the time of each line, in a reading box. KeyTune uses the author's subtitles in your language and, without them, the ones generated in the video's original language.

For the video that is playing, `Ctrl+Alt+P` (or **Playback > Chapters, bookmarks and A-B repeat > View chapters of the current media...**) opens the chapter list without leaving the player; see [Chapters](#chapters). **Playback > YouTube > View transcript of the current media** has no default shortcut; to give it one, use **Settings > Customize keyboard**.

Long YouTube videos also come back from where you stopped, like podcasts: the position is kept between sessions, and **Continue listening** lists them. A video the account left halfway, in any YouTube list, starts where the account stopped and KeyTune announces the position. This follows the rules of [Resume where you stopped](#resume-where-you-stopped): the video must be longer than the minimum duration and the position must be outside the margin at the start and the end, so a song you listened to halfway in the browser starts from the beginning. Once the video plays in KeyTune, the position kept here is the one that counts. With the account connected, YouTube.js turned on and **Save what I listened to and watched in the YouTube history** on, it also tells YouTube how far you watched, every half minute and when the video leaves. A video that reached the margin at the end counts as watched to the end. Your phone, TV and the site show the video at the same point.

### Live chat

On a broadcast that is on air, **View the live chat**, in the **Actions...** menu, opens the chat in the list itself. For the broadcast that is playing, use **Playback > YouTube > View live chat of the current media**. Requires YouTube.js turned on.

- The list has the latest messages and grows by itself: KeyTune fetches the new ones every 4 seconds and puts them at the end, keeping the last 500.
- Messages that arrive are spoken, at most three at a time in a busy chat. **Stop speaking the chat messages**, in the **Actions...** menu, turns the speech off; the list keeps growing.
- `Enter` opens the whole message in a reading box.
- **Send a message...**, the last line of the list, after the newest messages, sends a message with your account. The list opens on it: `Up arrow` reads the most recent message, with no need to go down to the end. It only appears with the account connected. When the chat does not accept messages from your account (subscribers only or members only, for example), the line says **You cannot write in this chat** and the reason YouTube gives.
- `Backspace` leaves the chat and stops following it. When the broadcast ends, KeyTune tells you.

The **View live chat of the current media** command has no default shortcut; to give it one, use **Settings > Customize keyboard**.

### Audio language

**Playback > Audio and subtitles > Choose audio track...** switches the audio at the current position. For local files, the list shows titles, languages and channel layouts when available, such as **Portuguese · 2.0** or **English · 5.1**. For YouTube, it shows the original audio and dubs, and the choice applies to that video until you close KeyTune. To set a preferred language for videos, use **Audio of dubbed videos** in the preferences.

### Live broadcasts

Paste the link of a YouTube live broadcast into the **Search or paste a link** field (or use `Ctrl+V`, as with any link). KeyTune recognizes the broadcast on its own.

- It plays at the current moment, without resuming from a saved position. The time bar shows a fixed label in place of the duration, and `T` tells you how long you have been watching.
- With video output on, the picture appears in the player area, limited to 720p. With **Disable video output** checked, the broadcast plays only the audio, in the lightest variant. `Ctrl+Alt+V` toggles video output and restarts the broadcast in the new mode.
- You can't rewind, fast-forward, or go to the start or the end. Pausing and resuming continues from where it stopped.
- If the connection drops, the player tries to reconnect up to three times and lets you know. If the broadcast has already ended, the player lets you know instead of playing the recording from the beginning.
- A scheduled broadcast that hasn't started yet lets you know; try again when it starts.
- Live broadcasts stay out of AutoDJ and crossfade, have no lyrics and don't create a resume point.

### Radio from the current track

With a YouTube Music song playing, press `Ctrl+R` (or use **Playback > YouTube > Start radio from this track**). KeyTune opens a new tab, keeps the playback position and puts the current track as item 1, without continuing the previous radio's queue. On a regular YouTube video, radio and related autoplay use the videos YouTube itself suggests after it.

KeyTune avoids repeating tracks from the source playlist and from the last radios you opened. Since YouTube Music is the one that picks the candidates, there is no guarantee of different songs; if there is nothing new, the new tab stays with just the first track.

Don't confuse it with [online radio](#online-radio), which are real radio stations.

### Manage YouTube Music playlists

Besides opening and saving playlists, KeyTune edits your playlists directly in the connected account. All of this requires a connected account and changes the playlist **in your YouTube Music account**. Deleting can't be undone from the player.

**Add tracks.** Select one or more YouTube Music tracks (in the current playlist or in the search results) and use **Add to YouTube Music playlist...** in the context menu (`Shift+F10`). To add the track that is playing, press `Ctrl+Shift+A`. The list of your editable playlists appears; mixes and personalized radios are not included because they can't be edited. At the top there is **Create new playlist...**, which creates a playlist already containing the selection.

**Remove tracks.** With one of your playlists open in the current tab, select the tracks and use **Remove from YouTube Music playlist** in the context menu. The player asks for confirmation. Removal is only offered on playlists you created or where you are a collaborator.

**Create a playlist.** Use **New playlist...** (in the *Playlists and mixes* section) to create an empty one, or **Create new playlist...** in the add-tracks dialog to create it already with the selection. In both cases the player asks for the **name** and the **privacy**: *Private* (only you see it), *Unlisted* (visible to anyone with the link) or *Public* (appears on your profile and may show up in searches). The default is Private.

**Delete a playlist.** Select the playlist in *Playlists and mixes* and use **Delete playlist...**. You can only delete playlists you created.

### Connect your account

To use your library (saved playlists, history, likes and ratings), connect an account. KeyTune does not ask for your password: it uses the cookies of the browser where you signed in to YouTube.

Open KeyTube (`Ctrl+Shift+Y`) and, in the **Account and library** section, activate **Connect account...**. The **Connect to YouTube** dialog has three modes:

1. **Enter manually (file or text)**: the default mode and the one that lasts. You export a `cookies.txt` from a private window and choose the file.
2. **Sign in through KeyTune's browser**: KeyTune opens a browser in a separate profile, you sign in to the account and close the window. It needs no extension.
3. **Export from installed browser**: quicker, but the connection drops when you use YouTube in that browser again.

The **How to export the cookies...** button opens a summary of these instructions in a reading box.

#### What cookies are

Cookies are small text files that browsers keep to remember preferences and logins. When you sign in to YouTube Music, the browser saves cookies with your authentication. When you connect the account in KeyTune, the app uses that session to reach your library.

#### Why the connection drops: cookie rotation

For security, YouTube replaces the account cookies often while you use the site. When the browser gets the new cookies, the ones KeyTune kept stop working, and the account shows as disconnected even if it worked yesterday. It is not a KeyTune bug or a problem with your account.

The rotation only happens in a session that keeps being used. That is why the path that lasts is to export the cookies from a session the browser will never open again: a private window, closed right after the export.

When the cookies stop working, KeyTune tells you YouTube no longer accepts them. Connect again with a new file; the old one will not work again.

#### Connect with a cookies.txt (recommended)

**Before you start**, install the [Get cookies.txt LOCALLY](https://chromewebstore.google.com/detail/get-cookiestxt-locally/cclelndahbckbenkjhflpdbgdldlbecc) extension in the browser.

**1. Enable the extension in private windows.**

1. Press `Ctrl+L` to focus the address bar.
2. Press `Escape` to leave the address bar edit box.
3. Press `Alt+F` to open the browser menu.
4. With the arrow keys, go to **Extensions**, open the submenu with `Enter` and choose **Manage extensions**.
5. Find **Get cookies.txt LOCALLY** and click **Details** (or "Learn more").
6. On the details page, turn on **Allow in private tabs** (or **Allow in incognito**).
7. Close the page and go back to the browser.

**2. Sign in and export the cookies.**

1. Open a private window (`Ctrl+Shift+N` or `Ctrl+Shift+P`). It must be the only private window open.
2. Go to [music.youtube.com](https://music.youtube.com/) and sign in with your Google account.
3. Open the **Get cookies.txt LOCALLY** extension and click **Export** (or **Download**) to save the `cookies.txt`.
4. Close the private window without opening anything else in it.

This is usually enough. If the account still drops, repeat the export with one more step, recommended by `yt-dlp`: after signing in and before exporting, press `Ctrl+L`, type `youtube.com/robots.txt` and press `Enter`. A text-only page opens; you do not need to do anything on it. Export the cookies with that page open and close the window.

**3. Import into KeyTune.**

1. In the **Connect to YouTube** dialog, leave **Enter manually (file or text)** chosen.
2. In **Connection file**, choose the downloaded `cookies.txt` and activate **Connect**.

Instead of the file, you can also paste into **Data copied from the browser** the contents of the `cookies.txt`, the HTTP headers of a YouTube Music request, or only the value of the `Cookie` header.

#### Sign in through KeyTune's browser (Windows)

Use this mode if you do not want to install the extension, especially if you only have Chrome, Edge or Brave: on those browsers the direct export usually fails because the cookies are protected. You sign in to the account in a window that KeyTune itself opens, and it reads the cookies from there.

1. In the **Connect to YouTube** dialog, choose **Sign in through KeyTune's browser** and activate **Connect**.
2. KeyTune opens Chrome or Brave, or Edge if you have neither, in a fresh, separate profile, already at **music.youtube.com**. Sign in to your account.
3. Close the browser window to finish, with `Alt+F4` for example.

KeyTune then reads the cookies of that profile, without opening another window, keeps only the YouTube ones, deletes the profile and comes back to the front with the account connected. If Windows does not let the window come back, KeyTune's taskbar button flashes. KeyTune waits up to 10 minutes for the sign-in, and closing the window without signing in cancels the connection.

Since no browser uses that session again, the connection lasts like a `cookies.txt` from a private window. It can still drop when YouTube replaces the cookies, as in [Why the connection drops](#why-the-connection-drops-cookie-rotation). If KeyTune says it could not open the browser, close all windows of that browser and try again.

#### Connect through the installed browser

Use this mode if you do not want to install the extension. It copies the browser's normal session through `yt-dlp`, so what is in [Why the connection drops](#why-the-connection-drops-cookie-rotation) applies: the connection lasts while you do not use YouTube in that browser. It works best with a browser where you do not watch YouTube.

1. Sign in to your account on [YouTube Music](https://music.youtube.com/) in that browser and close it completely.
2. In the **Connect to YouTube** dialog, choose **Export from installed browser**.
3. Choose the browser in the list and activate **Connect**.

Among installed browsers, Firefox works best. On Windows, Chrome, Edge and Brave protect the cookies in a way `yt-dlp` cannot open, and the export usually fails; in that case use Firefox or [Sign in through KeyTune's browser](#sign-in-through-keytune-s-browser-windows).

#### More than one Google account

If the session has more than one Google account, KeyTune asks which one to use right after connecting. The library and the subscriptions then belong to that account. To change it later, activate **Refresh access...** and connect again.

#### Security

The `cookies.txt` holds your account's authentication. Because of that:

- use the file only on your own computer;
- don't share it with anyone;
- delete it after importing, if you like: KeyTune's internal copy has only the YouTube cookies needed for the connection;
- when you disconnect the account in KeyTune, the stored cookies are removed.

### KeyTube shortcuts

- `Ctrl+Shift+Y`: open KeyTube
- `Ctrl+R`: start a radio from the current track
- `Ctrl+Shift+A`: add the current media to a YouTube Music playlist
- `Ctrl+Shift+I`: view the details of the current media
- `Ctrl+Shift+M`: view the comments of the current media
- `Ctrl+L`: like the current media
- `Ctrl+Shift+L`: mark the current media as disliked (and skip to the next track)
- `Ctrl+J`: skip the announced SponsorBlock segment; `Ctrl+Shift+J`: go back to the last skipped segment
- `Ctrl+[` and `Ctrl+]`: mark the start and end of a segment to submit to SponsorBlock
- `Ctrl+U` and `Ctrl+Shift+U`: vote that the last SponsorBlock segment is right or wrong
- `A`: turn related content at the end of the playlist on or off
- `Enter` in the search field: search; with results, focus goes to the list
- `Esc`: close the tab, when it is focused

## Online radio

`Ctrl+Shift+N` (or **View > Online radio in a tab**) opens a tab to listen to radio stations from all over the world. The stations come from [Radio Browser](https://www.radio-browser.info/), an open directory maintained by the community. You don't need an account or to turn anything on in **Additional resources**: the stations play directly, without going through `yt-dlp`.

The tab has a search field and, below it, a single list that works like the folder explorer and like the KeyTube list: you go into items and come back.

### The home

The list starts at **Home**, with these items:

- **Favorite radio stations**: the ones you marked with `Ctrl+D`.
- **Recently listened**: the last stations you played.
- **Radio stations in your country**: those of the country KeyTune treats as yours. By default it is the Windows one; you can choose another in **Preferences > Radio and podcasts**, under **Radio country**, or in the country's actions menu, inside the tab (**Set ... as my country**).
- **Most listened worldwide**.
- **Countries**: choose a country and see the **Most listened**, **All, in alphabetical order** or **By state or region**.
- **Genres**: choose a genre to see its stations.
- **Languages**: choose a language to see all its stations in a single list, from the most listened to the least. The directory writes the same language in several ways ("portuguese", "brazilian portuguese", "português", "pt-br"); KeyTune joins them in a single item, named in the interface language, so **Portuguese** gathers the stations from Brazil, Portugal and other countries. A language KeyTune does not recognize appears as the directory writes it.

### Keys and actions

In addition to the keys in [How lists work](#how-lists-work):

- `Ctrl+D`: adds the station to favorites or takes it out. It is the same favorite as the playlists', and the list marks the station as "favorite".
- `Ctrl+C`: copies the stream address of the selected station.
- `Esc`: closes the tab. When you open it again, the list comes back where it was, on the same item. If the focus was on the list when you closed it, it goes back to the list, not to the search field.
- The **Actions...** button opens the menu with **Play**, **Add without playing**, **View contents**, **Back to the previous list**, **Add radio manually...**, **Add radio to the directory...**, **Add to favorites** (or **Remove from favorites**), **View radio station details**, **Open the radio station's website in the browser**, **Copy the stream address** and **Vote for this radio station in the directory**. With a station playing, the menu also lets you favorite it even if it isn't selected.

**View radio station details** opens a reading box with name, country, state or region, language, genres, quality (codec and bitrate), votes, listeners in the last 24 hours, website and stream address, with a button to open the website. **Vote for this radio station in the directory** records your vote on Radio Browser.

### Search and paste addresses

Type the name of a radio station in the **Search for a radio station or paste an address** field (`Alt+E`) and press `Enter`. The **Where to search** box (`Alt+W`) chooses where to search: **Worldwide** or only your country. If you paste a stream address into the field, it plays right away, with no search.

### Add a radio manually

When a station is not in the Radio Browser directory, the **Add radio manually...** button (reached with `Tab`, right after the search field, or from the **Actions...** menu) opens a box with two fields: the station **name** and the **stream address or M3U file address**. When you confirm with **OK**, the station is saved and goes straight to **Favorite radio stations**, and KeyTune confirms with a status announcement. It stays only in your favorites: the public directory does not receive this entry.

### Publish a radio station to the directory

You can register a station in the public Radio Browser directory, so other people can find it. The listing is public, and KeyTune cannot undo or edit it.

1. In the **Online radio** tab, choose **Add radio to the directory...** (the button next to **Add radio manually...**, or the same item in the **Actions...** menu).
2. Fill in the **name** (up to 400 characters) and the **stream address**, which starts with `http://` or `https://`.
3. Check the **country code**: it comes filled with your country, and it can stay blank or be two letters.
4. If you want, fill in **language codes**, **genres**, **website** and **icon address**. Website and icon, when filled in, also start with `http://` or `https://`.
5. Confirm with **OK**. KeyTune opens **Details to publish**: everything that will be sent, one line each, so you can reread and copy it, plus the warning that the listing is public. The question **Publish to the directory?** has **No** selected. Enter in that text does not publish. Choose **Yes** to send. **No** or Esc returns to the form with the fields as you left them.

KeyTune announces that it is sending. If that address is already in the directory, it speaks the name of the existing station and does not send. If the directory refuses, the check fails, or the answer does not arrive after sending, it shows what happened and asks **Return to the form?**, with **No** selected. The box opens again, with the fields as you left them, only if you choose **Yes**. When the answer does not arrive, there is no way to tell whether the station was saved: search for it before trying again.

When only one station is selected and it is not listed in the directory yet, the name and the address come already filled in.

### How the radio plays

The station goes into the current playlist under the station's name. It plays as an audio-only live broadcast: you can't rewind or fast-forward, and it stays out of AutoDJ and crossfade.

The song the station announces appears in the status bar, in the format *Station: title*, and goes into the status announcement (`S`). Recent stations come from the playback history.

## Podcasts

`Ctrl+Shift+P` (or **View > Podcasts in a tab**) opens a tab to search for, subscribe to and listen to podcasts. The search uses Apple's free podcast directory, and the episodes come straight from each podcast's feed. You don't need an account or to turn anything on in **Additional resources**.

The tab follows the online radio model: a search field and, below it, a single list where you go into items and come back.

### The home

The list starts at **Home**, with these items:

- **My subscriptions**: the podcasts you subscribed to with `Ctrl+D`, with how many there are.
- **New episodes from subscriptions**: the newest episodes from all subscriptions together, from the most recent to the oldest. If a feed doesn't respond, the others still show.
- **Continue listening**: the episodes left halfway, with how many there are.
- **Recently heard**: the last episodes you played.
- **Most popular in**: the top podcasts in the country selected in **Preferences > Radio and podcasts > Podcast country**.

Open **Countries** from the Podcasts home and press `Enter` on a country to see its top podcasts. Searches use that country's catalog while you browse its list or a view opened from it. Press `Backspace` to go back. Your default country stays saved in Preferences.

When you go into a podcast, the list shows its episodes, from the newest to the oldest. Each episode gives the date and the length, and the list says when it stopped halfway ("stopped at 12:30") or was already heard. A podcast you subscribe to shows as "subscribed".

### Keys and actions

Besides the keys in [How lists work](#how-lists-work):

- `Enter` on an episode: plays it. `Shift+Enter` adds it to the current playlist without playing. On a podcast, `Enter` shows the episodes.
- `Ctrl+D`: subscribes to the selected podcast or unsubscribes. On an episode, it applies to its podcast.
- `Ctrl+C`: copies the feed address, on a podcast, or the file address, on an episode.
- `F5`: refreshes the list, reading the feed again. Without it, a feed read less than 15 minutes ago is not downloaded again.
- `Ctrl+Shift+B`: downloads the selected episodes.
- `Esc`: closes the tab. When you open it again, the list comes back where it was, on the same item, and focus goes back to the list if it was there when you closed it.
- The **Actions...** button (or `Shift+F10` in the list) opens the menu with **Play**, **Add without playing**, **View contents**, **Back to the previous list**, **Refresh the list**, **Subscribe** (or **Unsubscribe**), **View details**, **Copy the address**, **Download the selected episodes**, **Start the selected episodes over from the beginning**, **Import subscriptions (OPML)...**, **Export subscriptions (OPML)...** and, with an episode playing, **Open the podcast of the episode that is playing**.

**View details** opens a reading box. On a podcast, it shows the name, author, genre, number of episodes, website, feed address and the description, with a button to open the website. On an episode, it shows the podcast, the date, the length, whether it is audio or video, the size, the episode page, the file address and the description, with a button to open the page.

### Search and paste a feed address

Type the name of a podcast in the search field (`Alt+D`) and press `Enter`. The **Search by** box (`Alt+B`) chooses what to look for: **Podcasts** or **Episodes**. Outside country browsing, search uses the **Podcast country**. **Follow Online radio** uses the country set in **Preferences > Radio and podcasts**.

A podcast that is not in Apple's directory also works: paste its feed address (it starts with `http://` or `https://`) in the field and press `Enter`. The list opens its episodes, and you can subscribe with `Ctrl+D`.

### Import and export subscriptions

OPML is the format podcast apps use to carry subscriptions from one to another.

- **Import subscriptions (OPML)...** (the button right after the **Search by** field, or the same item in the **Actions...** menu) reads an `.opml` or `.xml` file and subscribes to its podcasts. KeyTune says how many were subscribed and how many you already had.
- **Export subscriptions (OPML)...** saves all your subscriptions to a file, `keytune-podcasts.opml` by default.

Subscriptions live in the KeyTune library, along with favorites and history. With the library turned off in **Preferences > Library**, you can't subscribe.

### How an episode plays

The episode goes into the current playlist with its name and the podcast's. It plays straight from the address the feed gives, like a file: you can seek forward and back. A video episode shows the picture.

The episode resumes from where it stopped, with the same rules as [Resume where you stopped](#resume-where-you-stopped), and also shows in **Library > Continue listening**. **Start the selected episodes over from the beginning** erases that point.

Downloading saves the episode file in the downloads folder, inside a folder named after the podcast.

## Equalizer

`Ctrl+Shift+E` (or **View > Equalizer**) opens the equalizer. The setting applies to everything KeyTune plays: all tabs, the ones you open later and the quick player.

### How to use it

The **Enable equalizer** box turns the effect on or off.

The **Preset** field (`Alt+T`) lists all the presets. The built-in ones carry the suffix *(built-in)*. When you choose one, **Preset description** (`Alt+I`) shows a note about the sound profile and **Preset summary** brings the preamp and the value of each band, so you can check before applying.

#### Management buttons

- **New...**: creates a custom preset from scratch. The editor asks for the name, the preamp and the gain of each band. Use it when you want a curve that doesn't exist among the built-in ones.
- **Edit...**: edits a custom preset. It only appears like this when the selected one is custom.
- **Save copy...**: when the selected one is built-in, this is the button that appears. It creates an editable version based on it, the right way to start from a ready-made preset and adjust.
- **Duplicate...**: copies a custom preset under another name, without touching the original. Doesn't apply to built-in ones.
- **Delete**: permanently removes the selected custom preset. Doesn't apply to built-in ones.

#### Equalizer just for one tab

A playlist can sound different from the others: audiobooks with the voice brought forward, for example. With it playing, open the equalizer and check **Use an equalizer just for this tab**. The **Target tab** field shows which playlist that is.

- Checked, the tab starts from the setting that was already in effect, and what you change stays in it.
- Unchecked, the tab follows the equalizer of all tabs again.

#### Preset editor

The editor has the name field, the **Preamp** (`Alt+P`) and one control per frequency band. Each band goes from -12.0 dB to +12.0 dB: positive values boost the frequency and negative ones cut it. The preamp adjusts the overall gain before all the bands.

### Built-in presets

KeyTune comes with 25 presets:

| Preset | Profile |
|---|---|
| Default | Neutral curve, keeps the original sound |
| Classical | Brings out definition and brightness without overdoing the bass |
| Club | Livelier bass and treble |
| Dance | More impact in the bass and sparkle at the top |
| Deep bass | Prioritizes sub-bass and bass, to give weight to the beat |
| Bass and treble | V-shaped curve, with strong bass and bright treble |
| Boosted treble | Highlights detail, vocals and overall brightness |
| Headphones | Balance designed for headphones, with a sense of clarity |
| Large room | Creates a more open, spacious feel |
| Live | Stage presence and ambience |
| Party | Curve for casual volumes and upbeat music |
| Pop | Clean vocals, brightness and bass |
| Reggae | More body in the bass, with relaxed mids |
| Rock | Guitar attack, snare and overall presence |
| Ska | Firm bass, with lively mids and highs |
| Soft | Calm listening, reduces harshness |
| Soft rock | Balance with a slight presence of voice and brightness |
| Techno | Beat, sub-bass and electronic sparkle |
| FM radio | FM radio sound: trims the deepest bass and highest treble and compresses the music so it sounds loud and steady |
| Full-bodied FM radio | Gentler FM radio, with light compression that keeps the beat and more body in the bass |
| AM radio | Old AM radio: mono, thin and muffled sound, mids only |
| Telephone | As if the music were playing on the other end of the line |
| Old vinyl | Warm old-record sound, with full bass and without the top-end sparkle |
| Neighbor's party | The music muffled behind the wall |
| Car sound system | Exaggerated sound-truck bass, with the music compressed |

The radio and ambience presets (from FM radio to Car sound system) also limit the frequency range, compress or mix the sound to mono. **Save copy...** keeps only the curve and the preamp, so the copy sounds without that compression.

### Preset dial

`Ctrl+Alt+.` moves to the next preset and `Ctrl+Alt+,` back to the previous one, from anywhere in the window, with the preset name spoken. With the equalizer off, the first turn only switches it on. The shortcuts can be changed in **Settings > Customize keyboard**.

### Special effect

In the **Effects** group, **Special effect** adds an effect on top of everything. It applies to every tab and works with the equalizer off.

- **None**: no effect.
- **8D audio**: the music goes around your head every 12 seconds: front, right, back and left. The delay between the ears and the head's shadow give the side; behind you, the sound gets darker. The music reverberates in a room, stronger when it is behind you. The bass does not move, so it keeps its strength. It is meant for headphones; on speakers the effect is lost. The sense of front and back varies from person to person.
- **Concert hall**: echo of a large hall, like a live show.
- **Immersive cinema**: simulates a movie theater over headphones. With 5.1 and 7.1 tracks, dialogue stays up front and the surround channels simulate fixed speakers around you. In stereo, the effect adds a sense of space while keeping dialogue up front.

For the *slowed + reverb* style, use **Concert hall** with lower speed and pitch.

### Compressor

**Compressor**, in the same group, narrows the gap between quiet and loud parts. It applies to every tab and works with the equalizer off.

- **Off**: the sound keeps its original dynamics.
- **Light**: holds back the peaks and evens out the volume without flattening the music.
- **Strong**: dense, loud sound, like a radio station.
- **Night mode**: for listening quietly. Soft parts come up and the loudest ones do not blast, good for late-night movies.

The FM radio presets already carry their own compression. With the compressor on as well, the sound gets even more compressed.

### Normalize volume

**Normalize volume**, in the **Effects** group, makes media recorded quietly and loudly play at a similar volume, so you do not have to change the volume for every track or episode. It applies to every tab, including the quick player, and works with the equalizer off.

The adjustment is made gradually, looking a few seconds ahead, so the music does not "breathe" with every beat. Because of that, with radio and other media played over the internet, the sound may take up to about 2 extra seconds to start while that stretch arrives, and the same happens after every jump. In recordings with a lot of background hiss, the hiss also comes up a little in the quiet parts.

Normalization comes before the compressor: with both on, the compressor works on a volume that is already even.

### ReplayGain

Many music programs, such as foobar2000, MusicBrainz Picard and rsgain, measure the loudness of each track once and store the adjustment in the file's tags: that is ReplayGain. **ReplayGain**, in the **Effects** group, plays each file with that adjustment. Only the volume of the whole track changes; the dynamics stay as recorded.

- **Off** (the default): the stored adjustment is ignored.
- **Per track**: each track plays at the volume measured for it, good for mixed playlists.
- **Per album**: the whole album goes up or down together, without changing the difference between the quiet track and the loud one on the same record. A file without the album adjustment uses the track one.

It applies to every tab, including the quick player, and works with the equalizer off. It has no default shortcut; **Change the ReplayGain mode** can get one in **Settings > Customize keyboard**.

ReplayGain and normalization never act on the same file together, so the volume is not adjusted twice. With both on, a file that has ReplayGain plays with it alone, and a file without ReplayGain, like a radio station or a YouTube video, keeps the normalization.

### Skip silence

**Skip silence**, in the same group, makes long pauses go by quickly. It is good for podcasts, lectures and audiobooks. Pauses longer than half a second and quieter than faint hiss play at 4 times the speed, and when the sound comes back, the speed returns to the one you chose. The media position and the resume point stay correct, because nothing is cut.

- Live radio and live streams, and other internet media with no duration, play normally: what has not been broadcast yet cannot be played ahead.
- Videos also play normally, so the picture does not run at 4 times the speed. An album cover does not count as video.
- During a crossfade or an AutoDJ mix, and at the end of a track that will have one, silence is not skipped, so the transition starts at the right time.
- Right after you jump back, the pause at that point may play normally once.
- At the start of speech after a pause, a very short piece may come out sped up.
- A pause with loud background hiss, or with hiss brought up by normalization or the compressor, may not be skipped.

Neither option has a default shortcut. To give them one, assign keys to the **Turn volume normalization on or off** and **Turn skip silence on or off** actions in **Settings > Customize keyboard**. When you switch either one, KeyTune speaks the new state.

With normalization on, AutoDJ no longer adjusts the volume of the next track in the mix, because both already play at a similar volume.

### Tips

- Lower the preamp if the sound starts to distort.
- To adjust a ready-made curve, use **Save copy...** on the built-in preset. To experiment without losing the current version, use **Duplicate...**.

## AutoDJ

AutoDJ mixes the playlist's tracks the way a DJ would, instead of cutting from one to the next. It is not part of the installer: KeyTune downloads the analysis libraries (`librosa`, NumPy, SciPy, Numba and PyAV) after you confirm, in **Preferences > Additional resources**. Once installed, **Playback > AutoDJ > Enable AutoDJ** turns it on and off.

It analyzes the current track and the next options in the background and picks the following one by energy, key, volume and tempo, avoiding repeating recent artists. When the rhythm is reliable, it aligns the beats of the two tracks during the overlap. The manual queue always takes priority. If the analysis is late, fails or isn't confident, the player uses the regular crossfade or moves on to the next track normally.

**Play playlist with AutoDJ** creates a separate tab, without touching the original playlist. The current track starts right away, and KeyTune keeps up to five songs prepared ahead. The tab has a reading field with the source, how many tracks are prepared, the analysis activity and the next transition: BPM, tempo adjustment and, when a regular transition is needed, the reason. Each item appears as played, playing, next or prepared.

The session controls swap the next track, recalculate the sequence, add files, pause or resume the preparation and end the session keeping the part already prepared. The same actions are in `Shift+F10`, on the list. The session is restored along with the player.

### AutoDJ for one playlist

Each playlist can have its own AutoDJ and its own crossfade. With the playlist open, use **Playback > AutoDJ > AutoDJ for this playlist...** or the same item in `Shift+F10`, on the list. The dialog has five fields: **AutoDJ**, **Profile**, **Transition length**, **DJ effects** and **Crossfade**. Each one starts at **Follow Preferences**, which says the value in use now; only what you change is kept in the playlist. **Profile**, **Transition length** and **DJ effects** are unavailable when that playlist's AutoDJ is off. The crossfade applies even without AutoDJ.

This way you can have, for example, a party playlist with AutoDJ on and an audiobook playlist with it off, without touching Preferences. When you switch to a tab that has its own settings, the screen reader says what it uses, such as "AutoDJ for this playlist: off". **Playback > AutoDJ > Enable AutoDJ** still changes the default; if the open playlist has its own choice, KeyTune says it stays as it is. The settings are restored with the player and go along when you save the playlist with `Ctrl+Shift+S`. Other players ignore that line of the file.

Profile, transitions and effects are in **Preferences > Playback > AutoDJ**; installation stays in **Additional resources**. See [Settings](#settings).

## Customizing the keyboard

**Settings > Customize keyboard** lists every player action with the shortcut in effect. The screen has two tabs: **Player shortcuts**, which work while the KeyTune window has focus, and **Global shortcuts**, which work from anywhere in Windows.

On each tab:

- **Filter actions** searches the action name, its category or the shortcut itself. Typing "volume" or "Ctrl+Shift" narrows the list.
- `Enter` on the list (or **Change shortcut**) opens a field that captures the combination you press. `Tab` leaves the field, `Enter` confirms and `Esc` cancels.
- `Delete` on the list (or **Remove shortcut**) leaves the action without a shortcut.
- **Restore default** gives the action its original shortcut back; **Restore all** does that for the whole tab.
- Nothing changes until you choose **Save**.

If the shortcut you pick already belongs to another action, KeyTune says which one and asks whether to hand it over; the old action is left without a shortcut. So two actions never share a shortcut.

A few keys cannot be used because they navigate and edit: `Tab`, `Shift+Tab`, `Ctrl+Tab`, `Esc`, `Enter`, `Alt+F4`, `Shift+F10`, `Ctrl+A`, `Ctrl+C`, `Ctrl+V`, `Ctrl+X` and `Ctrl+Z`.

A shortcut without `Ctrl` or `Alt` (such as `Space`, `P` or `Shift+Right arrow`) behaves like the default ones: it only acts with focus on the player. In the item list and in text fields the key still belongs to the control. Shortcuts with `Ctrl` or `Alt` act anywhere in the window except inside a text field.

The menus show the new shortcut, and `F1` lists what you changed at the end of the help.

### Global shortcuts

They work with KeyTune minimized, in the system tray or with another program in front. They stay off until you check **Enable global shortcuts** on the **Global shortcuts** tab. Windows only.

| Default shortcut | Action |
| --- | --- |
| `Ctrl+Alt+Shift+P` | Play or pause |
| `Ctrl+Alt+Shift+Right arrow` / `Left arrow` | Next track / previous track |
| `Ctrl+Alt+Shift+X` | Stop |
| `Ctrl+Alt+Shift+Up arrow` / `Down arrow` | Volume up / down (the new volume is spoken) |
| `Ctrl+Alt+Shift+I` | Announce status |
| `Ctrl+Alt+Shift+T` | Announce time |
| `Ctrl+Alt+Shift+K` | Show or hide KeyTune in the system tray |
| `Ctrl+Alt+Shift+M` | Minimize or restore the window |

Skip forward, skip back, shuffle, repeat mode, announce volume and bring KeyTune to the front come without a shortcut; you can set one on the same screen. Global shortcuts need `Ctrl`, `Alt` or the `Windows` key, otherwise the key would stop working in other programs. If another program already uses the combination, KeyTune tells you when you save, and that shortcut does nothing until you pick another one.

### System tray

**File > Hide to system tray** (or `Ctrl+Alt+Shift+K`, with global shortcuts on) hides the window and leaves an icon near the clock, and the music keeps playing. To reach the icon from the keyboard, use `Windows+B` and the arrows. `Enter` on the icon shows the window again; its context menu (`Shift+F10` or the applications key) has **Show KeyTune**, **Play or pause**, **Previous track**, **Next track**, **Stop**, **Announce status** and **Exit KeyTune**. When the window comes back, focus is where it was.

In **Preferences > General > System tray**, **When minimizing, hide to the system tray** does the same when you minimize, and **When closing, hide to the system tray** makes closing the window only hide it. With that option on, exit with **File > Exit** or **Exit KeyTune** in the icon menu. `Windows+D` and `Windows+M`, while another program has focus, only minimize KeyTune; it goes to the tray only when you minimize it while it has focus.

## Settings

Preferences open with `Ctrl+,` and are divided into eight tabs: **General**, **Playback**, **Accessibility**, **Library**, **Download**, **KeyTube**, **Radio and podcasts** and **Additional resources**.

### General

**Restore session on startup**, **Open KeyTube on startup** (unchecked by default and available only with the YouTube integration turned on in **Additional resources**; it opens the KeyTube tab together with the app), **Remember window size**, **Remember last used folder** and **Confirm on exit** do what the name says. **Use the quick player when opening files from Windows** comes checked and decides whether an audio file opened from File Explorer plays in the small window or in the main window (see [Listening to a file straight from Windows File Explorer](#listening-to-a-file-straight-from-windows-file-explorer)).

The **System tray** section has **When minimizing, hide to the system tray** and **When closing, hide to the system tray**; see [System tray](#system-tray).

The **File association** section (Windows) has the **Register as default player** button, which adds KeyTune to the File Explorer context menu for audio, video and playlist formats. **Open with KeyTune** replaces what is playing. **Add to KeyTune playlist** appends the selected audio and video files without interrupting the music, even when another player is the default. After registering, set the app as the default in the Windows settings if you want those files to open directly in it. **Unregister associations** undoes the registration, including both menu items.

The **YouTube links** section (Windows) makes KeyTune open the YouTube links clicked in other programs. Since Windows does not allow taking only those links, KeyTune registers as a browser and passes every other link on. **Browser for other links** chooses where they go; **The previous default browser** is the one that was the default before KeyTune. **Make KeyTune the default browser...** opens Windows **Default apps**, and **Stop receiving links** takes KeyTune off the browser list. See [Open YouTube links clicked in other programs in KeyTune](#open-youtube-links-clicked-in-other-programs-in-keytune).

The **Updates** section has **Update channel**. **Stable**, the default, gets only the regular versions. **Alpha (test builds)** also gets the test builds, which may have bugs; see [Get test builds (alpha channel)](#get-test-builds-alpha-channel).

### Playback

- **Play DJ effects during transitions**, **AutoDJ profile** and **AutoDJ transition length** apply when AutoDJ is on.

- **Crossfade (seconds)**: the audio overlap between tracks on the automatic change (0 to 12 s). Use 0 to turn it off. Only applies between audio files.
- **Apply crossfade when changing track manually**: with the option on, the crossfade also applies when you skip forward or back with the controls; by default, only at the natural end of the track. When an AutoDJ transition is ready, skipping forward uses that plan even with the option off.
- **Audio device**: the sound output. *System default* follows the main Windows device.
- **Disable video output (play audio only)**: plays only the audio, including from video files and live broadcasts. Avoids external video windows. `Ctrl+Alt+V` toggles it at any time.
- **Announcer** group: with **Announcer mode: say each song over the start** checked, a voice says the track name like on the radio ("You're listening to..., on KeyTune FM"). The music comes in, drops gradually, and comes back gradually when the voice ends. With crossfade or AutoDJ, the voice waits for the transition between tracks to end. For a local file named "Artist - Track", the announcer says both. **Speech engine** chooses between the Windows 10 and 11 voices (OneCore) and the SAPI 5 ones, which include those from other 64-bit programs. **Announcer voice** lists the engine's voices; **Automatic** follows KeyTune's language. **Speech rate**, **Speech volume** and **Listen to a sample now** complete the setup. The voice plays on the audio device chosen in KeyTune. The track change announcement is still spoken: to avoid hearing the name twice, uncheck it in the list of spoken announcements. It comes off.
- **Speak subtitles**: speaks each line of a local file's subtitles when it appears. On by default. `Ctrl+Alt+G` toggles it during playback, and **Playback > Audio and subtitles > Speak subtitles** does the same. KeyTune loads the subtitle file with the same name as the video, including `name.pt-BR.srt`, and an embedded subtitle, such as one in an MKV. **Playback > Audio and subtitles > Load subtitle file...** opens an SRT, ASS, SSA or VTT file, and **Playback > Audio and subtitles > Choose subtitle...** lists the tracks, with language and title, including **None**. Each line is spoken once, without formatting marks. Pausing and resuming does not repeat it; a seek speaks the line at the new position. An image subtitle, such as PGS or VobSub, has no text: KeyTune says so. YouTube, radio and the quick player are left out.
- **A new line interrupts the previous one**: on by default, so the new line replaces the one still being spoken. Off, it waits for the previous line to finish. It does not change **Interrupt the screen reader speech**. With **Enable accessibility announcements** off, subtitles stay silent too; announcement categories do not affect them.

The **default volume**, the **volume** and **seek** steps (how much each arrow changes), the **default repeat** and **shuffle** for new playlists also do what the name says. In the **Opened files** group, **Play opened files without adding them to the playlist** comes checked and decides whether `Enter` on a file in the folder explorer and a file opened from Windows play in a separate tab, **Outside the playlist**, or go into the current playlist (see [Folder explorer](#folder-explorer) and [Listening to a file straight from Windows File Explorer](#listening-to-a-file-straight-from-windows-file-explorer)).

With AutoDJ installed, there are two more options: **AutoDJ profile** (*Smooth* makes a long, balanced mix; *Party* concentrates the bass swap in the middle and raises the energy gradually; *Electronic* uses sharper cuts and a faster swap, designed for strong beats) and **AutoDJ transition length** (8, 16 or 32 beats, independent of the regular crossfade).

### Accessibility

The first option is **Enable accessibility announcements**. It is the master switch: when off, the player says nothing by itself; when on, your choice for each notice in the **Notices that speak** list applies. See [Accessibility features](#accessibility-features).

**Interrupt the screen reader speech** comes off: the announcement waits for the reader to finish what it is saying instead of cutting it off. When on, the announcement speaks at once, over it. **Speak event notices while KeyTune is active** decides whether the notices that arrive by themselves speak while you are in the KeyTune window; when off, they only speak with KeyTune in the background (the sounds keep playing). The **Notices that speak** list turns each kind of notice on or off separately: playback (pause, resume, start and end of the file, audio device); track change and SponsorBlock (the track that started and the skipped or muted segments); speed and pitch when they change; modes turned on or off (shuffle, repeat, equalizer, AutoDJ); navigation (tabs, start and end of lists, opening items); progress (loading, searching, starting); confirmations (copied, saved, added, removed); errors and unavailable actions; chapter that started during playback; new live chat messages; message sent or chat ended; new YouTube notifications; finished download; and sleep timer warnings. Only the last six, which arrive by themselves, follow the option to speak while KeyTune is active. All of them come on. Announcements requested with `T` (time), `V` (volume) and `S` (status) follow only the master switch. When monitoring is enabled, volume changes follow the **Playback** category. The notices that dialogs give about themselves (for example, when you turn on an option in Preferences) follow only the master switch.

The **Alert sounds** group has **Play alert sounds**, which turns all of them on or off at once, **Alert sounds volume** and the **Sounds that play** list, with one box per sound: `Space` turns the item's sound on or off and, when turned on, it plays so you know which one it is. Below the list, **Listen to the sound** (`Alt+L`) plays the selected item's, **Choose a file for the sound...** (`Alt+F`) puts an audio file from your computer in its place and **Back to the original sound** (`Alt+B`) undoes the change. The chosen file is copied into KeyTune's data and cut at 5 seconds; with FFmpeg installed any audio format works, without it only 16-bit WAV. They are short sounds, each for one event:

- **Live chat**: a new message, a paid message, a message from someone else that mentions your name, a message sent and the chat ending. When several messages arrive together, only one sound plays, the one for the most important: the one that mentions your name, then the paid one.
- **YouTube account**: a new notification, liking, removing the like or disliking, and an action that worked or failed (commenting, subscribing, voting, marking a notification as read).
- **Lists**: up arrow on the first item or down arrow on the last, a folder or list opened, going back to the previous one and more items being loaded.
- **Welcome screen**: the first time KeyTune opens, its sound plays through and only then the screen appears.
- **Player**: KeyTune opened and KeyTune closed (on closing, the window goes away at once and the program ends when the sound finishes, in about 1 second), the welcome screen, a new KeyTune update, a tab opened or closed, an item put in the playback queue or taken out of it, a finished download, the sleep timer warning that little time is left and a confirmation question asked by the main window.

Their volume does not depend on the media volume, and they play even when the window is in the background; the Windows notification arrives without an extra sound so it does not clash with KeyTune's sound.

### Library

Controls the [smart library](#smart-library). Turning off **Enable the smart library** deactivates the whole feature and disables the other options.

- **Automatically index folders opened in the browser**: when you open a folder, its media goes into the index in the background.
- **Keep a local playback history** and **Plays kept in the history** (50 to 20000): over the limit, the oldest drop out.
- **Remember the position of long media**, **Minimum duration to remember the position** (1 to 240 minutes) and **Margin ignored at the start and at the end** (5 to 300 seconds): see [Resume where you stopped](#resume-where-you-stopped).
- **Entries kept in the cache** (100 to 100000): how many metadata items and audio analyses are kept.

### Download

Sets the defaults for `Ctrl+Shift+B`:

- **Default download type**: **Audio** or **Video**.
- **Audio quality**: **Original (no conversion)** keeps the audio as YouTube delivers it; **M4A (AAC)** takes the audio YouTube already has in M4A, without conversion and without needing FFmpeg, at a quality slightly below Original (YouTube's Opus usually has a higher bitrate); from a site without M4A, the audio is converted with FFmpeg; **MP3** (128, 192, 256 or 320 kbps) and **FLAC (lossless)** convert the audio and require FFmpeg.
- **Audio sample rate**: **Original**, 44100 Hz or 48000 Hz. Only applies when the audio is converted. YouTube delivers 44.1 or 48 kHz, so higher rates would bring no quality gain.
- **Video quality**: **Best available** or a maximum height from 2160p to 144p. If the chosen height doesn't exist, the video is downloaded in the best quality available.
- **Download folder**: where the files are saved. The default is **Downloads\KeyTune**, in your user folder.
- **Always show the dialog when downloading**: on (the default), each download opens the confirmation dialog; off, the download starts right away with the options from this tab.

### KeyTube

Gathers the YouTube and YouTube Music options. They only take effect with the integration turned on in **Additional resources**.

**Library**

- **Items loaded at a time**: how many items each list of the tab brings with each load (5 to 200). It applies to the library playlists, search results, the tracks of a playlist and comments. Smaller values open faster; at the end of the list, the player loads more.
- **Custom mixes to discover**: the maximum number of items scanned on the YouTube Music home to find personalized mixes (5 to 200). Smaller values make syncing faster.

**Playback**

- **Play related tracks at the end of the playlist**: when the last YouTube Music track ends, or when you ask for the next one while on the last, the player fetches related tracks (the YouTube Music radio) and keeps playing, with no pause between one and the next. The `A` key turns it on and off during playback. Tracks that are already in the playlist don't come in again.
- **Save what I listened to and watched in the YouTube history**: on by default. When you listen to a YouTube Music track or watch a YouTube video long enough (about 30% of the duration, between 15 and 30 seconds), the player marks it in your account's history. Regular YouTube videos need YouTube.js turned on. Turn it off to play without recording anything.

**YouTube account**

- **Announce new notifications**: how often KeyTune checks your YouTube account's notifications and speaks the ones that arrived: every 5, 15 (the default), 30 or 60 minutes, or **Never**. Requires a connected account and YouTube.js turned on. See [YouTube notifications](#youtube-notifications).
- **Use the Windows notification while KeyTune is in the background**: on by default. With the window minimized, in the tray or behind another one, the new-notification notice goes to the Windows notification center instead of being spoken by KeyTune.

**Language and region**

- **Content language**: the language requested from YouTube in searches and in the texts it returns (counts, dates). The default is **Same as KeyTune**. With **Same as KeyTune**, changing the **Interface language** changes the content language at once, even before the player reopens. It applies to YouTube searches and lists, including the titles a channel has translated; YouTube Music searches use only the region. A list that is already open stays as it came: open it again to see it in the new language.
- **Content region**: the country used in YouTube and YouTube Music searches. With **Automatic**, YouTube decides from your connection.
- **Audio of dubbed videos**: some videos come with the original audio and dubs. Here you choose what plays: **Whatever YouTube delivers** (the default), **The video's original** or the dub in a language. Videos without the requested track play normally. A track that isn't the default goes through yt-dlp and takes a few seconds longer to start.

### Radio and podcasts

- **Radio country**: the country that opens the home of the **Online radio** tab and that appears as a search option. With **Automatic (follow the system)**, the country set in Windows applies. A country that isn't on the list can be set in the tab itself, in the country's actions menu.
- **Podcast country**: **Follow Online radio** uses the same country as radio for search and top podcasts. You can also choose a different country.

### Additional resources

Gathers the optional YouTube and AutoDJ integrations and libraries. Before the first download, KeyTune shows a dialog with all the components that will be installed.

**YouTube components**

- **Enable the YouTube and YouTube Music integration**: downloads and keeps the `yt-dlp` executable, the necessary Python packages and, if there isn't a compatible one, a portable Node.js for the EJS resolver. Without this, KeyTube doesn't work. The first time, the download may take a few minutes and requires internet. When you turn it off, the files already downloaded stay in place.
- **Update the components automatically**: checks for and applies updates at the interval set below. Only available with the integration turned on.
- **Use the nightly version of yt-dlp (recommended)**: downloads `yt-dlp` nightly builds. YouTube changes its extraction mechanisms often, and the nightly usually gets fixes before the stable channel.
- **Use YouTube.js (recommended)**: improves resolution and playback. Installs YouTube.js and uses the same Node.js 24 or higher prepared for `yt-dlp`, which stays as a fallback. The package is part of the periodic update check.
- **Update interval (hours)**: how often the player tries to update the dependencies when KeyTube is opened (1 to 720 h). Only available with automatic update turned on.

**AutoDJ**

- **Download resources and enable AutoDJ**: downloads `librosa`, NumPy, SciPy, Numba and PyAV separately; they don't come in the installer. When you turn it off, the downloaded files stay in place.

## Accessibility features

KeyTune was designed for screen readers and for keyboard-only use:

- focus avoids unnecessary jumps to the native video area;
- states and navigation are announced when accessibility support is available;
- fields, buttons, lists and groups have names and descriptions readable by screen readers.

If you use a screen reader, `T`, `V` and `S` (see [Playback shortcuts](#playback-shortcuts)) and the quick help `F1` help you find your bearings without depending on the automatic announcements. Those announcements, such as track change, tab change and volume change, can be turned on or off in `Ctrl+,` > **Accessibility**.

Favorites and ratings are spoken together with the item, and details, comments and plugin permissions appear in reading fields with a label. The screen reader also announces the name of the group when focus enters it.

## Updates

On startup, KeyTune can check for updates on its own. To check at any time, use **Help > Check for updates**.

When there is a new version, the app shows the release notes, the file name and the download size before asking for confirmation. If you accept, it downloads the package, shows the progress and asks for permission to install when the file is ready. The notes come in the interface language.

On the portable version, the downloaded file is `KeyTune-Portable.zip`. `KeyTuneUpdater.exe` replaces the files in the folder after the player closes and does not use the installer. If file replacement fails, the updater tries to restore and reopen the previous version. See [Portable version](#portable-version).

To read what changed in each version, including earlier ones, use **Help > Change history**: choose a version in the tree, expand it with Right Arrow, and select a topic. Tab or Enter goes to the text on the right. The update dialog uses the same tree.

### Get test builds (alpha channel)

KeyTune has two update channels. On **Stable**, the default, it offers only the regular versions. On **Alpha (test builds)**, it also offers the test builds, published with every change to the code, before they become a stable version. They bring new features first, but they may have bugs.

1. Press `Ctrl+,` and stay on the **General** tab.
2. In the **Updates** group, choose **Alpha (test builds)** in **Update channel**.
3. Activate **Save**. KeyTune warns that test builds may have bugs and asks whether you want to switch. Answer **Yes**.

From then on, the update check offers the newest version between the stable one and the alpha. An alpha version has a number like `2.7.0-alpha.12`, and the update window says it is a test build. If you install an alpha downloaded straight from GitHub, KeyTune already starts on the alpha channel.

To go back, choose **Stable**. KeyTune does not install a version older than the one you have: you keep the installed alpha until a stable version newer than it comes out, and from then on you get only stable versions.

## Troubleshooting

**Start with the diagnostics.** **Help > Diagnostics > Run diagnostics...** tests what KeyTune needs to play: the MPV library and its Windows dependencies, starting the player, the audio devices, `yt-dlp`, Node.js, YouTube.js, FFmpeg, the YouTube account and, by resolving a real public video, whether YouTube answers YouTube.js and `yt-dlp`. The report opens in a reading box, with the problems first and, for each one, what to do. **Copy report** puts the text on the clipboard, to attach to a bug report. The diagnostics only read and test; they do not install or change anything.

Under **Help > Diagnostics > Configure logs...**, set up diagnostic logging investigate problems. **Record diagnostic logs** writes a log file, in English, to the data folder, useful to attach to a bug report. **Detail level** goes from *Errors only*, the quietest, to *Debug*, which produces large files. **Open log folder** takes you to them.

If the player cannot start when KeyTune opens, the same diagnostics run by themselves, show the reason, and the app then closes.

**The app doesn't open properly.** Check that the installation finished without errors (reinstalling with the latest installer fixes most cases) and that the system has permission to access the files or folders you tried to open.

**The player can't find the MPV runtime.** Check that it is in one of these places: an `mpv/` folder next to the executable, `MPV_HOME`, `MPV_DLL_DIR`, the cache saved from the previous run or a compatible Chocolatey installation.

**File association doesn't work as expected.** There are two separate steps. First, KeyTune must be registered as an option (during installation, or later in **Settings > Preferences > General > Register as default player**). Second, it must be chosen as the default app for those formats in the Windows default apps settings. Registering alone doesn't make KeyTune the default. The same registration adds **Add to KeyTune playlist** to the context menu. If that item is missing, register again.

**KeyTube doesn't load or shows dependency errors.** Open `Ctrl+,` > **Additional resources** and confirm that **Enable the YouTube and YouTube Music integration** is checked. The initial download may take a few minutes and requires internet. If the dependencies are already installed but the search or loading fails, use the nightly version of `yt-dlp`, in the same preferences: it usually gets fixes before the stable channel.

**A conversion failed.** Confirm that the file opens normally in the player and that the destination folder accepts writing. FFmpeg's message is shown and announced; corrupted files or files in unusual formats may not be converted.

**A download or a live broadcast doesn't work.** Confirm that **Additional resources** are turned on and up to date (`yt-dlp` changes often to keep up with YouTube). For a download, also confirm that the folder exists and accepts writing. Error 429 indicates a temporary YouTube block for too many requests: wait a few minutes and try again.

**An online radio station doesn't play or the list doesn't open.** The Radio Browser directory and the stations themselves are sometimes offline. Try another station from the list, or go back to the list and open it again.

**The YouTube account shows as disconnected, or the player asks you to connect again.** The browser replaced the cookies KeyTune had kept; see [Why the connection drops](#why-the-connection-drops-cookie-rotation). Export a new `cookies.txt` from a private window, as in [Connect with a cookies.txt](#connect-with-a-cookies-txt-recommended), and connect again. If the library comes up empty or belongs to someone else, the session has more than one Google account: connect again and choose the right one.

**A YouTube video does not play and KeyTune mentions an age restriction.** YouTube only releases these videos to an account with confirmed age. Connect the account in the KeyTube tab (`Ctrl+Shift+Y`), under **Account and library** > **Connect account...**, using an account that has already confirmed its age on YouTube. They play with medium-quality video.

**Other problems.** Turn on log recording in **Help > Diagnostics > Configure logs...**. With **Record diagnostic logs** on and the level set to *Debug*, the player writes detailed information to `keytune.log`, in the data folder. **Open log folder** takes you to the file. If you report the problem, attach the log to the issue.

## Plugins and marketplace

Open **Plugins > Manage plugins...** to install a `.ktplugin` file or choose **Open marketplace**. Select a plugin, check the author, version, source, permissions and isolation and confirm with **Install and enable**. The manager also enables, disables and uninstalls plugins.

The actions plugins add are in **Plugins > Plugin actions**. Plugins can also offer tabs and screens. Install only code from authors you trust: running in a separate process is not a security sandbox. The verification badge indicates a provenance review, not a security guarantee.

The [development and API 3.0 guide](plugins.en.md) covers the manifest, permissions, methods, events and publishing. It ships with the player and can be read offline; external links require internet.

## For developers

KeyTune is an open-source project. The repository, issues, pull requests and releases are at [github.com/ed-fe/KeyTune](https://github.com/ed-fe/KeyTune). The source of this manual is at [docs/manual.en.md](https://github.com/ed-fe/KeyTune/blob/main/docs/manual.en.md).

To run the project from source, install the dependencies with `uv sync` and open the player with `uv run keytune`. The writing rules for the manual, changelog and commits are in `.github/instructions/writing.instructions.md`.
