## [Unreleased]

The first version of KeyTune for Android. It brings the Windows player to your phone, with the library, playlists, radio, podcasts and KeyTube, and it was built for TalkBack: every screen follows the Windows order, and focus doesn't jump when a list changes.

The YouTube features depend on how YouTube works internally. When it changes, something may stop working. If that happens, open **Diagnostics**, in **Preferences > General > About**, and update KeyTune when a new version comes out.

### Added

#### Plugins

- **Plugin marketplace**: in **Preferences > Plugins**, search and install from the catalog or import a `.ktplugin` file. Open the **Listening Time Calculator** to enter a duration and speed. The **Now Playing** example shows the current title and artist with your permission.

#### Library and playlists

- **Library**: choose a folder on your phone and browse its folders and files, with search by name across the whole library and **Sort by** name, date, type or size. A folder plays with or without its subfolders, and its M3U playlists open, even with Windows paths.
- **Playlists**: create, rename, reorder and delete playlists, saved as M3U8 as on Windows. **Export as M3U8** saves one or all of them to a folder, with relative paths, so they open on Windows when copied together with the music. Each playlist goes back to the track and position where it stopped, and **Start over from the beginning** plays from the first item.
- **Smart playlists and smart library**: the Windows rules (favorites, rating, folder, played or not in N days, limit and order), plus **Favorites**, **Top rated**, **Continue listening**, **Playback history** and the **Year in review**.
- **Playback history**: the **History** button on the top bar, on every tab, shows what you listened to and watched, from the most recent to the oldest, like YouTube's history. Each item appears once, split by day (**Today**, **Yesterday**, the weekday and then the date), with its type: local file, YouTube video, YouTube Music, podcast, radio or link. Radio stations are included too. **All plays** and **Most played** are still under **View**.
- **Open with KeyTune**: audio, video, playlists and YouTube links opened or shared from another app play right away.

#### Player

- **Background playback**: music goes on with the screen off, with controls in the notification, on the lock screen, on headphones, on the watch and in the car.
- **Player and More options**: the player opens from the mini player and brings together speed, pitch, the four Windows repeat modes, shuffle, autoplay, the sleep timer, bookmarks, A-B repeat, chapters and synced lyrics.
- **Equalizer and effects**: the Windows presets and 10 bands, your own presets, an equalizer for each playlist, compressor, ReplayGain, normalize volume, skip silence and the special effects (8D audio, concert hall and immersive cinema).
- **Crossfade and AutoDJ**: the Windows crossfade, from 0 to 12 seconds, with each track on one player and KeyTube music downloaded only once (it is kept on the phone, in up to 128 MB), and the AutoDJ, which analyzes the queue and makes the transition on the beat with the **Smooth**, **Party** and **Electronic** profiles. **Play with AutoDJ** starts a session from a playlist.
- **Tags and subtitles**: edit the title, artist, album, number and cover of MP3, FLAC, Ogg and M4A files. Subtitles of library videos are read aloud.
- **Physical keyboard**: the same keys as on Windows, and `F1` shows their list.

- **Convert media**: convert local files in KeyTune, as on Windows. Change the audio format, extract audio from video, make a video with cover art or a black background, or change a video container. The original file stays untouched.
- **Save a copy with the current effects**: in **More options**, below **Pitch** (or `Ctrl+Alt+S` on a physical keyboard), saves a copy of the file that is playing with the pitch, speed, equalizer and other effects that are on, in the same format and quality, as on Windows. The dialog's **Pitch** bar starts at the player's pitch and saves the copy at another pitch without touching the player; you can also uncheck effects and choose the folder. The original is never changed.
- **Create and duplicate presets**: the name, preamp and bands are now on the same screen. A preset is created only when you select **Save preset**.
- **Library search**: find files by name or folder, with or without accents and in any word order. Filter by favorites, rated media or local history.

#### KeyTube

- **Open media link**: open direct links, M3U lists and supported webpages on Android. yt-dlp also resolves compatible downloads from other sites and is a fallback for eligible YouTube network or format failures.
- **Search and playback**: searches YouTube Music and YouTube without an account and plays in the app's player, live streams included. A link pasted in the search opens directly, and `Ctrl+R` starts a track's radio.
- **YouTube account (optional)**: with an account you get recommendations, your playlists, likes, history, subscriptions, Watch later and notifications. Without one, the **Connect YouTube account** row takes the place of the account folders, in the **YouTube** and **YouTube Music** folders. You can keep several accounts and switch between them.
- **Channels, comments and live chat**: posts, subscribing, comments with replies and the live chat, which reads new messages aloud. With an account you can comment, like and write in the chat.
- **SponsorBlock, details and transcript**: skips or only announces the segments marked by the community. Each video has details, a transcript and chapters.
- **Downloads**: `Ctrl+Shift+B` (or **Download**, in a track's actions) saves KeyTube audio and podcast episodes to Music/KeyTune. The download goes on with the app closed. In Library, **Open downloads** shows media downloaded by KeyTune without selecting a folder.

#### Radio and podcasts

- **Radio**: the Windows folders (favorites, recent, most listened, countries, genres and languages), search, a pasted stream address, stations you add by hand and sending a station to Radio Browser.
- **Podcasts**: subscriptions, new episodes, continue listening and the most listened in your country, with search in Apple's directory, a pasted feed address and OPML import and export.

#### Accessibility

- **Spoken announcements**: what the player does is spoken through TalkBack, and each category can be muted in **Preferences > Accessibility**.
- **Alert sounds**: the Windows sounds for the chat, notifications, likes, the queue, downloads, the sleep timer, more items loading, confirmation questions, a new update and the app opening. Each one has its own switch and can be replaced with an audio file of yours.
- **Announcer**: **Announce each song** says the track name as it starts, lowering the music while it speaks. The voice comes out where the music does (Bluetooth headphones, a speaker), and with crossfade it waits for the transition to end.

#### Updates and help

- **Download options**: select audio or video, format or resolution, and folder before queuing an item or batch.
- **Downloaded file names**: number tracks in playlist order or customize the file name with a preview in the download dialog.
- **Mini player actions**: use TalkBack actions on the title to play, pause, skip, go back or change the track’s favorite state when available.
- **Local video audio track**: choose a supported track in **More options**, without restarting the video.

- **Updates**: the app looks for a new version by itself when it opens, on the Stable or Alpha channel, downloads the APK from the GitHub releases and checks its SHA-256 before installing. The new version box shows each detail on its own line, and the **Change history** button opens the Android notes for that version.
- **Text to read**: the description of a podcast, an episode or a video, the details of a track and the other read-only texts open with one paragraph per line, so TalkBack reads one at a time. A link in the text opens in the browser: double-tap its paragraph.
- **Manual, Change history, Diagnostics and Credits**: they are in **Preferences > General > About**, as in the Windows Help menu. **Diagnostics** checks the internet, YouTube, radio, podcasts and lyrics, and **Copy report** or **Share report** takes the result to whoever is helping you.
- **Change history by topic**: in update notes and installed history, tap a topic to expand or collapse it. TalkBack announces its state and reads each item separately.
