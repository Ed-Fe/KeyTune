## [Unreleased]

### Added

- **Publish a radio station to the directory**: in the **Online radio** tab, **Add radio to the directory...** (the button next to **Add radio manually...**, or the same item in the **Actions...** menu) registers the station on Radio Browser. The listing is public and KeyTune cannot undo or edit it. If the address already exists, KeyTune says the name of the station that is already there and does not send it. If the directory refuses, the check fails, or the answer does not arrive after sending, it shows what happened and asks whether you want to return to the form, with No selected. When the answer does not arrive, search for the station before trying again.

- **FM radio presets in the equalizer**: **FM radio** imitates the sound of an FM station, with a limited frequency range and the music compressed to sound loud and steady. **Full-bodied FM radio** is the gentler version, with light compression that keeps the beat and more body in the bass.

- **Compressor**: the equalizer tab has a new **Compressor**, with **Light**, **Strong** and **Night mode**. It applies to every tab, including the quick player, and works with the equalizer off. Night mode brings up the quiet parts without letting the loud ones blast.

- **Normalize volume**: in the **Effects** group of the equalizer tab, makes media recorded quietly and loudly play at a similar volume. It applies to every tab, including the quick player, and works with the equalizer off. With radio and other media over the internet, the sound may take up to about 2 extra seconds to start.
- **Skip silence**: in the same group, plays the long pauses in podcasts and audiobooks at 4 times the speed, without cutting anything, so the position and the resume point stay correct. Live radio and videos play normally, and silence is not skipped during a crossfade or an AutoDJ mix, nor at the end of a track that will have one. Neither option has a default shortcut; you can assign one in **Settings > Customize keyboard**.

- **Hidden surprises**: KeyTune now has a few secrets. Happy hunting!

- **Ambiences in the equalizer**: new presets **AM radio**, **Telephone**, **Old vinyl**, **Neighbor's party** and **Car sound system**.
- **Special effect**: the equalizer tab has **8D audio** and **Concert hall**, in the new **Effects** group, together with the compressor.
- **Preset dial**: `Ctrl+Alt+.` and `Ctrl+Alt+,` move to the next or previous preset.

- **Year in review**: **Library > Year in review...** sums up your year in music from the history: most played tracks and artists, listening time, favorite month and weekday and the first track of the year.

- **Announcer mode**: in **Preferences > Playback**, in the **Announcer** group, a voice announces each song over its start, with the music dropping gradually. You can choose the speech engine, the voice, the rate and the volume, and listen to a sample.
- **Per-playlist AutoDJ**: **Playback > AutoDJ for this playlist...** (also in `Shift+F10` on the list) turns AutoDJ on or off in that playlist only and picks its profile, transition length, DJ effects and crossfade. Anything not changed follows Preferences. When you switch tabs, the screen reader says the AutoDJ of a playlist that has its own settings. The choice comes back with the player and goes along when you save the playlist.

- **Alpha update channel**: in **Preferences > General**, in the **Updates** group, **Update channel** chooses between **Stable**, the default, and **Alpha (test builds)**. On alpha, KeyTune also offers the test builds, published with every change to the code, and always the newest between the stable version and the alpha. They may have bugs, and KeyTune warns about that when you switch channels. On stable, nothing changes: test builds are never offered.

### Changed

- **Sounds in the radio lists**: the **Online radio** tab now plays the same notification sounds as KeyTube when opening a list, going back to the previous one and loading more items.
- **Radio languages in a single list**: in **Online radio > Languages**, each language appears once, named in the interface language, and opens all its stations in a single list. Before, the same language showed up in several items, such as "portuguese", "brazilian portuguese" and "português", spread over several pages. The station details box also shows the language with these names.
- **Esc in the radio and KeyTube tabs**: when you open the tab again after closing it with `Esc`, the list comes back on the same item and, if the focus was on it, the focus goes back to the list. Before, the selection went back to the first item and the focus landed on the search field.

### Fixed

- **Equalizer preset editor description**: when it opens, the screen reader now reads only the introduction, without the help texts and band labels.
