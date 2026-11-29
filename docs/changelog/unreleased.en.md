## [Unreleased]

### Added

- **Podcasts**: `Ctrl+Shift+P` (or **View > Podcasts in a tab**) opens a tab to search for podcasts and episodes in Apple's free directory, or open a feed by pasting its address. The list follows the online radio model. The home has your subscriptions, their new episodes, what was left halfway, the recently heard and the most popular in your country. `Ctrl+D` subscribes or unsubscribes, `Ctrl+C` copies the address, `F5` reads the feed again and `Ctrl+Shift+B` downloads the selected episodes. An episode resumes where it stopped and shows in **Continue listening**. Subscriptions can be imported and exported as OPML.

- **Publish a radio station to the directory**: in the **Online radio** tab, **Add radio to the directory...** (the button next to **Add radio manually...**, or the same item in the **Actions...** menu) registers the station on Radio Browser. The listing is public and KeyTune cannot undo or edit it. If the address already exists, KeyTune says the name of the station that is already there and does not send it. If the directory refuses, the check fails, or the answer does not arrive after sending, it shows what happened and asks whether you want to return to the form, with No selected. When the answer does not arrive, search for the station before trying again.

- **FM radio presets in the equalizer**: **FM radio** imitates the sound of an FM station, with a limited frequency range and the music compressed to sound loud and steady. **Full-bodied FM radio** is the gentler version, with light compression that keeps the beat and more body in the bass.

- **Compressor**: the equalizer tab has a new **Compressor**, with **Light**, **Strong** and **Night mode**. It applies to every tab, including the quick player, and works with the equalizer off. Night mode brings up the quiet parts without letting the loud ones blast.

- **Normalize volume**: in the **Effects** group of the equalizer tab, makes media recorded quietly and loudly play at a similar volume. It applies to every tab, including the quick player, and works with the equalizer off. With radio and other media over the internet, the sound may take up to about 2 extra seconds to start.
- **Skip silence**: in the same group, plays the long pauses in podcasts and audiobooks at 4 times the speed, without cutting anything, so the position and the resume point stay correct. Live radio and videos play normally, and silence is not skipped during a crossfade or an AutoDJ mix, nor at the end of a track that will have one. Neither option has a default shortcut; you can assign one in **Settings > Customize keyboard**.
- **ReplayGain**: in the **Effects** group of the equalizer tab, **ReplayGain** plays each file with the volume adjustment stored in its tags, **Per track** or **Per album**. Only the volume of the whole track changes, without touching the dynamics. With normalization also on, a file that has ReplayGain plays with it alone, and the others keep the normalization, so the volume is never adjusted twice. It starts off.
- **A-B repeat**: `L` marks the start of a section, `L` again marks the end and the section starts repeating, and one more `L` turns it off. `Shift+L` repeats from the bookmark the media is at to the next one. While the section repeats, the next track doesn't start, and neither does the crossfade. The items are in **Playback > Chapters, bookmarks and A-B repeat**.
- **Tag editor**: `Ctrl+I` (or **File > Edit tags...**, also in the context menu of the lists) changes the title, artist, album, track number and cover of MP3, FLAC, Ogg, Opus and M4A files. With focus on a list, it edits the selection; on the player, the current media. With several files, an empty field keeps each file's value, and **Number the tracks in list order** numbers the selection. Only what changed is written. The file that is playing resumes from the same point after it is written.

- **Hidden surprises**: KeyTune now has a few secrets. Happy hunting!

- **Ambiences in the equalizer**: new presets **AM radio**, **Telephone**, **Old vinyl**, **Neighbor's party** and **Car sound system**.
- **Special effect**: the equalizer tab has **8D audio** and **Concert hall**, in the new **Effects** group, together with the compressor.
- **Preset dial**: `Ctrl+Alt+.` and `Ctrl+Alt+,` move to the next or previous preset.

- **Year in review**: **Library > Year in review...** sums up your year in music from the history: most played tracks and artists, listening time, favorite month and weekday and the first track of the year.

- **Announcer mode**: in **Preferences > Playback**, in the **Announcer** group, a voice announces each song over its start, with the music dropping gradually. You can choose the speech engine, the voice, the rate and the volume, and listen to a sample.
- **Per-playlist AutoDJ**: **Playback > AutoDJ for this playlist...** (also in `Shift+F10` on the list) turns AutoDJ on or off in that playlist only and picks its profile, transition length, DJ effects and crossfade. Anything not changed follows Preferences. When you switch tabs, the screen reader says the AutoDJ of a playlist that has its own settings. The choice comes back with the player and goes along when you save the playlist.

- **Alpha update channel**: in **Preferences > General**, in the **Updates** group, **Update channel** chooses between **Stable**, the default, and **Alpha (test builds)**. On alpha, KeyTune also offers the test builds, published with every change to the code, and always the newest between the stable version and the alpha. They may have bugs, and KeyTune warns about that when you switch channels. On stable, nothing changes: test builds are never offered.

- **Chapters**: `Page Up` and `Page Down` go to the previous and the next chapter in M4B audiobooks, MP3 podcasts and videos, YouTube included, and `Ctrl+Alt+P` opens the chapter list to go straight to one. While the media plays, KeyTune says the name of each chapter that starts; the announcement has its own category in **Announcements that speak**.
- **Bookmarks**: `Ctrl+M` marks the current point of the track, `Shift+Page Up` and `Shift+Page Down` move between bookmarks and `Ctrl+Alt+M` opens the list, where you can go, create, rename and delete. They are saved for each file or link and work for the same YouTube video on any link. The items are in **Playback > Chapters, bookmarks and A-B repeat**.
- **Synced lyrics**: when LRCLIB has synced lyrics, the lyrics panel (`Ctrl+Alt+L`) follows the song. **Current line** shows the part that is playing, the cursor of the lyrics field moves to it while focus is outside the field, and **Read the current line aloud** (`Alt+U`) makes the screen reader speak each line as it starts. Without synced lyrics, the panel shows the plain lyrics, as before.
- **Shortcuts on more fields**: in the **Online radio** tab, **Search for a radio station or paste an address** (`Alt+E`) and **Where to search** (`Alt+W`); in **KeyTube**, **Search or paste a link** (`Alt+E`), **Where to search** (`Alt+W`) and **Type** (`Alt+T`); in the **Equalizer**, **Preset** (`Alt+T`), **Preset description** (`Alt+I`) and, in the preset editor, **Preamp** (`Alt+P`); in **Preferences > Accessibility**, **Listen to the sound** (`Alt+L`), **Choose a file for the sound...** (`Alt+F`) and **Back to the original sound** (`Alt+B`). In KeyTube, the **Refresh access...** button moved to `Alt+S`, so it no longer shares a letter with **Refresh library**.

### Changed

- **Sounds in the radio lists**: the **Online radio** tab now plays the same notification sounds as KeyTube when opening a list, going back to the previous one and loading more items.
- **Radio languages in a single list**: in **Online radio > Languages**, each language appears once, named in the interface language, and opens all its stations in a single list. Before, the same language showed up in several items, such as "portuguese", "brazilian portuguese" and "português", spread over several pages. The station details box also shows the language with these names.
- **Esc in the radio and KeyTube tabs**: when you open the tab again after closing it with `Esc`, the list comes back on the same item and, if the focus was on it, the focus goes back to the list. Before, the selection went back to the first item and the focus landed on the search field.
- **View chapters of the current media**: it now works for any media with chapters, has the `Ctrl+Alt+P` shortcut and opens the list in a window, without leaving the player. Before, it only worked with YouTube videos and opened the KeyTube tab.
- **Lyrics search**: LRCLIB is now queried by the artist, the title and the length of the track, and video title decorations such as *(Official Video)* are left out. This finds the right version of the song more often.
- **Radios and KeyTube**: the **In** box next to the search field is now called **Where to search**.

### Fixed

- **Equalizer preset editor description**: when it opens, the screen reader now reads only the introduction, without the help texts and band labels.
- **Lyrics without internet**: the panel said the lyrics did not exist when the problem was the missing connection. It now says it could not look them up and tries again when you reopen the panel.
- **Lyrics panel**: `Esc` closes the panel with focus on the **Copy full lyrics** button too, not only on the lyrics field.
