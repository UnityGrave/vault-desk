# Vault Desk

A small Windows app over an Obsidian vault: an agenda widget for the desktop and a full dashboard. It never changes a note or a calendar event. Tasks in Todoist can be ticked off, added and edited in it.

## Run it

If an older Vault Desk is running, quit it from its tray icon first. Your settings stay.

1. Put `VaultDesk.exe` in a folder of its own, such as `C:\Apps\VaultDesk`. It needs no installer and no admin rights.
2. Double-click it. Windows doesn't know who made it, because it isn't signed, so it shows "Windows protected your PC". Choose **More info**, then **Run anyway**.
3. The widget opens at the right edge of the screen and the dashboard opens beside it. The app looks for the vault in Obsidian's own list, then in OneDrive. If it asks, paste the folder's path.

If Smart App Control is on in Windows 11, it blocks unsigned apps, and Microsoft gives no way to allow just one. Check it in Windows Security, under App & browser control. Leave it on if it is on: the way around it is a signed copy of the app.

## The widget's buttons

They work like the ones in Agenda Widget.

| Button | Left click | Wheel click | Right click |
|---|---|---|---|
| Lock | Lock or unlock | Save this spot | Put the widget back |
| Calendar | Open the calendar | Hide or show past blocks | Settings |
| Tasks | Open the task board | Hide or show the tasks | Settings |
| Moon | Light or dark | | Settings |
| Refresh | Refresh | | |
| Dashboard | Open or close the dashboard | | |

Scrolling on Refresh changes how many days show. The calendar and the task board open beside the widget and fill the rest of the screen's width. Press the button again, or Esc, to close them. Click a day to see all of it. Scroll to go week by week.

The widget, the calendar, the task board and the dashboard live on the desktop. When you open one, it comes to the front. When you go to another app, they go behind it, and Show desktop (Win+D) brings you back to them. They have no taskbar button and don't show in Alt+Tab. If you would rather have the dashboard as a normal window, change it in Settings, under **Dashboard**.

The dashboard opens beside the widget. Unlock with the lock, then drag its top to move it and its corner to resize it. It stays where you put it.

Moved the widget? Right click the lock, or choose **Put it back** in Settings or in the tray menu. It returns to its first place, or to the spot you saved, and the dashboard goes back beside it.

**Tray menu:** a check mark shows what is on: Show the widget, Lock the widget, Todoist tasks only, and Start with Windows. Put the .exe in its own folder before you switch on Start with Windows.

## Tasks in Todoist

A task with a circle is in Todoist. A task without one is only in your vault or in Google Tasks, and the app can only read it.

- **Tick the circle** to complete it. **Undo** shows for 10 seconds. A repeating task moves to its next date instead, as in Todoist.
- **Click the task** for **Edit** and **Add subtask**. Edit changes the title, details, date, priority and project.
- **Add task** and the plus signs make a new one. You can type "Buy milk tomorrow #Shopping p1" in the title.
- **Todoist only**, on the task board and in Settings, leaves out the tasks from your vault and Google Tasks in every window.
- If a title opens with its date, such as "Jan 4: Buy it", that date changes along with the real one.

Ticking off a task that is also a note in your vault leaves the note as it is. The app then hides that note and says how many still say open. It has no delete: do that in Todoist.

## Calendar views

**All** shows everything. **No routine** leaves out the blocks of your usual day. **Events** shows only events, and **Tasks** only what's due. A block counts as routine when its description says so, as in "[Holiday routine]", when it has the same title on four days within a week, or when it is sleep.

## Keys

Ctrl+K searches and Enter opens the first match. Alt+1 to Alt+8 open the shortcuts. Esc goes back to the day. F5 refreshes. Hold Shift and drag the widget's top bar to move it while it's locked.

## What's in it

- **Top line:** what's left today, not counting care and sleep. The red count opens the late tasks.
- **Day line:** the whole day to scale. The wave ends at now.
- **Tasks:** pills filter the list. Tasks that are over a month late stay folded under Late.
- **Shortcuts:** click a topic, such as School, to see its notes, newest first.
- **Reading a note:** the notes it links to and the ones that link to it stand beside it.
- **Settings:** four colors, light or dark, a drawn background (night train, lake, city or plain), and where the widget sits.

To remove it: turn off **Start with Windows** and disconnect the accounts in Settings, quit from the tray icon, then delete the .exe and `%APPDATA%\VaultDesk`.

## Connect Google and Todoist (optional)

Everything here happens in the app's Settings and in your own browser. The app never sees a password. What it stores goes into Windows Credential Manager under your Windows account, and into nothing else. Google is asked for reading only. Todoist is asked for reading and changing tasks, not for deleting them.

**Todoist:** press **Sign in with Todoist** and agree on Todoist's page. That's all. If you signed in with version 0.4, press **Allow changes** once. (An API token still works as a second way.)

**Google, all calendars and Google Tasks:** Google only lets an app sign in when the app is registered, and that registration is yours to make, once. It takes about ten clicks and costs nothing.

1. Open [Google Cloud](https://console.cloud.google.com/) with the account your calendars are in, and make a project, or pick one you have.
2. In the search bar, open **Google Calendar API** and press **Enable**. Do the same for **Google Tasks API**.
3. Open **Google Auth platform**, then **Branding**, and press **Get started**. Give it a name, such as Vault Desk, and your email. Choose **External**. The last step asks you to agree to Google's user data policy.
4. Under **Audience**, **Test users**, add your own Google address.
5. Under **Clients**, press **Create client**, choose **Desktop app**, press **Create**, and download the JSON file.
6. In Vault Desk's Settings, press **Choose client file** and pick that file. Then press **Sign in with Google**. Google warns that it hasn't verified the app, which is right, since it's yours. Go on, and tick both boxes: calendars and tasks.
7. Delete the JSON file from Downloads. The app has kept what it needs.

Always make a new client for this. Don't reuse one whose secret has been in a note or a chat.

While that Google app is set to **Testing**, Google ends the sign-in after 7 days, and you press **Sign in again**. **Publish app** under Audience stops that, but people report that Google then wants a public home page and a privacy policy page first.

**Google, one calendar, no registration:** in Google Calendar on the web, open Settings, pick the calendar, choose **Integrate calendar**, and copy **Secret address in iCal format**. Paste it in the app, up to nine calendars. It doesn't end after a week. Anyone who has the address can read that calendar. **Reset** on the same page cancels it.

The app talks to Google's calendar, tasks and sign-in addresses and to Todoist's, only over HTTPS, and only once they are connected.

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
