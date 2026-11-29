# Changelog

## 1.13.1

### Fixed

- Downloads found on Soulseek or YouTube Music show their artwork in the Downloads window: the file's own once it's downloaded, which is also where a match's artwork is written. Before, they showed none.

### Changed

- A track no catalogue has keeps its file's own tags, and the Fix card just says it isn't in any catalogue. The form for correcting its tags there, and the button for it on its download's page, are gone: edit them in the sidebar like any other track's.

## 1.13.0

### New

- **Search Soulseek directly.** The search box now looks on Soulseek rather than Deezer and MusicBrainz, so bootlegs, edits, VIPs and anything else no catalogue has can be found. Results come in as peers answer, one line per track, with its best copy's quality, its length and how many peers share it. Copies of the same track are grouped, and an original and its bootleg stay apart. ▸ shows every copy, to download a particular one; if it fails, the others are tried.
- **YouTube Music in the same search.** Toggle Soulseek and YouTube Music in the results' header to search either or both. Your choice is kept. When Soulseek finds nothing there's a link to search YouTube Music too.
- **Identified after downloading.** What you download is what you picked. While it downloads it's matched to Deezer or MusicBrainz: a sure match tags it, and otherwise it keeps its own tags, including any key, tempo and artwork it came with. When it could be one of several catalogue tracks, its download says so, and **Choose its match** shows them to pick from, or **None of these**. A track no catalogue has can have its tags corrected by hand.
- **Choose between matches when identifying.** Identifying a collection track lists the other catalogue tracks it could be, to use instead, and a track nothing matched shows its own tags to correct and apply.

### Changed

- When nobody answers a search, it says that Soulseek peers ignore searches naming some major-label artists, and to try the album and title instead.
- Fetching a playlist's tracks and upgrading to lossless no longer take a bootleg, VIP, dub, flip, rework or mashup for the original.
- Deezer's 30-second previews are no longer in the search results, as Soulseek's files can't be played before they're downloaded. Playlist tracks still have them.

### Fixed

- YouTube Music downloads work on Windows again. When yt-dlp can't read the browser's cookies (Chrome, Edge, Brave and Vivaldi encrypt them so only they can), the download goes ahead signed out at 128 kbps, and its page says why. Windows offers only Firefox to sign in with.

## 1.12.0

### New

- **Edit several tracks at once.** Select more than one track and the sidebar shows how many, with their title, artist, album, genre, key, rating, comment and colour: what they all have, or `…` where they differ. Whatever you set there is set on all of them, and undone in one step. ⌘1 to ⌘5 rate them all.

### Changed

- Undo, redo and adding files say how it went in a toast that goes by itself. Before, it was a line over the track list that stayed until dismissed.

## 1.11.0

### New

- **Folders stay as you left them.** Which folders of playlists are open and closed is kept between runs, for your library and for each stick or other library, which comes back as it was when it's opened again.
- **Folders work like an editor's.** ⌥-click a folder's arrow (Alt-click on Windows), or press ⌥← or ⌥→, to close or open it and every folder inside it. Collapse All is a button over the playlists, and Collapse All and Expand All are in their right-click menu. With a folder picked, ← on a closed one goes up to the folder it's in and → on an open one goes into it. A drag resting on a closed folder opens it, and a playlist picked from elsewhere, as from a track's playlists, opens the folders it's in.
- **Drop playlists exactly where the line shows.** Dragging playlists over the top or bottom edge of a row shows a line where they'll go, before or after it, and over a folder's middle puts them inside it. Drop them on the Playlists heading to take them out of every folder to the top, or on the space below the playlists to put them last. Before, a playlist could only go into a folder or just before another playlist.
- **Filter by whether a track is in a playlist.** Filter has a Playlists part: In a playlist, or In no playlist, to find the tracks you haven't put anywhere yet.

### Changed

- Sorting by Playlists puts tracks in no playlist first going up and last coming down, as an empty value sorts in any other column. Before, they always came last.
- Sorting by Playlists works on a USB stick too. Before, it left the stick's tracks in their own order.
- The Playlists column can be shown while looking at a playlist, not only the whole collection, to see where else its tracks are.

## 1.10.0

1.9.0 was never published: its macOS build couldn't get a machine. Its changes, below, come out with this one.

### New

- **Drag several playlists at once.** Pick playlists with ⌘- or Shift-click and drag any of them: they all go together, between your library and a stick or another library, or into a folder or a new place in the same library, keeping their order. A move within a library is undone in one step.
- **A real progress bar for bringing tracks in.** Bringing tracks or playlists in from a stick or another library shows which step it's on, how many tracks and gigabytes are copied, and about how long the copying has left. Before, it only said it was busy.

### Changed

- Tracks brought in from a stick or another library are copied three at a time, which keeps the drive busy while each copy is checked.

## 1.9.0

### New

- **Downloads try every quality in turn.** Lossless files on Soulseek come first, then lossy ones, then YouTube Music, until one works. Before, lossy files were only tried when no lossless one was found, and YouTube Music only by hand. YouTube Music is used when Fall back to lossy is on and yt-dlp is installed.
- **Every source, to pick by hand.** A download's page lists what it found, best first: lossless and lossy files on Soulseek, the YouTube Music songs it matched, and other files found. Pick any of them to try it now, even while the download is still searching or queued at a peer.
- Get from YouTube Music is offered on any download that hasn't finished, including one queued at a peer.

### Changed

- "Get lossless" is now "Download", everywhere.
- A lossy copy never replaces a file in your library: downloading a track again only replaces it with a lossless one.

### Fixed

- YouTube Music downloads no longer fail with "Requested format is not available" when signed in with a browser and yt-dlp can't get the audio that way. They're downloaded signed out instead, at 128 kbps.

## 1.8.0

### New

- **Other libraries beside yours.** Open library… at the foot of the sidebar opens a USB stick, or a folder with a rekordbox master.db in it (a backup, another computer's library, one kept on a drive). It gets its own part of the sidebar under yours, which is then labelled Master library, and you can open several.
  - Browse and play its tracks as you do your own, with their beat grids, cues and waveforms.
  - Drag tracks or playlists from one library to another. Whatever they come from wins: tracks you don't have are copied in, and ones you have take its beat grid, cues, rating and colour. Playlists with the same names in the same folders are updated to match.
  - Right-click a library's title to import or update your library from all of it, read it again, or close it. Right-click tracks or playlists to send them elsewhere.
  - A drive plugged in with a library on it is offered in the sidebar. A stick's library closes when it's pulled out, and the libraries you had open open again next time.
- **Changing a stick, then writing it.** Playlists made, renamed, deleted or filled on a stick, and your library's tracks and playlists dragged onto it, wait to be written, shown in italics. The USB button says how many changes are waiting; Apply to drive writes them all at once, both of the stick's databases alike. "Update Stick from Library" lines up the playlists it was exported with.
- New playlist and New folder are icons beside PLAYLISTS, in each library.

## 1.7.0

### New

- **Downloads window.** Downloads now have their own window, opened from the Downloads button at the foot of the window. It lists what's under way, what found no source or failed, and what's finished.
  - Pick a download to see its Soulseek sources, other files found, YouTube Music and places to buy it. A finished one can be shown in the library.
  - Select several to search again, cancel or remove them together. "Clear finished" tidies the list; the tracks stay in your library.
  - The button shows how many are downloading, and turns red when some need a look.
  - It opens when you start a download, once for a batch started together. Turn that off in Settings → Soulseek → Downloads.
  - A notice says when a download finishes while the window is closed.
- The selection's total length shows beside the number of tracks selected.
- A list opens scrolled to the track that's playing.

### Changed

- **Two searches.** ⌘F, or the magnifying glass beside Filter, searches the list being shown. ⇧⌘F and the field at the foot of the window search online, and say which playlist what you get goes into.
- Searching online shows that it's working, and can be cancelled with the Cancel button or Esc.
- Downloads no longer appear among the tracks in the list.
- Adding tracks a playlist already has says how many were left out.

### Fixed

- A file that can't be read to its end says where it stopped, instead of seeming to end early.
- The last moments of a track are no longer cut off when the next one starts.
- Keys no longer act on the list behind the USB and Downloads windows.

## 1.6.0

### New

- **Drag and drop.** Drag files and folders from Finder or Explorer onto the window to add them to the collection. Before, the window opened them itself.
  - Dropped on a playlist in the sidebar, they join that playlist too; dropped anywhere else, the playlist that's open.
  - The window says where a drop will put them while you drag.

## 1.5.0

### New

- **Export to USB.** Put playlists on a USB stick for CDJs and other players, from the new USB button in the bottom bar. The stick gets the audio, its analysis and both player databases, so it works on older and newer players.
  - A stick exported before is brought up to date: only what changed is copied, and tracks no longer chosen come off.
  - Shows what an export will copy and the room it needs before it starts.
  - Can convert files older players can't read to AIFF, WAV or MP3.
  - Can be stopped part way, leaving the stick as it was, and can eject the stick when it's done.

### Changed

- **One library, opened at launch.** Jim Box now opens the library rekordbox is set to use on this computer, without asking. The welcome screen, the library chooser and "Switch library" in Settings are gone.
- Settings, downloads and playlists saved for that library carry over.

### Fixed

- Cue names and downbeats in the track player.
