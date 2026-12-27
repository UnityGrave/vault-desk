# Vault Desk

A small, fast Windows app for an Obsidian vault: an agenda widget that sits on the desktop, with a calendar, a task board and a dashboard that open beside it. Written in Rust.

It never changes a note or a calendar event. Tasks in Todoist can be ticked off, added and edited in it.

![The widget on the right and the dashboard beside it: the day as a line, tasks, shortcuts, notes and a daily log](pictures/dashboard.png)

| | |
|---|---|
| **See the day** | What is on now, what comes next, and what is due |
| **Plan ahead** | A calendar across the screen, with or without your routine |
| **Get things done** | Tick off, add and edit Todoist tasks, with an undo |
| **Read your notes** | Search, shortcuts, and a reader that shows what links where |

Everything in these pictures is made up.

**On this page:** [Run it](#run-it), [the widget](#the-widget), [tasks](#tasks-in-todoist), [calendar](#calendar), [dashboard](#dashboard), [looks](#looks-and-settings), [connecting accounts](#connect-google-and-todoist-optional), [building](#build-it), [credits](#credits)

## Run it

There is no download here yet, so [build it](#build-it) first. If an older Vault Desk is running, quit it from its tray icon. Your settings stay.

1. Put `VaultDesk.exe` in a folder of its own, such as `C:\Apps\VaultDesk`. It needs no installer and no admin rights.
2. Double-click it. Windows doesn't know who made it, because it isn't signed, so it shows "Windows protected your PC". Choose **More info**, then **Run anyway**.
3. The widget opens at the right edge of the screen and the dashboard opens beside it. The app looks for the vault in Obsidian's own list, then in OneDrive. If it asks, paste the folder's path.

If Smart App Control is on in Windows 11, it blocks unsigned apps, and Microsoft gives no way to allow just one. Check it in Windows Security, under App & browser control. Leave it on if it is on: the way around it is a signed copy of the app.

## The widget

The top card shows what is on now and what comes next. Under it are your tasks and the agenda. The arrows fold a part away.

The buttons work like the ones in Agenda Widget:

| Button | Left click | Wheel click | Right click |
|---|---|---|---|
| Lock | Lock or unlock | Save this spot | Put the widget back |
| Calendar | Open the calendar | Hide or show past blocks | Settings |
| Tasks | Open the task board | Hide or show the tasks | Settings |
| Moon | Light or dark | | Settings |
| Refresh | Refresh | | |
| Dashboard | Open or close the dashboard | | |

<img src="pictures/widget.png" width="300" align="right" alt="The widget: what is on now, the to-do list, and the agenda for today and tomorrow">

Scrolling on Refresh changes how many days show. The calendar and the task board open beside the widget and fill the rest of the screen's width. Press the button again, or Esc, to close them. Click a day to see all of it. Scroll to go week by week.

The widget, the calendar, the task board and the dashboard live on the desktop. When you open one, it comes to the front. When you go to another app, they go behind it, and Show desktop (Win+D) brings you back to them. They have no taskbar button and don't show in Alt+Tab. If you would rather have the dashboard as a normal window, change it in Settings, under **Dashboard**.

The dashboard opens beside the widget. Unlock with the lock, then drag its top to move it and its corner to resize it. It stays where you put it.

Moved the widget? Right click the lock, or choose **Put it back** in Settings or in the tray menu. It returns to its first place, or to the spot you saved, and the dashboard goes back beside it.

**Tray menu:** a check mark shows what is on: Show the widget, Lock the widget, Todoist tasks only, and Start with Windows. Put the .exe in its own folder before you switch on Start with Windows.

<br clear="right">

## Tasks in Todoist

![The task board, one column for each Todoist project, with one task open](pictures/tasks.png)

A task with a circle is in Todoist. A task without one is only in your vault or in Google Tasks, and the app can only read it.

- **Tick the circle** to complete it. **Undo** shows for 10 seconds. A repeating task moves to its next date instead, as in Todoist.

  <img src="pictures/undo.png" width="460" alt="A message that says the task is completed, with an Undo button">

- **Click the task** for **Edit** and **Add subtask**. Edit changes the title, details, date, priority and project.
  <img src="pictures/edit.png" width="330" alt="The edit form: title, details, date, priority and project">

- **Add task** and the plus signs make a new one. You can type "Buy milk tomorrow #Shopping p1" in the title.
- **Todoist only**, on the task board and in Settings, leaves out the tasks from your vault and Google Tasks in every window.
- If a title opens with its date, such as "Jan 4: Buy it", that date changes along with the real one.

Ticking off a task that is also a note in your vault leaves the note as it is. The app then hides that note and says how many still say open. It has no delete: do that in Todoist.

## Calendar

![Three weeks of the calendar with the routine blocks left out](pictures/calendar.png)

**All** shows everything. **No routine** leaves out the blocks of your usual day. **Events** shows only events, and **Tasks** only what's due. A block counts as routine when its description says so, as in "[Holiday routine]", when it has the same title on four days within a week, or when it is sleep.

**National holidays** of the Philippines show as all-day events in every window, with no account needed. Click a day to see whether it's a regular holiday, a special non-working day or a special working day. The dates come from Proclamations 1006 (2026) and 1427 (2027). Eid'l Fitr and Eid'l Adha 2027 aren't proclaimed yet, so they stand on their expected dates and say so. From 2028 on, only the holidays fixed by law show until that year's list is in the app. If Google's "Holidays in Philippines" calendar is connected too, each holiday still shows once. The switch is in Settings.

## Dashboard

![A note open in the dashboard, with the notes it links to and the ones that link to it](pictures/note.png)

- **Top line:** what's left today, not counting care and sleep. The red count opens the late tasks.
- **Day line:** the whole day to scale. The wave ends at now.
- **Tasks:** pills filter the list. Tasks that are over a month late stay folded under Late.
- **Shortcuts:** each topic shows its plan or index and its newest notes. Click the topic to see all of them. In a note, **Keep in shortcuts** pins it there. The topics are the folders `academic`, `career`, `japanese` and `wiki`.
- **Reading a note:** the notes it links to and the ones that link to it stand beside it.

## Keys

Ctrl+K searches and Enter opens the first match. Alt+1 to Alt+9 open the shortcuts. Esc goes back to the day. F5 refreshes. Hold Shift and drag the widget's top bar to move it while it's locked.

## Looks and settings

Four colors, light or dark, and a drawn background: night train, lake, city or plain.

![Four looks: teal and light over a lake, red over a city at night, amber and light over a lake, purple and plain](pictures/looks.png)

![The settings page](pictures/settings.png)

To remove the app: turn off **Start with Windows** and disconnect the accounts in Settings, quit from the tray icon, then delete the .exe and `%APPDATA%\VaultDesk`.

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

## Credits

Idea, design direction and testing by [UnityGrave](https://github.com/UnityGrave). The code was written with Claude.

**What it learned from**

- [Agenda Widget](https://afaustov.app/agenda-widget/) by afaustov: the model for the widget, its buttons, and the calendar and task board that open beside it. Vault Desk was written from scratch. It uses none of Agenda Widget's code and isn't connected to it. If you want the finished product, get that one.
- [Hearth](https://github.com/ondreu/Hearth) by ondreu (MIT): the look, with its rounded cards, soft colors and drawn scenery. The scenes here are our own drawings, made in the spirit of its harbour town.
- [Material 3](https://m3.material.io/) by Google: color roles and shapes.
- [Still Today](https://github.com/OyangDer/still-today), [Calm Calendar](https://github.com/Guck111/calm-calendar) and [Pickets](https://github.com/chrisdfennell/Pickets): their public notes on how windows behave after Show desktop. No code was copied.

**What it works with**

- [Obsidian](https://obsidian.md/), and task notes in the format of [TaskNotes](https://github.com/callumalpass/tasknotes) by callumalpass
- [Todoist](https://www.todoist.com/) and Google Calendar and Tasks

Vault Desk isn't made or endorsed by any of them. Their names belong to their owners.

**What it is built with**

- [Slint](https://slint.dev/) for the windows (GPL-3.0)
- [Lucide](https://lucide.dev/) icons (ISC)
- [Google Sans Flex](https://github.com/googlefonts/googlesans-flex) font (OFL 1.1)
- Rust libraries: [chrono](https://crates.io/crates/chrono), [chrono-tz](https://crates.io/crates/chrono-tz), [rrule](https://crates.io/crates/rrule), [serde](https://crates.io/crates/serde), [ureq](https://crates.io/crates/ureq), [ring](https://crates.io/crates/ring), [windows-sys](https://crates.io/crates/windows-sys) and [winresource](https://crates.io/crates/winresource)

## Licence

GPL-3.0, because it uses Slint under that licence. The full text is in `LICENSE`. The licences of the icons and the font are in `ui/icons/` and `ui/fonts/`.
