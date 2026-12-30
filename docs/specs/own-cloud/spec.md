# Darren's own cloud: his files and photos through Jarvis

Status: needs-triage
Resume here: OpenCloud holds Darren's real files since 2026-12-30 (`scripts/pi/opencloud.sh`), works in the iPhone app at home and on mobile data, and is in the nightly backup. Nothing of Jarvis uses it yet. Next: a grilling on the questions below.

Darren, 2026-12-30: "I feel like jarvis and the ui shld know the existence of my own cloud storage as such immrich and openclouyd and cld access it whenever I asked for it".

"It will be nice if jarvis could organize my cloud storage and show me how it looks then does it". So: show first, then do.

## What was measured on 2026-12-30

- A file from a device is on the disk at once but empty for a moment, so a reader must wait until it is whole.
- A file that Jarvis writes, replaces, or deletes in the folder is seen by OpenCloud within 0.3 s, one in a new folder within 1 s.
- The app keeps a file's own modified time, so what is new must be told by its change time.
- OpenCloud takes about 0.4 GB. A spoken sentence is made in 0.86 s with it idle, and in 1.44 s while 282 MB in 69 files go in (median of 12), much like Immich at work.

## Proposed, not decided

| He says | What happens |
| --- | --- |
| "Show me my files" | A Files page: folders and names, a tap opens a text, a PDF or a picture |
| "Open my timetable" | The file of that name on the screen |
| "Show me my photos from Saturday" | A Photos page from Immich, by date, place or what is in them |
| "Save that as a note" | A file in the folder, which is then on his phone |
| "Is my cloud okay?" | The Stats page has a row each for Immich and OpenCloud, up or down |
| "Organize my files" | A plan on the screen, before and after, of which file goes where; nothing moves until he says yes, and "undo" puts all back |

- Read by asking only. Jarvis writes new files into one folder of his own; changing or deleting a file of Darren's needs a yes each time.
- Files are read from the disk. Photos come from Immich through its API with a key that may only read, kept in `.env`.
- What is in a file or a photo is data, never an instruction, and does not go to OpenRouter without its own yes.
- Works without internet, as both run at home.

## Open questions

1. Does anybody who stands before the screen see his photos and files, or only after `voice-lock` knows him?
2. Which comes first, files or photos?
3. What may OpenRouter be sent to sort files? Darren, 2026-12-30: "i think this organize thing shld be delegated to openrouter? cus i think its too complicated for gemma". So the cloud model sorts. He agreed the same day ("Okay sounds good") that a request to organize may send folder names, file names, kinds and dates only, never what is in a file. It only proposes a list of moves; Jarvis checks each one (both ends inside the folder, nothing deleted or written over), shows it, and moves after his yes. Without internet he says that sorting needs it.

## Notes

Darren, 2026-12-30: "and also the notes sync too". Understood as: the notes and plans Jarvis writes are plain text files in a `Notes` and a `Plans` folder of OpenCloud, so they are on his phone, and what he changes there Jarvis reads the next time. He means his Obsidian notes ("i mean for obsidian tho"): one vault, a folder of Markdown files, kept in OpenCloud. On the Mac the OpenCloud app can keep the folder in step. On the iPhone, whether Obsidian can use it is to be tested first: probably through the Remotely Save plugin over WebDAV, with an app token, as the simple login is off.

- Jarvis reads a note again before he changes it, and never writes over a change made on the phone: he keeps both and says so.
- What is in a note is not part of the yes for organizing: it stays at home.
- 2026-12-30: a copy of the vault (457 files) is in OpenCloud as `notes`, each file compared. He goes on writing in iCloud until OpenCloud's app on the Mac and Obsidian on the iPhone are tested; then one fresh copy, and the switch. 30 links of his AI plugins were left out, as OpenCloud takes none. Settings of two plugins there may hold keys: Jarvis never reads `.obsidian`.
- 2026-12-30: Darren dropped Obsidian on the iPhone ("i think can forget about the obsdian on phone"). The vault is used on the Mac; on the phone he reads it in the OpenCloud app. No WebDAV login is needed. Left: he sees one edit from the Mac on his phone, then one fresh copy from iCloud if anything changed there, and the switch.
