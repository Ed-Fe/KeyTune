## [Unreleased]

### Added

- **Synced lyrics**: when LRCLIB has synced lyrics, the lyrics panel (`Ctrl+Alt+L`) follows the song. **Current line** shows the part that is playing, the cursor of the lyrics field moves to it while focus is outside the field, and **Read the current line aloud** (`Alt+U`) makes the screen reader speak each line as it starts. Without synced lyrics, the panel shows the plain lyrics, as before.
- **Shortcuts on more fields**: in the **Radios** tab, **Search for a radio station or paste an address** (`Alt+E`) and **Where to search** (`Alt+W`); in **KeyTube**, **Search or paste a link** (`Alt+E`), **Where to search** (`Alt+W`) and **Type** (`Alt+T`); in the **Equalizer**, **Preset** (`Alt+T`), **Preset description** (`Alt+I`) and, in the preset editor, **Preamp** (`Alt+P`); in **Preferences > Accessibility**, **Listen to the sound** (`Alt+L`), **Choose a file for the sound...** (`Alt+F`) and **Back to the original sound** (`Alt+B`).

### Changed

- **Lyrics search**: LRCLIB is now queried by the artist, the title and the length of the track, and video title decorations such as *(Official Video)* are left out. This finds the right version of the song more often.
- **Radios and KeyTube**: the **In** box next to the search field is now called **Where to search**.

### Fixed

- **Lyrics without internet**: the panel said the lyrics did not exist when the problem was the missing connection. It now says it could not look them up and tries again when you reopen the panel.
- **Lyrics panel**: `Esc` closes the panel with focus on the **Copy full lyrics** button too, not only on the lyrics field.
