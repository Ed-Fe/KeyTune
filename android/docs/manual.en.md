# KeyTune for Android

For installation and first steps, see the [README](../README.md).

## Library

### Choose and sort a folder

Open **Library** and choose a folder. Android asks for access to that folder alone. Folders appear before files.

Use **Actions** to sort the list. KeyTune remembers these settings and applies them to search results too.

- **Sort by** lets you choose name, modification date, type or size. Android omits the Windows creation date.
- **Order** switches between ascending and descending order.

### Search the entire library

Press `Ctrl+G` or use the search field in **Library**. Enter parts of a file or folder name in any order. Accents are optional.

Under **Actions > Search filter**, show only favorites, rated items or items in your local history. You can leave the search field empty.

### Play or add a folder

Play a folder with or without its subfolders, or add the tracks to the queue. To keep them together, choose **Add to a playlist** or **Create playlist from this folder**.

- From the screen actions, KeyTune asks whether to include any subfolders.
- From a folder’s own actions, subfolders are always included.

Play an M3U playlist in the folder or import it. For Windows paths such as `D:\Music\track.mp3`, KeyTune looks for matching files in the chosen folder.

### Open files from another app

Open audio, video or an M3U file in a file manager or another app and choose KeyTune. Playlist entries in your library or online can play. An HLS `.m3u8` playlist plays as a single stream.

With an empty queue, playback starts immediately. Otherwise KeyTune asks once. Focus starts on **Play now**, which replaces the queue. You can also choose **Play next** or **Add to queue**.

### Open a link

Choose **Open media link** from the top bar menu or share the link with KeyTune through Android. You can paste an audio, video, HLS stream, M3U playlist or supported web page address.

When you open or share a YouTube link, KeyTube plays the video or lists the contents of the playlist or channel.

KeyTune uses yt-dlp to find media on web pages. For YouTube it tries direct access first and falls back to yt-dlp on network or format errors. Access restrictions and sign-in requirements still apply.

## Playlists

### Open and resume a playlist

The **Playlists** tab groups lists under **My playlists**, **Smart playlists** and **Smart library**. Tap a name to open the list.

Actions start with **Play**, **Play in random order** and **Add to queue**. List-specific commands follow. Where available, **Delete** comes last.

- In a saved playlist, **Play** resumes the last track at the saved position. Tapping that track does the same.
- **Start over from the beginning**, just after **Play**, returns to the first track. Once a playlist finishes, the next play also starts at the beginning.

### Organize and export playlists

Create, rename or delete playlists on the tab. Inside a playlist, reorder or remove tracks. Choosing **Delete** at the end of the playlist’s own actions returns you to the tab with focus on a neighboring playlist.

KeyTune saves playlists in M3U8 format, as on Windows.

- **Export as M3U8** saves one list on the device. Enter its name in the Android picker.
- **Export all as M3U8** in the tab actions saves all lists in the chosen folder. If a name is taken, KeyTune adds a number and keeps the existing file.

To open a playlist on Windows, copy the music too and keep the same folder layout. Paths are relative to the playlist folder, such as `../Rock/track.mp3`.

### Create a smart playlist

Under **Smart playlists**, create a list and choose its rules. KeyTune saves the rules and rebuilds the list each time you open it.

- Filter by favorites, minimum rating or folder. You can exclude online media.
- Include tracks last played a set number of days ago or longer, played a minimum number of times or never played.
- Set the order and item limit.

You can edit, delete or play the list, including in shuffle mode.

### Review playback history

Press `Ctrl+Shift+H` or tap **History** on the top bar of any tab, between **KeyTube** and **Preferences**. You can also open **Playlists > Smart library > Playback history**.

An item enters history after 20 seconds or a quarter of its duration, whichever comes first. Radio stations take 20 seconds.

In **Recent**, each item appears once. Playing it again moves it to the top. Each row gives the artist, time, play count for repeated plays and media type (local file, YouTube video, YouTube Music, podcast, radio or link).

Navigate by TalkBack headings to change days. After **Today** and **Yesterday**, you’ll hear weekdays for the past week and dates for older items. Tap an entry to play from there.

- Under **View**, choose **All plays** for individual plays grouped by day or **Most played** to compare play counts.
- **Remove from history** deletes all plays of that item. In **All plays**, **Remove entry** deletes only that play.
- Screen actions include **Year in review** and **Clear history**.

## Player

### Control playback

Tap the mini player or notification. The heading groups details of the current item. Its TalkBack actions let you play, pause, change tracks, seek backward or forward and add a bookmark.

Use the position slider or the previous, play/pause and next buttons. The screen also gives access to YouTube shortcuts, the queue and **More options**.

The Media3 service keeps playing outside the app and with the screen off. Control playback from the notification, lock screen, headphones, watch or car.

### Choose an action

In the queue, playlists, library, KeyTube and episode lists, open an item’s actions to play it, play it next, add it to the queue or a playlist, or see its details.

In **More options**, each row shows the current value below its name. The timer updates the remaining time every minute.

- **Playback** groups speed, pitch, saving a copy with effects, repeat, shuffle, autoplay, silence skipping, sleep timer, equalizer and AutoDJ.
- **Current media** groups bookmarks, A-B repeat, available chapters, playlists, **Favorite**, **Rating** and information. Other actions depend on the media.

Speed ranges from 0.25x to 3x in steps of 0.25. Pitch ranges from −12 to +12 semitones and can be reset to the original.

### Share a link

Use `Ctrl+Shift+C` or **Copy link**. The shortcut confirms “Current media link copied.” To send the link to another app, choose **Share** and select a destination in the Android share sheet.

The link points to the episode, radio stream or video (`music.youtube.com/watch?v=`, as in M3U playlists). For radio, use **Copy the stream address**. Local files have no link.

### Repeat a track or stop at the end

Press `R` in the player or open **More options**. Modes follow the Windows order.

- **Repeat off**
- **Repeat current track**
- **Repeat playlist**
- **Play this track only** stops at the end and announces “Track finished.”

If you turn off **Autoplay** under **More options** or **Preferences > Playback**, the selected item plays to the end and stops unless you’re repeating the current track.

Each saved playlist remembers the repeat and shuffle settings you choose during playback. AutoDJ sessions play without repeat. Your chosen mode takes effect when the session ends.

Under **Preferences > Playback > New lists**, set **Shuffle new lists** and **Repeat in new lists**. Both start off. Folders, albums, searches, podcasts, KeyTube lists and opened files use these defaults independently of the previous list.

### Bookmark and loop a section

Press `Ctrl+M` or use **More options > Current media** to add a bookmark at the current position. You can jump to the previous or next bookmark, rename bookmarks and delete them.

To loop a section, set its start and end under **A-B repeat** or choose **Repeat the section between bookmarks**.

### Schedule a pause

Press `Ctrl+Shift+D` or open **More options > Sleep timer**. Choose 5, 10, 15, 30, 45, 60, 90 or 120 minutes, enter 1 to 720 minutes or choose the end of the current track.

KeyTune warns you with 5 minutes and 1 minute left. When time runs out, playback pauses so you can resume at the same point.

### Follow lyrics

Press `Ctrl+Alt+L` or choose **More options > Song lyrics**. KeyTune searches LRCLIB first, preferring synced lyrics, then YouTube Music. Lyrics change with the track. Radio and live streams are excluded.

- In synced lyrics, the current line is marked. Tap a line to jump there.
- Turn on **Read the current line aloud** for TalkBack to read each line as it starts. This only works while the lyrics screen is open and KeyTune is in front: with the screen locked or on another screen, it stops.
- In the actions, choose **Copy full lyrics** or **Search for the lyrics again**.

### Show video and choose audio

Press `Ctrl+Alt+V` or turn on **Preferences > Playback > Show the video** to see video from the library and KeyTube. This option starts off.

For local video with multiple tracks, use **More options > Audio track** to switch tracks without restarting the video.

## Downloads

### Choose a format and destination

Press `Ctrl+Shift+B` or use **Download** in the item actions or under **More options**. For a list, choose **Download all**.

- For audio, choose original, M4A (AAC), MP3 at 128–320 kbps or FLAC. When converting, you can use the original sample rate, 44,100 or 48,000 Hz. Podcast episodes offer audio only.
- For KeyTube video, choose the best available quality or a resolution from 144p to 2160p. KeyTune tells you if it uses a different resolution.
- Other supported sites offer the same audio, video and folder options for compatible direct streams. HLS and DASH playlists cannot be saved as media files.

Audio goes to `Music/KeyTune` and video to `Download/KeyTune`. On Android 8 and 9, the default is the app folder. Choosing another destination in the Android picker leaves your library folder unchanged.

### Name downloaded files

**Download all** creates a subfolder named after the list. For a whole playlist, **Number in playlist order** is selected by default and adds the original position to the filename.

Under **Customize filename**, use **Insert field** or enter a pattern such as `{number} - {title}`. Check the preview before downloading. The final format determines the extension.

### Download the ones that failed

When a download fails, KeyTune keeps the item and the reason, even if you close the app. To try again:

1. Open the playlist, album or podcast and choose **Actions > Download the ones that failed**. The number in parentheses is how many there are. To see those from every list, use **Library > Open downloads > Actions**.
2. Clear anything you don’t want to download now.
3. Choose **Download selected**.

Each item goes to the same folder, with the same number and options as before. Whatever downloads leaves the list, and the option disappears when no failure is left. If a video is no longer available on YouTube, leave only that one selected and use **Remove from the list**.

### Track or cancel a download

**Download all** opens the **Download progress** screen, with one line per song: in the queue, the step and percentage, "Download finished", or "Download not completed" with the reason. Tap a song in the queue to cancel it, or one that failed to download it again. If you close the screen, return to it from the download notification.

During a download, KeyTune speaks each step: preparing, 25, 50 and 75%, and extracting or converting the audio. With **Download all**, it also says which item it is, such as "Downloading 3 of 20", and its name. Some percentages may be skipped in a short download.

To check at any time, touch the download bar above the player: TalkBack reads the step and percentage. To hear only the result, turn off **Download steps and percentage** under **Preferences > Accessibility > Spoken announcements**.

Return to the queued item’s action to check progress or cancel. If you allow notifications, the notification also shows progress and a cancel button. Downloads work without that permission and continue when you close the app.

**Library > Open downloads** lists finished files even if you haven’t chosen a library folder. Under **Actions > Download options**, set defaults and choose whether to open the dialog for individual tracks. Batches always ask for confirmation.

## Edit tags

Press `Ctrl+I` or choose **Edit tags** in the library track’s actions or under **More options** in the player. For multiple tracks, use **Edit tags in this folder** or **Edit tags in the playlist**.

1. Under **Apply to**, choose one track or all tracks.
2. Expand the title, artist, album or track number field (for example, `3` or `3/12`) in the list.
3. Keep the cover, remove it or choose a JPEG or PNG up to 10 MB.

For MP3, FLAC, Ogg (.ogg or .oga), M4A, M4B and MP4 files, fields with different values appear blank. Leave a field empty to preserve individual values or use its clear option to remove them. **Number the tracks in list order** follows the selection order.

For a read-only folder, select the same folder once more to grant write access. KeyTune edits and checks a copy in the app before writing it over the original. If writing fails, it tries to restore the original. Playback resumes at the same point.

## Convert local media

Press `Ctrl+Shift+K` for the focused row or current media. You can also choose **Convert media** in a local item’s actions or under **More options**. To convert a library folder without subfolders, choose **Actions > Convert files in this folder**.

- **Audio to another audio format** and **Video to audio** offer MP3, M4A (AAC), OGG (Vorbis), Opus, FLAC and WAV.
- For lossy formats, choose 128, 192, 256 or 320 kbps. Use the original sample rate, 44,100 or 48,000 Hz. Opus always uses 48,000 Hz.
- **Audio to video** creates MP4, MKV or WebM at 480p, 720p or 1080p with the cover art or a black background if there’s no cover.
- **Video to another video format** offers MP4, MKV, WebM, AVI and MOV. Compatible tracks are copied without re-encoding. Only MKV keeps subtitles.

Choose **Same folder as the source file** or **Another folder**. If Android asks, grant folder access in the picker. Conversion preserves the original and leaves existing files intact.

Return to the conversion screen to see how many files finished, check which failed or choose **Cancel**.

## Save a copy with effects

Press `Ctrl+Alt+S` or choose **More options > Playback > Save a copy with the current effects** just below **Pitch**. This uses the local file currently playing. Download online media first.

1. In **Save copy**, adjust **Pitch** between −12 and +12 semitones. The slider starts at the player’s pitch and the center is the original pitch. Changes here leave playback unchanged.
2. Uncheck any effects to exclude. Each active effect starts checked with its value, such as 1.25x speed or the Rock equalizer preset.
3. Check **Choose output folder**. The destination is the original folder if writable, or the last folder you chose. Tap the button to pick another in the system picker.
4. Tap **Save**.

The copy can include speed, equalizer, special effect, normalization, compression and ReplayGain. Even with no active effects you can change pitch alone. Crossfade, AutoDJ, silence skipping and volume are excluded.

KeyTune leaves the original intact and aims to retain its format, quality, cover and tags. The filename and title describe the changes, as in `Song (pitch +2, 1.25x).mp3`.

Follow progress on the **More options** row. Tap it or press `Ctrl+Alt+S` again for the option to cancel.

## Equalizer and effects

### Create or change a preset

Press `Ctrl+Shift+E` or choose **Equalizer** on the top bar before **KeyTube** and **Preferences**. It’s available on every tab, even inside folders. The left side is reserved for **Back** when there’s a previous screen.

Next to **Active preset**, open **Actions**.

- For a custom preset, choose **New…**, **Edit…**, **Duplicate…** or **Delete**.
- For a built-in preset, choose **New…** or **Save copy…**. The original stays unchanged.

The editor combines the name, preamp and ten Windows bands. Each gesture adjusts half a decibel. Only **Save preset** creates the preset. **Cancel** and **Back** discard changes.

### Use a preset for one playlist

Choose **This playlist's equalizer** or open the equalizer while the playlist plays. Turn on **Use an equalizer just for this playlist**.

When opened from the playlist, the title includes the list name. If it follows the global equalizer, only the switch appears, with the global preset or its off state. Enable the switch to show power, preset, band and effect controls.

This setting applies while a playlist item plays. It stays on the device, outside the M3U8 file. Turn the switch off to use the global equalizer again.

### Adjust sound

Curves and filters match Windows, including FM and AM radio, telephone, vinyl, party next door and car audio. The 8-bit preset is unavailable.

Choose audio settings under **Effects**.

- **Compressor** can be off or use light, strong or nighttime compression.
- **ReplayGain** uses track or album tags. **Normalize volume** skips tracks already adjusted by ReplayGain.
- **Skip silence** shortens pauses.
- **Special effect** offers **8D audio**, **Concert hall** and **Immersive cinema**.

On Android 9 and later, the system dynamics processor uses 30 bands for the curve, with compression and a final limiter. Earlier versions use the device equalizer, typically five bands, without compression or ReplayGain.

Special effects, normalization and presets that mix channels to mono or add echo (AM radio, telephone and party next door) run inside KeyTune on all supported versions. Output stays stereo.

## Transitions and AutoDJ

### Set the seek step and crossfade

Open **Preferences > Playback > Advance and transition between tracks**.

- **Seek step** ranges from 1 to 120 seconds. The default is 5.
- **Crossfade** overlaps tracks for up to 12 seconds. The default is 0, off.
- **Apply crossfade when changing track manually** starts off.

With the Windows curve, the incoming track is barely audible in the first third. Both reach about −9 dB halfway through. By the last third, the outgoing track has faded out.

Crossfade is unavailable for radio, live streams, single-track or A-B repeat and the end-of-track timer.

Each track uses one player throughout. To avoid downloading KeyTube songs twice, KeyTune caches up to 128 MB on the device. Android may clear this cache.

Pausing or stopping fades the sound over 180 ms. During crossfade, both tracks fade together. Pausing suspends the transition. Both resume where they left off without a fade-in.

### Mix tracks to the beat

Under **Preferences > AutoDJ**, enable **Use AutoDJ** to see profile, duration and DJ effects. Choose **Smooth**, **Party** or **Electronic**, a transition of 8, 16 or 32 beats and an optional short effect at the start.

AutoDJ analyzes beats, musical phrases, key, energy and loudness in the queue. It picks from the next six tracks and starts the incoming track on a phrase, matching the outgoing tempo and downbeat. Each profile has its own transition curve.

- In shuffle mode, AutoDJ mixes tracks without changing their order.
- Analysis stays on the device. For online music, including KeyTube, Android must report an unmetered connection.
- AutoDJ on Android doesn’t detect vocals.

Use **This playlist's AutoDJ** to override these settings and crossfade for one list. The M3U8 file stores the settings on the `#KEYTUNE-AUTODJ` line, as on Windows.

### Prepare a session

Choose **Play with AutoDJ** on a playlist. AutoDJ leaves the playlist intact and adds its next pick to the queue.

Under **More options > AutoDJ session**, review analysis, prepared tracks and the next transition. The screen shows beats, tempos and volume adjustments. The “Vocals protected.” message requires vocal data that Android analysis doesn’t produce.

Use **Replace the next track** or **Recalculate the sequence** to change the selection. You can also pause or resume preparation and choose **End the session**.

## KeyTube

### Search or paste a link

Press `Ctrl+Shift+Y` or tap **KeyTube** on the top bar. You can search and play public content without an account.

1. Enter text in **Search or paste a link**.
2. Under **Where to search**, choose **YouTube Music** or **YouTube**.
3. Choose the result **Type**.
4. Tap **Search**.

On YouTube Music, search for songs, videos, albums, artists or playlists. On YouTube, search for videos, channels and playlists or choose **Live** for live streams only. Live results are labeled and play through HLS.

A link opens the video, channel, mix or playlist directly. When a link contains both a video and a playlist, the playlist takes priority.

Albums and playlists open in their own lists. Play in order or shuffle, add to the queue or save to a KeyTune playlist. M3U lists use `music.youtube.com/watch?v=`, as on Windows, and work on both systems.

The player supports the queue, bookmarks, resume, sleep timer and equalizer. To start a radio mix, press `Ctrl+R` or choose **More options > Start radio from this track**.

### Browse the home screen

When signed out, **Connect YouTube account** takes the place of personal folders under **YouTube** and **YouTube Music**. The folders appear there when you return after signing in.

- **YouTube** includes **YouTube recommendations**, **Watch later**, **Liked YouTube videos** and **YouTube history**.
- The same group includes **Subscription videos**, **Subscribed channels**, **Shorts** and **Notifications**.
- **YouTube Music** includes **For you on YouTube Music**, with recommendations by section. Sign in for **Your playlists and mixes**, **Liked** and **YouTube Music history**.
- Under **Trending**, browse the global list or choose a country by continent. To explore by style, open **Moods and genres**.

Use **Back** to go up a level and return focus to the folder you came from. The **Notifications** and **Posts** folders also have **Parent folder** and sounds for entering and leaving.

### Connect an account

1. Tap **Connect account** on the right of the top bar.
2. Sign in on the Google page inside the app.
3. If the screen stays open after you reach a YouTube page, tap **Finish sign-in**. KeyTune saves the session or tells you if it’s incomplete.

The account button now shows your name. Its menu offers **Add another account**, **Switch account** and **Disconnect account**. Disconnecting removes the active account and keeps any others. Removing the last one clears the session and key.

Your password stays on Google’s page. KeyTune stores session cookies outside backups, encrypted with an Android Keystore key, and clears the internal browser.

The audio request starts without an account. If YouTube asks you to confirm you’re human, KeyTune can retry with the session, sent only to the `youtube.com` domain.

If the session expires, public content remains available. Choose **Sign in again** in the list that failed to open or in the account menu.

### Like and save videos

Below the player controls you’ll find **Like** (when signed in), **Comments**, **Description** and **Share**. Reading the description doesn’t interrupt playback.

When signed in, open **More options** to rate or save media.

- `Ctrl+L` selects **Like on YouTube Music**. `Ctrl+Shift+L` dislikes the item and skips to the next track. See also **Other ratings on YouTube Music**.
- `Ctrl+Shift+A` opens **Add to a YouTube Music playlist**. In your own playlist, choose **Remove from the YouTube Music playlist**.
- From the video actions, choose **Save to Watch later**. In the list, choose **Remove from Watch later**.

When you’re signed out, the rating shortcuts explain why the action is unavailable.

### Review details and chapters

From the video actions or **More options** in the player, choose what to review.

- **View details** shows the channel, subscribers, duration, views, likes, date and description. Choose **Go to the channel** to open it.
- **View transcript** shows a timestamp for each line.
- **View chapters** lets you play from a chapter.

### Browse channels and posts

Before the videos, a channel offers **Search this channel…**, **Channel subscription and notifications…**, **About the channel** and **Posts**. When signed in, subscribe, unsubscribe or choose which bell notifications to receive.

Tap a post to open its comments. Its actions include **Read the whole post** and **Play the post's video**.

### Read comments and join live chat

Press `Ctrl+Shift+M` or choose **Comments** in the video actions or under **More options**. Open replies and sort by top or newest comments.

When signed in, choose **Write a comment…**. You can also reply, like, edit or delete your own comments.

During a stream, **See the live chat** follows the conversation. You can stop new messages being read aloud. When signed in, you’ll see **Send a message…** or an explanation of why you can’t post.

### Get notifications

Under **Preferences > KeyTube > Announce new notifications**, choose never or every 5, 15, 30 or 60 minutes. While the player is open, you get a spoken alert and an Android notification that opens the list.

In **Notifications**, unread items are labeled. Tap to play the video or use **Mark as read** and **Hide this notification**.

### Adjust KeyTube content

Open **Preferences > KeyTube**.

- `A` in the player toggles **Play related tracks at the end of the playlist**. The last track’s YouTube Music radio mix joins the queue.
- Under **Language and region**, set **Content language** and **Content region** for searches, trends and recommendations.
- Under **Audio of dubbed videos**, use the track YouTube provides, the original or a specific language.
- To record plays in your account, turn on **Save what I listen to and watch in my YouTube history**.

### Skip or mark segments with SponsorBlock

Under **Preferences > KeyTube > SponsorBlock**, use **Skip segments marked by the SponsorBlock community** to skip or just announce sponsorships, self-promotion, interaction reminders, intros and other categories.

Press `Ctrl+J` to skip and `Ctrl+Shift+J` to undo. Turn on **Help SponsorBlock: submit new segments and vote** to mark, submit and vote on segments. Press `F1` for the other shortcuts.

## Radio and podcasts

### Find a station

Press `Ctrl+Shift+N` or open **Radio**. Browse favorites, recent stations, national and worldwide top stations, genres and languages. Under **Countries**, each country has top stations, states and an alphabetical list.

Choose **Where to search** or paste a stream address into search. You can also add a station manually or submit it to the Radio Browser directory.

If the station supplies a song title, the notification shows both names. The track-change announcement reads the station and song, or the announcer does so when enabled. Press `S` to hear “Playing on the radio” and the song title.

If a radio or YouTube live stream drops, you’ll hear “The connection to the live broadcast was lost. Reconnecting.” KeyTune retries after 2, 5 and 10 seconds before reporting an error.

### Find a podcast

Press `Ctrl+Shift+P` or open **Podcasts**. Search by podcast or episode, paste a feed address or import subscriptions from OPML. You can also export them in that format.

The home screen lists subscriptions, new episodes, unfinished episodes, recently played episodes and national favorites. Under **Countries**, browse the top podcasts for each country in the Windows list.

### Choose a country

Under **Preferences > Radios and podcasts**, adjust both catalogs.

- **Radio country** initially follows the device. You can also change it from a country’s actions under **Countries** in radio.
- **Podcast country** applies to search and top podcasts. The default, **Follow Online radio**, uses the radio country.

## Plugins

Open **Preferences > Plugins**. Under **Plugin marketplace**, use **Search marketplace** to search by name, author or keyword. Leave the search blank to list all plugins available for Android.

1. Choose **Download plugin** in the catalog or **Install a .ktplugin file** to use a file on your device.
2. Review the details and requested permissions before choosing **Install plugin**.
3. Under **Installed plugins**, select the plugin and choose **Open plugin**.

Installation doesn’t run the plugin or grant permissions. If it needs to read the current track, KeyTune asks for permission when you open it.

## Accessibility

### Navigate lists

Search comes first when available. Next come the list title, which TalkBack recognizes as a heading, and the screen button. A single command appears by name. For multiple commands, **Actions** opens the menu.

Folders and results open in the same list. Use the back gesture to return to the previous list.

In the library, regular and smart playlists and the queue, the row reports playback and media marks, for example, “Playing. Favorite, 5 stars. MP3”. Updates leave focus in place.

### Find an item in the current list

In lists without a search field, press `Ctrl+F` or choose **Find…** in the actions before **Delete**. This works in playlists, the queue, episodes, KeyTube lists, smart playlists and library folders.

Starting at the current item, focus moves to the first matching name or detail. Case and accents don’t matter. If a search for “rock” fails, for example, you’ll hear “No item matches ‘rock’.”

Press `F3` or choose **Find next** to continue. `Shift+F3` goes back to the previous match. The search wraps at the end.

### Read text and open links

Podcast, episode and video descriptions, track information, **About the channel** and other read-only text open with one paragraph per row. TalkBack reads one at a time.

Links are underlined and appear in TalkBack’s link list. Double-tap the paragraph to open its link in the browser. If it contains several links, choose one.

### Choose spoken announcements

Open **Preferences > Accessibility > Spoken announcements**. With **Enable accessibility announcements** on, choose which categories to hear.

- Playback, track changes, speed, modes and progress.
- Confirmations, errors and chapters.
- Chat, notifications, download steps and completion, and sleep timer.

### Change alert sounds

Under **Preferences > Accessibility > Alert sounds**, set the volume and choose which Windows sounds to use.

- KeyTune startup, confirmation questions and available updates.
- Messages and end of chat, notifications, likes, success and failure.
- Folder navigation, loading more items, queue changes, skipped segments, downloads and sleep timer.

In a sound’s actions, choose **Choose a file for the sound…** to select audio up to 5 seconds and 5 MB. To undo this, choose **Back to the original sound**.

### Hear the announcer

Under **Preferences > Accessibility > Announcer**, enable **Announcer mode: say each song over the start**. Choose the voice, speed and volume.

The announcer introduces each track as it starts, for example, “You’re listening to… on KeyTune FM”. Music volume drops while the voice plays through the same Bluetooth headphones or speaker. With crossfade, the announcer waits for the transition to end.

### Hear video subtitles

Press `Ctrl+Alt+G` or use **Preferences > Playback > Speak subtitles**. Subtitle speech is on by default. For library videos, KeyTune reads each subtitle as it appears.

Use embedded subtitles or place a matching `.srt`, `.vtt`, `.ass` or `.ssa` file beside the video, such as `movie.mkv` and `movie.srt`.

## Physical keyboard

Press `F1` or open **Preferences > Physical keyboard** for the shortcut list. Single keys other than `F1` and `F3` apply in the player.

| Shortcut | Action |
| --- | --- |
| `Left and right arrows` | Seek backward and forward silently |
| `Up and down arrows` | Change volume silently |
| `T` | Hear the time |
| `V` | Hear the volume |
| `S` | Hear playback status |
| `Ctrl+Page Up` / `Ctrl+Page Down` | Previous or next track |
| `Page Up` / `Page Down` | Previous or next chapter |
| `Ctrl+Alt+P` | List chapters |
| `Ctrl+M` / `Ctrl+Alt+M` | Add or list bookmarks |
| `Shift+Page Up` / `Shift+Page Down` | Previous or next bookmark |
| `L` / `Shift+L` | Set an A-B loop or repeat between bookmarks |
| `Ctrl+Shift+D` | Open the sleep timer |
| `Ctrl+G` | Search the library |
| `Ctrl+Shift+H` | Open history |
| `Ctrl+L` / `Ctrl+Shift+L` | Like or dislike on YouTube |
| `Ctrl+Shift+A` | Add to a YouTube Music playlist |
| `Ctrl+Shift+M` | Open comments |
| `Ctrl+Alt+L` | Show or hide lyrics |
| `Ctrl+I` | Edit library file tags |
| `Ctrl+Shift+C` | Copy the current media link |
| `Ctrl+Alt+.` / `Ctrl+Alt+,` | Next or previous preset, announcing name and position |
| `Ctrl+Alt+V` | Show or hide video |
| `Ctrl+Alt+S` | Save a copy with effects |

### Hear playback status

`S` announces, in Windows order, the name and playback state, radio song, time or “Live broadcast.”, queue position, A-B repeat and volume.

Next come non-default speed, pitch, shuffle and repeat settings, including **Play this track only**, followed by the sleep timer.

## Preferences

Press `Ctrl+,` or choose **Preferences** on the top bar. In addition to **General**, **Playback** and **Library**, there are screens for **Accessibility**, **KeyTube**, **Radios and podcasts**, **Plugins**, **AutoDJ**, **Equalizer** and **Physical keyboard**. The equalizer is the same one you open from the top bar.

### Choose the start screen and language

Under **General > Open at startup**, choose **Library** (default), **Playlists**, **Radio**, **Podcasts**, **Plugins**, **KeyTube** or **Last used tab**. This applies at startup. Recreating the screen leaves the tab unchanged.

KeyTune is available in Portuguese, the original language, English and Spanish. On Android 13 or later, **General > App language** opens system settings to change only KeyTune’s language.

### Restore the queue

**General > Restore session on startup** is on by default. When you reopen KeyTune, the last queue returns paused on the same track at the same position. Missing files are omitted.

The “Session restored” confirmation announces the track and pause position.

### Resume long media

With **Library > Resume where you left off** enabled, set the minimum duration (5 minutes by default) and margins at the start and end (30 seconds by default). Choose **Delete resume positions** to clear saved positions.

The same screen includes history and media marks. **Plays kept in the history** appears only when history is enabled.

## Updates and help

### Check for and install an update

KeyTune checks two seconds after startup and alerts you only if it finds a new version. To check at any time, open **Preferences > General > Updates > Check for updates**.

Under **Update channel**, choose **Stable** or **Alpha (test builds)** and confirm the change. Unless you choose a channel, alpha builds follow alpha and other builds follow stable.

1. Review the new and installed versions, file, size and any alpha warning. Each detail has its own row.
2. Open **Change history** to read that version’s notes.
3. Choose **Download and install**.

KeyTune downloads `KeyTune-Android.apk` from the GitHub release, checks its SHA-256 against the accompanying `.sha256` file and opens the Android installer.

### Read the manual and release notes

Under **Preferences > General > About**, find the version, **Manual**, **Change history**, **Diagnostics** and **Credits**.

The manual follows the app language. Spanish uses the English manual until a translation is available. Each title is a TalkBack heading.

The history lists Android releases with the upcoming version first. Choose a version. With TalkBack, double-tap a topic to expand or collapse it and read each item separately.

### Prepare a report

**Diagnostics** checks the app and channel, device, internet, radio, podcasts and lyrics, with one result per row. It also tests audio from a public YouTube video without an account using both the fast method and NewPipe.

In the screen actions, **Copy report** and **Share report** include the results and last 200 app log lines, excluding account, cookie and token data.

## What’s unavailable on Android

- The tag editor’s library doesn’t recognize Opus files.
- There’s no tray icon, system-wide shortcuts, quick player or headphone monitoring output while broadcasting. Use the notification, lock screen or headset buttons for playback.
- Physical keyboard shortcuts are fixed. `Alt+Left` and `Alt+Right` move between TalkBack items. To switch tracks, use `Ctrl+Page Up` and `Ctrl+Page Down`.
- On YouTube, the dubbed audio preference applies to all videos. Per-video audio track selection is available only for local files.
- Reopening the app restores the queue without the AutoDJ session.
- TalkBack handles navigation announcements. Sounds for opening and leaving folders are available. There are no separate sounds for switching tabs or closing the app.
