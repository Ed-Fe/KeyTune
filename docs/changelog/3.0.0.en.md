## [Unreleased]

### Added

#### Updates and help

- **Simpler preferences**: Radio and podcasts share one category. Podcasts can follow the radio country or use a separate setting. On Windows, the AutoDJ profile, transitions and effects are under Playback, and logs are under Help > Diagnostics.

- **KeyTune for Android**: stable releases and Android alpha builds ship `KeyTune-Android.apk`, the app for phones with Android 8 or newer, with the library, playlists, radios, podcasts, KeyTube and the equalizer, built for TalkBack. It checks for updates on its own on the channel you choose, stable or alpha, as on Windows. If you installed the GitHub test APK, uninstall KeyTune from your phone once to move to the published version; the settings and lists on that device are erased.
- **Alpha update channel**: in **Preferences > General**, in the **Updates** group, **Update channel** chooses between **Stable**, the default, and **Alpha (test builds)**. On alpha, KeyTune also offers the test builds, published when the platform changes, and selects the newest stable or alpha release with the right file. They may have bugs, and KeyTune warns about that when you switch channels. On stable, nothing changes: test builds are never offered.
- **Change history by topic**: in the update dialog and under **Help > Change history**, expand a topic in the tree with Right Arrow and read its text with Tab or Enter.

#### Downloads

- **Downloaded file names**: number tracks in playlist order or customize the file name with a preview in the download dialog.

#### KeyTube

- **Connect the account through KeyTune's browser (Windows)**: the **Connect to YouTube** dialog has a new **Sign in through KeyTune's browser** mode. KeyTune opens Chrome, Brave or Edge in a separate profile, at music.youtube.com; you sign in to the account and close the window to finish. It keeps only the YouTube cookies, deletes the profile and comes back to the front. It works on Windows, where the direct export from those browsers usually fails, it needs no extension, and the connection lasts like a `cookies.txt` exported from a private window.

#### Radio and podcasts

- **Podcasts**: `Ctrl+Shift+P` (or **View > Podcasts in a tab**) opens a tab to search for podcasts and episodes in Apple's free directory, or open a feed by pasting its address. The list follows the online radio model. The home has your subscriptions, their new episodes, what was left halfway, the recently heard and the most popular in your country. `Ctrl+D` subscribes or unsubscribes, `Ctrl+C` copies the address, `F5` reads the feed again and `Ctrl+Shift+B` downloads the selected episodes. An episode resumes where it stopped and shows in **Continue listening**. Subscriptions can be imported and exported as OPML.
- **Publish a radio station to the directory**: in the **Online radio** tab, **Add radio to the directory...** (the button next to **Add radio manually...**, or the same item in the **Actions...** menu) registers the station on Radio Browser. The listing is public and KeyTune cannot undo or edit it. If the address already exists, KeyTune says the name of the station that is already there and does not send it. If the directory refuses, the check fails, or the answer does not arrive after sending, it shows what happened and asks whether you want to return to the form, with No selected. When the answer does not arrive, search for the station before trying again.

#### Playback and AutoDJ

- **A-B repeat**: `L` marks the start of a section, `L` again marks the end and the section starts repeating, and one more `L` turns it off. `Shift+L` repeats from the bookmark the media is at to the next one. While the section repeats, the next track doesn't start, and neither does the crossfade. The items are in **Playback > Chapters, bookmarks and A-B repeat**.
- **Announcer mode**: in **Preferences > Playback**, in the **Announcer** group, a voice announces each song over its start, with the music dropping gradually. With crossfade or AutoDJ, the voice waits for the transition to end. You can choose the speech engine, the voice, the rate and the volume, and listen to a sample.
- **Per-playlist AutoDJ**: **Playback > AutoDJ > AutoDJ for this playlist...** (also in `Shift+F10` on the list) turns AutoDJ on or off in that playlist only and picks its profile, transition length, DJ effects and crossfade. Anything not changed follows Preferences. When you switch tabs, the screen reader says the AutoDJ of a playlist that has its own settings. The choice comes back with the player and goes along when you save the playlist.
- **Chapters**: `Page Up` and `Page Down` go to the previous and the next chapter in M4B audiobooks, MP3 podcasts and videos, YouTube included, and `Ctrl+Alt+P` opens the chapter list to go straight to one. While the media plays, KeyTune says the name of each chapter that starts; the announcement has its own category in **Announcements that speak**.
- **Bookmarks**: `Ctrl+M` marks the current point of the track, `Shift+Page Up` and `Shift+Page Down` move between bookmarks and `Ctrl+Alt+M` opens the list, where you can go, create, rename and delete. They are saved for each file or link and work for the same YouTube video on any link. The items are in **Playback > Chapters, bookmarks and A-B repeat**.
- **Synced lyrics**: when LRCLIB has synced lyrics, the lyrics panel (`Ctrl+Alt+L`) follows the song. **Current line** shows the part that is playing, the cursor of the lyrics field moves to it while focus is outside the field, and **Read the current line aloud** (`Alt+U`) makes the screen reader speak each line as it starts. Without synced lyrics, the panel shows the plain lyrics, as before.
- **Save a copy with the current effects**: `Ctrl+Alt+S` (or **Playback > Speed and pitch > Save a copy with the current effects**) saves a copy of the file that is playing with the pitch, speed, equalizer and other effects that are on. The **Save copy** dialog has a **Pitch in semitones** field (from -12 to +12, starting at the player's pitch) to save at another pitch without touching the player, a checked box for each other effect and the folder choice. The copy keeps the original's format, quality, cover and tags, and its name says what changed, like `Song (pitch +2, 1.25x).mp3`. The original is never changed. The dialog opens even with no effect on, so you can save with only a different pitch.

#### Equalizer and effects

- **FM radio presets in the equalizer**: **FM radio** imitates the sound of an FM station, with a limited frequency range and the music compressed to sound loud and steady. **Full-bodied FM radio** is the gentler version, with light compression that keeps the beat and more body in the bass.
- **Compressor**: the equalizer tab has a new **Compressor**, with **Light**, **Strong** and **Night mode**. It applies to every tab, including the quick player, and works with the equalizer off. Night mode brings up the quiet parts without letting the loud ones blast.
- **Normalize volume**: in the **Effects** group of the equalizer tab, makes media recorded quietly and loudly play at a similar volume. It applies to every tab, including the quick player, and works with the equalizer off. With radio and other media over the internet, the sound may take up to about 2 extra seconds to start.
- **Skip silence**: in the same group, plays the long pauses in podcasts and audiobooks at 4 times the speed, without cutting anything, so the position and the resume point stay correct. Live radio and videos play normally, and silence is not skipped during a crossfade or an AutoDJ mix, nor at the end of a track that will have one. Neither option has a default shortcut; you can assign one in **Settings > Customize keyboard**.
- **ReplayGain**: in the **Effects** group of the equalizer tab, **ReplayGain** plays each file with the volume adjustment stored in its tags, **Per track** or **Per album**. Only the volume of the whole track changes, without touching the dynamics. With normalization also on, a file that has ReplayGain plays with it alone, and the others keep the normalization, so the volume is never adjusted twice. It starts off.
- **Ambiences in the equalizer**: new presets **AM radio**, **Telephone**, **Old vinyl**, **Neighbor's party** and **Car sound system**.
- **Special effect**: the equalizer tab has **8D audio** and **Concert hall**, in the new **Effects** group, together with the compressor.
- **Preset dial**: `Ctrl+Alt+.` and `Ctrl+Alt+,` move to the next or previous preset.

#### Library

- **Tag editor**: `Ctrl+I` (or **File > Edit tags...**, also in the context menu of the lists) changes the title, artist, album, track number and cover of MP3, FLAC, Ogg, Opus and M4A files. With focus on a list, it edits the selection; on the player, the current media. With several files, an empty field keeps each file's value, and **Number the tracks in list order** numbers the selection. Only what changed is written. The file that is playing resumes from the same point after it is written.
- **Edit tags (Windows and Android)**: use **Apply to** to edit all selected tracks or just one. Tick **Clear** to remove a field; leave it empty to keep it. On Android, expand the field to edit in the list.
- **Year in review**: **Library > Year in review...** sums up your year in music from the history: most played tracks and artists, listening time, favorite month and weekday and the first track of the year.

#### Accessibility and shortcuts

- **Spoken subtitles**: with a local film or video, KeyTune speaks each subtitle line when it appears. That includes the subtitle file with the same name as the video (also `name.pt-BR.srt`), a file chosen in **Playback > Audio and subtitles > Load subtitle file...** (SRT, ASS, SSA or VTT) and an embedded subtitle, such as one in an MKV. **Playback > Audio and subtitles > Choose subtitle...** switches the track, including **None**. `Ctrl+Alt+G` turns reading on and off. An image subtitle, such as PGS or VobSub, is announced as having no text. In **Preferences > Playback**, **Speak subtitles** and **A new line interrupts the previous one** store the default. With accessibility announcements off, subtitles stay silent too. YouTube, radio and the quick player are left out.
- **Shortcuts on more fields**: in the **Online radio** tab, **Search for a radio station or paste an address** (`Alt+E`) and **Where to search** (`Alt+W`); in **KeyTube**, **Search or paste a link** (`Alt+E`), **Where to search** (`Alt+W`) and **Type** (`Alt+T`); in the **Equalizer**, **Preset** (`Alt+T`), **Preset description** (`Alt+I`) and, in the preset editor, **Preamp** (`Alt+P`); in **Preferences > Accessibility**, **Listen to the sound** (`Alt+L`), **Choose a file for the sound...** (`Alt+F`) and **Back to the original sound** (`Alt+B`). In KeyTube, the **Refresh access...** button moved to `Alt+S`, so it no longer shares a letter with **Refresh library**.

#### Other additions

- **Hidden surprises**: KeyTune now has a few secrets. Happy hunting!

### Changed

#### Radio and KeyTube

- **Sounds in the radio lists**: the **Online radio** tab now plays the same notification sounds as KeyTube when opening a list, going back to the previous one and loading more items.
- **Radio languages in a single list**: in **Online radio > Languages**, each language appears once, named in the interface language, and opens all its stations in a single list. Before, the same language showed up in several items, such as "portuguese", "brazilian portuguese" and "português", spread over several pages. The station details box also shows the language with these names.
- **Esc in the radio and KeyTube tabs**: when you open the tab again after closing it with `Esc`, the list comes back on the same item and, if the focus was on it, the focus goes back to the list. Before, the selection went back to the first item and the focus landed on the search field.
- **Radios and KeyTube**: the **In** box next to the search field is now called **Where to search**.
- **YouTube folder without an account**: in KeyTube, with no account connected, the **YouTube** folder shows only **Connect YouTube account...**, which opens the connection. Once the account connects, its folders take that row's place. In the **YouTube Music** folder, without the account, the same row takes the place of Your playlists and mixes, Liked and YouTube Music history, as on Android. Before, these folders showed up and each one asked for the account when opened.

#### Chapters and lyrics

- **View chapters of the current media**: it now works for any media with chapters, has the `Ctrl+Alt+P` shortcut and opens the list in a window, without leaving the player. Before, it only worked with YouTube videos and opened the KeyTube tab.
- **Lyrics search**: LRCLIB is now queried by the artist, the title and the length of the track, and video title decorations such as *(Official Video)* are left out. This finds the right version of the song more often.

#### Library

- **Playback history like YouTube's**: `Ctrl+Shift+H` opens on the new **Recent** view, with one line per item and the most recent on top. Playing it again moves the item up instead of repeating the line. It replaces **Grouped by media**. The **When** column says "today", "yesterday" or the weekday up to a week back, and the **Type** column, in place of **Source**, says whether it is a local file, YouTube video, YouTube Music, podcast, radio or link. Before, every YouTube video showed as YouTube Music and podcasts as remote media.
- **Keys and focus in the history**: **Add to queue** moved to `Alt+A` and **Remove** to `Alt+M`, because two letters were repeated. Changing the view in the **View** field no longer moves the focus to the list, so you can go through the views with the arrow keys.

### Fixed

#### KeyTube

- **Search when closing KeyTube**: closing the tab clears the search, what you opened from it, and the text in the field. Opening the tab again does not bring that search back. Other lists stay where they were.
- **Time announced with T**: on some YouTube tracks the spoken time stayed at 0:00 while the music was already playing. When the file position does not move, T uses the playback clock.
- **Skipping one track**: a late end from the track you just left no longer advances the playlist again.
- **Opening YouTube Music tracks**: YouTube.js had stopped opening tracks, because YouTube started asking for proof that you are not a bot and cutting the file short, so every track waited 8 to 9 seconds for yt-dlp. It now asks for the audio the same way yt-dlp does, and the track opens in under 1 second. yt-dlp takes over when YouTube.js cannot: age-restricted videos, scheduled streams, or when YouTube blocks YouTube.js or it stops responding. After 3 failures in a row, KeyTune uses only yt-dlp for 5 minutes instead of waiting for YouTube.js to fail on every track. Fetching the next track ahead of time also no longer competes for the processor with the track you asked for.
- **YouTube live streams**: a live stream now starts in about 1 second, also when reconnecting after a drop. It used to take about 8 seconds, because it always went through yt-dlp. When yt-dlp still has to step in, it also opens the live stream after KeyTune switched profiles because YouTube refused one; before, in that case, it failed saying yt-dlp did not return a compatible stream.
- **yt-dlp taking too long to respond**: with KeyTune in English or Spanish, when yt-dlp took too long to open a YouTube track, it did not try again and the track failed. Now it tries once more in any language, as it already did in Portuguese.
- **Skipping a YouTube Music track with crossfade**: with crossfade on manual track changes turned on, skipping to a track not yet loaded could leave KeyTune for several seconds without changing the title or announcing anything, and you had to press `Home` and `Space` to get it going. Now the track starts right away when it still has to be loaded; while a crossfade is waiting, `Space` or `Home` move the selection back to the track that keeps playing.

#### Playback and AutoDJ

- **Time after switching media**: when you opened another link or track, the time bar and `T` kept the position and duration of the previous media until the new one started. While the new one loads, the bar says **Time: loading media.** and `T` says it is still loading.
- **Track that fails to play**: with crossfade on, a track that failed as it came in stopped the playlist instead of moving on to the next one. Now, when the playlist moves on, by itself or with **Next** and **Previous**, a track that never starts playing, or plays for less than 5 seconds and stops, is skipped in the same direction, up to 5 in a row. This also covers the track coming in with the crossfade, before or during the transition, and a stream that opens and then stalls waiting for the network. A track that had been playing for longer and drops is not skipped: KeyTune reports the error.
- **Previous in shuffle mode**: **Previous** jumped to some point of the order instead of going back to the track you heard before. Now it goes back through the tracks you heard and, at the first one, stops there; with **Repeat playlist**, it goes on to the last track of the shuffled order.

#### Accessibility

- **Equalizer preset editor description**: when it opens, the screen reader now reads only the introduction, without the help texts and band labels.

#### Lyrics

- **Lyrics without internet**: the panel said the lyrics did not exist when the problem was the missing connection. It now says it could not look them up and tries again when you reopen the panel.
- **Lyrics panel**: `Esc` closes the panel with focus on the **Copy full lyrics** button too, not only on the lyrics field.
