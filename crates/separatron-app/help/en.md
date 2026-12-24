# Separatron Help

Separatron splits a song into its instruments, finds its chords and its lyrics, and plays them back together so you can practice, learn, or sing along. Everything runs on this computer.

## Add songs

- **File > Import…** adds audio files (MP3, WAV, AIFF, M4A, FLAC, CAF). You can also drag files onto the window. The import sheet fills in the title and the artist from the file (without a CD's track number in front); change them if needed and choose a preset. The **+** button over the list offers both kinds of import.
- **File > Import from YouTube…** downloads one song from a YouTube or YouTube Music link you paste, then separates it. In Settings > Engine, you can choose the browser whose YouTube session is used, for songs that need an account.
- **View > Sort by…**, or the sort button over the list, sorts the songs by date added, title, artist or duration, ascending or descending. Recent always shows the newest songs first.
- The search field over the list finds songs by title or artist. The inspector (**View > Show Inspector**) changes a song's title, artist, and notes; **Delete Song…** removes it, with Undo.

## Separate a song

- The first separation installs the engine (Python and the models). It takes a few minutes, once.
- Three presets: **Fast** (6 tracks, under a minute), **Standard** (6 tracks with better vocals) and **Maximum** (12 tracks: lead and backing vocals, drums in detail).
- **Song > Separate** uses the song's preset; **Separate With** picks another one. One song is separated at a time; the others wait in line. **Cancel Separation** stops it.

## Play and mix the tracks

- The bar at the top plays the song: back to start, play or pause, loop, the playhead, the volume, and the speed (slower or faster without changing the pitch). It stays at the top over the tracks and over the lyrics.
- The volume goes up to 200%: above 100% it amplifies a song recorded too softly. The **level meter** at the right of the tracks shows what you hear: green, yellow near the top, red when it is too loud. In the red, a limiter squeezes the loudest moments so they don't crackle, but the sound loses its punch: lower the volume. The light on top stays red two seconds after; click it to turn it off.
- Each track has its switch (on or off), **S** (solo: only this track), its volume and its pan. The drum parts are grouped under Drums, and can be shown one by one.
- The icon beside the **Guitar** track (or **Track > Split the Guitars…**, Ctrl+Alt+Shift+G) splits it into **Acoustic** and **Electric** guitars, with a third track, **Remainder**, for what belongs to neither when it can be heard: together they are the Guitar track again. It takes a few minutes, more without a graphics card, and you can listen to the song meanwhile. The icon beside **Guitars** joins them again; splitting once more is then immediate. The result depends on the song: two guitars of the same sort stay together.
- **Right-click a track** to rename it, or to take it out of its group (Drums, Guitars): it then has its own row under the group, and the same menu puts it back. A group can be renamed too. A double-click on a track's name also renames it, and **Track** has the same choices (Ctrl+Alt+N, Ctrl+Alt+Shift+J). A track's name is also used in exports; leave it empty to get its own name back.
- Click or drag on a waveform to move the playhead. Zoom in and out to see a part of the song closely.
- The **Playback** and **Track** menus do all of this from the keyboard.

## Tempo, loop, and metronome

- After a separation, Separatron finds the beats of the song and its tempo, shown in BPM in the bar at the top. Click it to set another tempo: type it, halve or double it, or click **Tap** on the beats. **Use** goes back to the tempo found. **Song > Find Tempo Again** finds it again.
- Drag on the time ruler over the tracks to choose a part to loop: it starts and ends on the beats (hold Alt to leave them). Drag its edges to resize it, or grab it on the ruler to move it; the **Loop** checkbox plays it over and over. Turned off, the part stays on the ruler, dimmed, ready to loop again. **I** and **O** set its start and end at the playhead; **Playback > Clear Loop**, or a right-click on the ruler, takes the part away: **Loop** then loops the whole song.
- The **Metronome** track under the others clicks on the beats: its switch, its volume, and its sound (click, wood block, or beep), the first beat of each bar higher. With the tempo found, it follows the band; with a tempo set, it keeps that tempo from the first beat. It keeps time at any speed.
- **Count-In** (**Playback > Count-In**, Ctrl+Alt+Shift+B, or its checkbox to the right of the playhead slider) counts 4, 3, 2, 1 with drumsticks before the song starts, a large number over the page. It counts one or two bars at the song's tempo and at the speed you play it, and it has its own volume, both in the small menu beside the checkbox (or under the tempo). Space during the count calls it off.

## Chords

- After a separation, Separatron finds the chords in the tracks without vocals and drums. **Chords** in the toolbar shows them under the tracks; click a chord to go there.
- With the chords shown, **Chord Diagrams**, the box under the tracks (or **View > Show Chord Diagrams**), shows how to play each chord on the guitar as the song plays: the chord playing in the middle, the ones before and after fading on each side. Drag its top edge to make it taller or shorter; click a diagram to go to that chord.
- Click a chord in the row at the bottom to go to it and bring its diagram to the middle. Double-click it there (or **Song > Change Chord…**) to change the chord: search for it (Am7, F#m, D/F#) or choose its root, its kind and its bass, then go from one position on the neck to the next with ← and →. **Save** changes the chord there (or every one like it in the song) and keeps the position for that chord in the song. **Song > Revert to Original Lyrics and Chords…** puts back the chords as found.
- **New Position** and **Edit Position** draw your own position on the diagram: click a string at a fret to put a finger there, again to number it, and click over the nut to leave a string open or mute it. Check **Barre** to hold the strings of a fret with one finger: two dots are enough, the strings between them are held too. Your positions are kept for every song; a position of the app's that you correct shows yours in its place, and **Restore Original** gives it back.
- **Key** in the toolbar (or **Song > Key**) plays the song in another key, up to six semitones higher or lower: every track is transposed as it plays, except the drums, and the chords follow everywhere. The key in brackets is a guess from the chords. It is kept with the song, and nothing in its files changes: **Original Key** brings the recording back. With a capo too, the chords are the shapes to play in the new key. **Export** offers the new key or the original one.
- **Capo** puts a capo on the song: the chords are shown as the shapes you play with the capo on that fret, while the song keeps its pitch. Below 0, down to -4, it is for a guitar tuned lower: at -1, tuned a half step down, an E♭ in the song shows as E.
- **Song > Find Chords Again** finds them again.

## Chord grid

- **Chord Grid** in the toolbar (**View > Chord Grid**, Ctrl+3) shows the chords in a grid: a box per beat, a line between bars, four bars in a row. A chord is written where it starts; **N.C.** means no chord. The beats are the metronome's, so a tempo you set moves the grid too, and with a capo it shows the shapes you play.
- The beat playing is lit and the grid follows the song. Click a beat to play from there, drag over beats to loop them, and double-click a chord to change it, or an empty box to add a chord there. Right-click a box to change, add, or remove its chord.
- The parts of the song (Intro, Verse, Chorus…) are guessed from the lyrics (the words sung again and again make the chorus) and from the chords heard again; verses in a row make one verse.
- Right-click a bar to **Split Section Here**, change the section's kind, rename it, or **Merge** it with the previous or the next one. Click a section's label for its panel (kind, name, merge, split at the bar playing), and drag the label to move where the section starts. The same actions are in **Song**.
- **Edit > Undo Section Change** (Ctrl+Z) and **Redo** (Ctrl+Shift+Z) undo and redo every change. **Guess Sections Again…** asks first, then forgets your changes.
- **File > Export Chord Grid as PDF** (Ctrl+Alt+P, or **PDF** in the toolbar of the Chord Grid) prints the grid with its sections, in one or two columns, at the text size you choose, with a preview.

## Lyrics

- **Lyrics** in the toolbar shows the lyrics with the chords over the words. The line being sung is lit and the view follows the song; click a line to play from there.
- The lyrics come from LRCLIB when the song is known there (Settings > General), otherwise they are heard in the vocals. **Song > Find Lyrics Again** finds them again.
- The button under the lyrics opens the track controls: turn tracks on or off and set their volume without leaving the lyrics.

## Edit the lyrics and chords

- **Edit** (on the Lyrics page) opens the editor. Click a line to type in it; Return cuts a line, Backspace at its start joins it to the one before.
- Click a chord to rename it, move it, or delete it; drag a chord onto any letter. Save keeps the changes.
- **Revert to Original Lyrics and Chords…** brings back the lyrics or the chords as they were found.

## Tuner

- **Tools > Tuner** (Ctrl+Shift+T, or the tuning fork in the toolbar) tunes a guitar or a ukulele with your computer's microphone or an audio interface. The song pauses, and the microphone is only on while the tuner is open: nothing is recorded.
- Choose the tuning at the top: standard, drop D, DADGAD, open tunings, a half step down… and four for the ukulele. Play a string: the needle shows how far it is, in cents, and says whether to tighten or loosen it. While it is in tune, the zone in the middle fills up in green, then a bell rings.
- With **Auto**, the tuner finds the string you play. Click a string beside the headstock to stay on it.
- The button beside Auto chooses the microphone, the headstock drawn, how close counts as in tune, how long to hold the note, and how fast the needle moves.

## Export

- **Export…** saves the tracks one by one or the mix of the tracks that are on, in WAV, FLAC, or AAC.
- **Export… > Audacity** makes one Audacity project with a track for each, set as in the mixer, and the chords and lyrics as label tracks. Choose **Audacity 3 and 4 (.aup3)**, which both open (Audacity 4 converts it), or **Audacity 4 (.aup4)**. **Export… > SoundCraft** makes a SoundCraft session in a new folder, with the tracks in 32-bit WAV and the chords and lyrics as markers.
- **Export Lyrics as PDF or Word…** saves the lyrics with their chords, in one or two columns, with the font size and margins you choose. The PDF is ready to print. The Word document (.docx) opens in Word, Pages, LibreOffice, or Google Docs, ready to edit: every letter has the same width, so the chords stay over their letters.
- This export can then be imported into an app like [FretBinder](https://apps.apple.com/ca/app/fretbinder/id6800051428?l=fr-CA), a digital binder for your scores, tabs, and chord charts.

## Playlists

- **File > New Playlist** makes a playlist. Add songs with **Add Songs to Playlist…**, or from the Edit menu, which lists the playlists the song can go in.

## Settings

- **General**: the language, the confirmation before deleting, the preset used by default, and the lyrics search online.
- **Engine**: where the engine is installed, its state, and Reinstall; the browser used for YouTube.
- **Appearance**: light, dark or as the system, and the accent color.

## Keyboard shortcuts

Every action has a menu item and a keyboard shortcut. **Help > Keyboard Shortcuts** lists them all.
