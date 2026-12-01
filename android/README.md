# KeyTune for Android

A music and video player for Android phones, made for people who use TalkBack. It is the phone version of [KeyTune for Windows](../README.md): local files, YouTube and YouTube Music, online radio and podcasts, lyrics, an equalizer and an AutoDJ, with the same playlists and rules.

[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)

**[Releases](https://github.com/Ed-Fe/KeyTune/releases)** · [Manual](docs/manual.en.md) · [Português](README.pt-BR.md)

## What it does

- Plays audio and video from a folder you choose, with speed, repeat, shuffle, skip silence and a sleep timer. Playback goes on in the background, with the notification, the lock screen, headphones, watches and cars.
- Playlists in `.m3u8`, the same files as on Windows, with export to a folder on the phone. Smart playlists follow the Windows rules.
- Long media picks up where you left off, with bookmarks inside a track and A-B repeat of a section.
- KeyTube: YouTube and YouTube Music in one list, with search, pasted links, your playlists, subscriptions, notifications, comments, live chat, chapters and transcripts. SponsorBlock is available, off by default.
- Online radio from [Radio Browser](https://www.radio-browser.info/), by country, genre and language.
- Podcasts from Apple's free directory or any feed address, with subscriptions, OPML import and export, and downloads.
- Lyrics for the current track, a tag editor for MP3, FLAC, Ogg and M4A, an equalizer with the Windows presets, ReplayGain and volume normalization, crossfade and an AutoDJ that mixes on the beat.
- Physical keyboards use the Windows shortcuts.
- Interface in English, Portuguese and Spanish.

KeyTune speaks what changes (track, speed, errors, downloads) without moving the TalkBack focus, and you choose which announcements and sounds you want. When you open it again, the queue comes back paused where it was.

## Installing

KeyTune for Android is not on the Play Store. Download `KeyTune-Android.apk` from a [release](https://github.com/Ed-Fe/KeyTune/releases) and open it on the phone; Android asks once to allow installing apps from your browser or file manager. It runs on Android 8 or later.

Test builds come from the "Android" workflow in GitHub Actions, as the `keytune-android-debug` artifact. They are signed with a test key, so moving from a test build to a release build means uninstalling KeyTune once.

## Getting started

- In the **Library** tab, tap **Choose folder** and pick the folder with your music. Double tap a file to play it; the other actions (play next, add to queue, add to a playlist) are in the TalkBack actions menu and on long press.
- The mini player at the bottom opens the player. Its first item is the title block, whose TalkBack actions play, pause and change tracks. **More options** has two parts: Playback (speed, pitch, repeat, shuffle, autoplay, the timer, the equalizer, AutoDJ) and Current media (bookmarks, A-B repeat, lyrics, tags and the rest).
- **KeyTube** and **Preferences** are at the top of the screen.
- With a physical keyboard, **Preferences > Physical keyboard** lists the keys.

Everything else is in the [manual](docs/manual.en.md).

## Running from source

You need JDK 17 and the Android SDK (Android Studio brings both).

```
git clone https://github.com/Ed-Fe/KeyTune.git
cd KeyTune/android
./gradlew assembleDebug
```

The APK goes to `app/build/outputs/apk/debug/`. Unit tests: `./gradlew testDebugUnitTest`. Every push that changes `android/` builds the app, runs the tests and lint, opens every screen on an emulator and keeps the test APK. Release builds are signed with a key kept in the repository secrets (see [signing/README.md](signing/README.md)). Testing with TalkBack, translations and updates are covered in the [developer notes](docs/development.md) (in Portuguese).

## Contributing

- Bugs: [open an issue](https://github.com/Ed-Fe/KeyTune/issues/new/choose), say it is about the Android app and include the Android version and the phone model.
- Ideas and questions: [discussions](https://github.com/Ed-Fe/KeyTune/discussions).
- Code: read [CONTRIBUTING.md](../CONTRIBUTING.md).
- Translations: the Portuguese source is `app/src/main/res/values/strings.xml`; English and Spanish are in `i18n/en.po` and `i18n/es.po` (see the [developer notes](docs/development.md#traduções)).

## Credits

Created by [Eduardo Ferreira](https://github.com/Ed-Fe), with the people credited in the [Windows README](../README.md#credits).

Built on [AndroidX Media3](https://developer.android.com/media/media3), [NewPipe Extractor](https://github.com/TeamNewPipe/NewPipeExtractor), [jaudiotagger](https://bitbucket.org/ijabz/jaudiotagger), [Radio Browser](https://www.radio-browser.info/), [LRCLIB](https://lrclib.net/) and [SponsorBlock](https://sponsor.ajay.app/). The AutoDJ transition effects come from [Mixkit](https://mixkit.co/) (see `src/player/autodj/sounds/LICENSE.md` at the root) and the notification sounds are CC0 (see [CUES_LICENSE.md](CUES_LICENSE.md)), the same as on Windows.

Some of the code was written with help from an AI assistant (Claude Code).

## License

[GPL-3.0](LICENSE), because the app uses NewPipe Extractor, which is GPL-3.0. This covers only the `android/` folder; KeyTune for Windows keeps the [MIT license](../LICENSE).
