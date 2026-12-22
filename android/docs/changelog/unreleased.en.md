## [Unreleased]

This version repairs KeyTube downloads, mainly with a YouTube account connected, and shows what happens to each song while it downloads.

### Added

- **Download progress**: **Download all** opens a screen with one line per song: in the queue, the step and percentage, finished or not completed, with the reason. If you close the screen during a download, return to it from the notification.
- **Current download bar**: it sits above the mini player and, when you touch it, TalkBack reads the name, step and percentage.
- **Spoken steps**: KeyTune speaks the preparation, percentage and conversion. To hear only the result, turn off **Download steps and percentage** under **Preferences > Accessibility > Spoken announcements**.
- **Download the ones that failed**: under **Actions**, it retries only the downloads that failed, in the same folder and with the same options. The option disappears when none is left, and **Remove from the list** discards those YouTube doesn’t allow.

### Fixed

- **KeyTube downloads that failed**: when YouTube asked to confirm you are not a robot, a download could end in a connection error even with the account connected. KeyTune now uses the account in those cases, for playback too.
- **Audio in original quality**: on some phones, Android refused WebM files and the song was not saved. It is now saved as Opus, without re-encoding.
