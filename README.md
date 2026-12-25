# Vault Desk

A small Windows app over an Obsidian vault: an agenda widget for the desktop and a full dashboard. It only reads the vault. Nothing in it can change a note, a calendar event or a task.

## Run it

If an older Vault Desk is running, quit it from its tray icon first. Your settings stay.

1. Put `VaultDesk.exe` in a folder of its own, such as `C:\Apps\VaultDesk`. It needs no installer and no admin rights.
2. Double-click it. Windows doesn't know who made it, because it isn't signed, so it shows "Windows protected your PC". Choose **More info**, then **Run anyway**.
3. The widget opens at the right edge of the screen and the dashboard opens beside it. The app looks for the vault in Obsidian's own list, then in OneDrive. If it asks, paste the folder's path.

If Smart App Control is on in Windows 11, it blocks unsigned apps, and Microsoft gives no way to allow just one. Check it in Windows Security, under App & browser control. Leave it on if it is on: the way around it is a signed copy of the app.

Keys: Ctrl+K searches and Enter opens the first match. Alt+1 to Alt+8 open the shortcuts. Esc goes back to the day. F5 refreshes. Hold Shift and drag the widget's top bar to move it while it's locked.

## What's in it

- **Top line:** what's left today, not counting care and sleep. The red count opens the late tasks.
- **Day line:** the whole day to scale. The wave ends at now.
- **Tasks:** pills filter the list. Tasks that are over a month late stay folded under Late.
- **Shortcuts:** click a topic, such as School, to see its notes, newest first.
- **Reading a note:** the notes it links to and the ones that link to it stand beside it.
- **Settings:** four colors, light or dark, a drawn background (night train, lake, city or plain), and where the widget sits.

To remove it: turn off **Start with Windows** and disconnect the accounts in Settings, quit from the tray icon, then delete the .exe and `%APPDATA%\VaultDesk`.

## Connect Google Calendar and Todoist (optional)

Do this only inside the app's Settings. The keys go into Windows Credential Manager under your Windows account, and into nothing else.

**Google Calendar:** on the web, open Settings, pick the calendar, choose **Integrate calendar**, and copy **Secret address in iCal format**. Paste it in the app. It can only read that one calendar. Anyone who has the address can read it too. **Reset** on the same page cancels it.

**Todoist:** on the web, open Settings, **Integrations**, **Developer**, and choose **Copy API token**. It has full access to the account, so treat it like a password. The app only ever asks for the task list. **Issue a new API token** on the same page replaces the old one.

The app talks to `calendar.google.com` and `api.todoist.com` only, over HTTPS, and only once they are connected.

## What it reads in the vault

- `health/weekly-routine.json` for the agenda while no calendar is connected
- `TaskNotes/` for tasks
- `daily/` for the daily log
- every other `.md` file for search, links, topics and the note reader

Health and money tasks stay hidden until you turn them on in Settings. Until then, what follows ", then" in a block's name is hidden too. Other calendar titles show as you wrote them.

Files that OneDrive keeps online only are skipped, not downloaded.

## Build it

On Windows: install Rust, then `cargo build --release`. On Linux, for Windows: add the target `x86_64-pc-windows-gnu` and `mingw-w64`, then `cargo build --release --target x86_64-pc-windows-gnu`. Checks: `cargo test --features testkit`.

## Licences

The source is GPL-3.0, because it uses Slint under that licence. Icons are from Lucide (ISC) and the font is Google Sans Flex (OFL). Both licences are in `ui/`.
