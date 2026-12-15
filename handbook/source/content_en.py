"""The FluxOS user manual in English (British). The blocks are in the same order in every language (see make_handbook.py)."""

M = lambda s: f"<font face='Mono'>{s}</font>"  # noqa: E731

META = {
    "lang": "en-GB",
    "file": "FluxOS-manual-en.pdf",
    "title": "FluxOS user manual",
    "subtitle": "User manual",
    "tagline": "A pocket operating system that runs from a folder in your browser",
    "status": "Status: 15 December 2026 · office apps, PDF export, four languages, downloads, backup, search, encrypted vault, to-do list, zip archives, music, e-books, passwords, news",
    "footer": "FluxOS — user manual",
    "contents": "Contents",
    "figure": "Figure {n}: {text}",
}

DOC = [
    ("cover",),
    ("toc",),

    # --- 1. Introduction
    ("h1", "1. What is FluxOS?"),
    ("p", "FluxOS is a small, portable working environment: a folder that you can keep on a USB stick, an external drive or "
          "the disk of any computer, and start in your browser. It has its own desktop, windows and apps: a file manager, a "
          "notepad, a calendar, a photo editor, a calculator, a spreadsheet, a word processor, a search tool, a to-do list, an archive manager, a music player, an e-book reader, a password manager and a news reader. There is nothing to install, "
          "and your work stays in the folder: take the USB stick to another computer and carry on where you left off."),
    ("p", "The apps are isolated from one another: they can only reach what you have given them permission for, and files "
          "only leave FluxOS for your computer when you ask (download, print)."),
    ("h2", "What do you need?"),
    ("bullets", [
        "<b>Chrome, Edge, Chromium</b> or another Chromium-based browser on a desktop or laptop computer. These browsers can "
        "open a folder for writing. In Brave this has to be switched on with an experimental setting; in Firefox and Safari "
        "FluxOS runs read-only, which means that changes are not saved.",
        f"The <b>FluxOS folder</b> itself, with the {M('index.html')} file in it.",
        "No internet connection: FluxOS runs entirely from the folder.",
    ]),
    ("h2", "What is in the folder?"),
    ("p", "You do not usually need to know how the folder is organised, but it helps to know where your documents are:"),
    ("keys", [
        ("files/", "Your <b>documents</b>. In the Files app they appear as “Documents”. This is where you find, for example, "
                   "the <i>Jegyzetek</i> (notes) and <i>Képek</i> (pictures) folders, and <i>.lomtar</i> (the bin). These "
                   "folder names are the same in every language."),
        ("data/", "The apps’ own data: the calendar’s events, the calculator’s history and so on."),
        ("apps/", "The apps. To install a new app, copy its folder here."),
        ("system/", "System files: fonts, your settings (language, interface size) and the permissions you have given."),
        ('vault/', 'The encrypted <b>vault</b> (if you have made one): its files and their names are encrypted and cannot be read without the password.'),
        ("index.html", "This is what starts FluxOS."),
    ]),
    ("note", "To make a backup, simply copy the whole FluxOS folder, or use the <b>Backup</b> page of the Settings app (see "
             "chapter 6)."),
    ("pb",),

    # --- 2. Getting started
    ("h1", "2. Getting started"),
    ("p", f"1. Open the {M('index.html')} file in the FluxOS folder in Chrome, Edge or Chromium (for example, drag it onto the "
          "browser window, or double-click it if that is your default browser)."),
    ("p", f"2. Click <b>Open folder</b> and choose the FluxOS folder (the one that contains {M('index.html')})."),
    ("p", "3. The browser asks whether FluxOS may edit the files in the folder. Allow it: otherwise your work is not saved."),
    ("shot", "host:start.png", "The start screen", {"width": 10}),
    ("p", "The browser remembers the folder: the next time, a <b>Continue: &lt;folder name&gt;</b> button appears, so you do "
          "not have to look for it again. On another computer or in another browser you have to choose it again the first time."),
    ("note", "With <b>Open read-only</b> you can look into the folder without changing anything. The taskbar then shows "
             "“Read-only” to remind you that changes are not written to disk."),
    ("note", "<b>On Linux:</b> on Ubuntu, Chromium is usually installed as a snap package, which cannot see USB sticks by "
             "default. If your USB stick does not appear in the folder picker, run this command in a terminal: "
             f"{M('sudo snap connect chromium:removable-media')}"),
    ("pb",),

    # --- 3. Desktop
    ("h1", "3. The desktop and windows"),
    ("shot", "host:desktop.png", "The desktop with the apps, and the taskbar at the bottom"),
    ("p", "The desktop shows the icons of the apps, in groups: Office, Organising, Files, Reading and media, System. <b>Double-click</b> an app to start it. Each app runs in its own window:"),
    ("bullets", [
        "Move a window by its <b>title bar</b>, and resize it by its <b>bottom right corner</b>.",
        "The <b>–</b> button in the title bar hides the window (the app stays on the taskbar); <b>×</b> closes it.",
        "The <b>taskbar</b> has a button for every running app: click it to bring the window to the front, or to show it again "
        "if it was hidden. The FluxOS button on the far left shows the desktop.",
        "On the right of the taskbar you can see the <b>save status</b> (for example “Saved”) and the <b>clock</b>.",
        "<b>Notifications</b> from the apps (for example a calendar reminder) appear in the bottom right corner; click one to "
        "bring up the app’s window.",
    ]),
    ("h2", "If an app stops responding"),
    ("p", "If an app freezes, FluxOS notices and asks in its window what to do: <b>Wait</b> or <b>Close</b>. The other apps "
          "carry on undisturbed, because each one runs separately."),
    ("h2", "Permissions"),
    ("p", "The first time an app wants to access your documents or your computer, FluxOS asks for your permission:"),
    ("shot", "host:permission.png", "A permission request when an app is first started", {"width": 11}),
    ("keys", [
        ("Allow", "The app gets the permission, and FluxOS remembers it (it will not ask again)."),
        ("Just this time", "The app gets it for this session only."),
        ("No", "The app does not get it. It still starts, but cannot do what the permission would be needed for."),
    ]),
    ("p", "The kinds of permission are: <i>reading</i> documents, <i>reading and changing</i> them, <i>managing</i> them "
          "(including the bin), <i>changing the settings</i> and <i>backup</i> (both asked for by the Settings app), and "
          "<i>passing files to the computer</i> (downloading, and opening and printing in the browser). An app that uses the "
          "internet (News) does not ask when it starts but for each website, before the first download from it."),
    ("h2", "Opening and saving, “Open with”"),
    ("p", "The apps use FluxOS’s own open and save dialogs, which show the Documents folder. Double-click a file in the Files "
          "app to open it in the app that belongs to it; if more than one app can open it, FluxOS asks which one to use and, "
          "if you like, remembers your choice."),
    ("cpb", 12),

    # --- 4. Apps
    ("h1", "4. The apps"),
    ("p", "All the apps are laid out in a similar way: the toolbar at the top, the work area in the middle, and a status bar at "
          "the bottom that tells you what has happened (for example “Saved: …”). Hold the mouse pointer over a button to see a "
          "short explanation. On a Mac, use the <b>Cmd</b> key wherever this manual says <b>Ctrl</b>."),

    ("app", "Files", "Browse and organise your documents: folders, copying, moving, the bin, previews."),
    ("shot", "app:files-preview.png", "Files: list view, with a preview of the selected text file on the right"),
    ("bullets", [
        "On the left are the <b>Places</b>: Documents and Bin. The folder’s path is shown at the top; <b>◀</b> goes back and "
        "<b>↑</b> goes up one level.",
        "<b>List</b> or <b>Icons</b> view. In the list view, click a column heading to sort (name, size, date modified).",
        "Click to select an item, Ctrl+click to select several. Right-click for a context menu.",
        "<b>New folder</b>, <b>Rename</b>, <b>Copy</b> / <b>Cut</b> / <b>Paste</b>, <b>Move to bin</b>.",
        "Deleted items go to the <b>Bin</b>; from there, <b>Restore</b> brings them back and <b>Empty bin…</b> deletes them "
        "permanently.",
        "<b>Dragging files in from the computer:</b> drag files and folders from your computer’s file manager into the window; "
        "they are copied into the open folder. If an item with the same name already exists, the copy gets “(2)” added to "
        "its name.",
        "<b>Preview:</b> for text and pictures, you see the content on the right straight away.",
        "<b>Download:</b> the browser saves the selected file to the computer as a download (usually into the Downloads "
        "folder). A folder or several items arrive as a single zip file.",
        "<b>Open in browser:</b> a PDF, picture or text file opens in a new browser tab, where you can also print it.",
        '<b>Compress to zip</b> (right-click): packs the selected files and folders into a new zip file in the same folder. Double-click a zip file to open it in Archives.',
        '<b>Search:</b> type words into the search box at the top right and press Enter to open the Search app (see below).',
    ]),
    ("h3", "The computer’s Downloads folder"),
    ("p", "Among the Places, under “On the computer”, you will find <b>Downloads</b>: the computer’s own Downloads folder, "
          "where the browser puts the files you download from the internet. The first time, connect it with <b>Attach…</b>: "
          "FluxOS explains what comes next, and then you choose the Downloads folder in the browser’s folder picker."),
    ("shot", "app:files-downloads.png", "The attached Downloads folder: opening, previewing, copying into Documents"),
    ("bullets", [
        "The folder is <b>read-only</b>: you can open and view its files, and copy them with <b>Copy</b> (Ctrl+C) and then "
        "paste (Ctrl+V) in one of the folders in Documents. You cannot delete, rename or save anything in it.",
        "It also appears as a second place in the other apps’ open dialogs, so you can, for example, open a downloaded .docx "
        "file directly in Document.",
        "<b>Detach</b> makes FluxOS forget the folder; nothing in the folder changes.",
        "The browser remembers the folder separately on each computer: on another computer you have to attach it again, and "
        "sometimes the browser asks for permission again even on the same computer.",
    ]),
    ("keys", [
        ("Enter / double-click", "Open (go into a folder, or open a file in the app that belongs to it)"),
        ("Backspace", "Up one level"),
        ("Delete", "Move to bin"),
        ("Ctrl+C / Ctrl+X / Ctrl+V", "Copy / cut / paste"),
        ("Ctrl+A", "Select all"),
    ]),

    ("h3", 'The vault'),
    ("p", 'In the <b>Vault</b> place you can keep confidential files encrypted: both their contents and their names. If the USB stick is lost, the vault cannot be read without the password. Create it first with <b>Create vault…</b>: FluxOS asks for the password twice (at least 10 characters; a sentence you can remember is best), then shows a <b>recovery code</b>. Write it down or print it, and keep it somewhere other than the USB stick.'),
    ("shot", "app:files-vault.png", 'The open vault in Files'),
    ("bullets", [
        '<b>Open…</b>: you type the password into FluxOS’s own window; apps never see it. With <b>Forgot password…</b> you open the vault with the recovery code and set a new password.',
        'In the open vault you work as in Documents: folders, renaming, copying in and out, dragging files in from the computer. Whatever you copy from the vault into Documents is no longer encrypted there.',
        '<b>Delete…</b> in the vault is for good (after you confirm): the vault has no bin, because a copy there would not be encrypted.',
        'Other apps can only reach the vault file you open from Files or pick in the <b>Vault</b> place of the open or save dialog. If an app wants a file in the locked vault, FluxOS asks for the password.',
        'The vault locks with <b>Lock</b>, with the padlock on the taskbar, when you close the FluxOS tab, and by itself after a while without use (5, 10 or 30 minutes, on the <b>Vault</b> page of Settings).',
        'Search does not look into the vault.',
    ]),
    ("note", 'The vault protects its contents from anyone who finds or copies the USB stick. It does not protect against malicious software running on the computer while the vault is open, so on someone else’s computer keep it open only as long as you need. If you lose both the password and the recovery code, the vault’s contents are lost for good.'),

    ("app", 'Search', 'Search all your documents, in their names and in their text. It can also be started from the search box in Files.'),
    ("shot", "app:search.png", 'Search: results with the matching text highlighted; name matches first'),
    ("bullets", [
        'Type the words you are looking for; the results update as you type. With several words, each must appear in the file’s name or text.',
        'Upper and lower case and accents do not count by default: “konyv” also finds “Könyvtári”. Turn on <b>Exact match</b> to make both count.',
        'It finds text in .txt, .md, .csv, .docx, .odt, .xlsx and .ods files, and other files (for example pictures and PDFs) by name.',
        'Click a result to open the file in the app that belongs to it.',
        'The first time, Search goes through all your documents and builds an index; after that it only reads files that have changed. It does not search the bin, and searches the computer’s Downloads folder only if you turn on <b>Also in the Downloads folder</b>.',
        'Search asks for permission to read your documents.',
    ]),

    ("app", "Notes", "A simple text editor for .txt and .md files, with tabs. Notes are kept in the Documents/Jegyzetek folder."),
    ("shot", "app:editor-find.png", "Notes: the list of notes on the left, the tabs and the find bar at the top"),
    ("bullets", [
        "The contents of the Jegyzetek folder are listed on the left; click a note to open it in a new tab. A dot (•) on a "
        "tab means it has unsaved changes.",
        "<b>Find</b> and <b>Replace</b> (with <b>Match case</b> if you need it), and <b>Word wrap</b> on or off.",
        "Each tab has its own undo history; when you switch tabs, the previous one is saved.",
        "Old text files in the Windows-1250 encoding (used for Central European languages) are read correctly too; they are "
        "saved as UTF-8.",
    ]),
    ("keys", [
        ("Ctrl+N", "New note"),
        ("Ctrl+O / Ctrl+S", "Open / save"),
        ("Ctrl+F", "Find"),
        ("Alt+PageUp / Alt+PageDown", "Previous / next tab"),
        ("Alt+W", "Close tab"),
    ]),

    ("app", "Calendar", "Month, week and day views, repeating events, reminders, Hungarian public holidays, .ics import and export."),
    ("shot", "app:calendar.png", "Calendar in month view; the selected day’s events on the right"),
    ("bullets", [
        "<b>Month</b> / <b>Week</b> / <b>Day</b> view; <b>◀ ▶</b> move back and forward, and <b>Today</b> jumps back to today.",
        "<b>Quick entry:</b> type something like “8:30 Dentist” in the box on the right and press Enter; the event is added "
        "to the selected day.",
        "<b>Details…</b>: title, date, time or all day, <b>Repeat</b> (daily, weekly, monthly, yearly, “every 2nd week”, with "
        "an end date) and <b>Reminder</b>.",
        "For a repeating event, you can delete just that occurrence or the whole series.",
        "Hungarian public holidays and other notable days appear automatically, whatever the interface language.",
        "<b>Import…</b> / <b>Export…</b>: .ics files, which Google Calendar, Outlook and phone calendars understand too.",
        "Reminders appear as notifications on the FluxOS desktop even when Calendar is not open; click one to open Calendar. If the FluxOS tab was closed, you see the missed ones together the next time you start FluxOS (up to one day back).",
    ]),
    ("shot", "app:calendar-edit.png", "Editing an event in week view: repeat and reminder", {"max_h": 9}),
    ("keys", [
        ("PageUp / PageDown", "Previous / next month, week or day"),
        ("Alt+arrow keys", "Move the selected day"),
    ]),

    ('app', 'To-do', 'A to-do list with due dates and reminders, organised into lists of your own.'),
    ('shot', 'app:todo.png', 'To-do: the views and lists on the left, the tasks in the middle, the selected task’s details on the right'),
    ("bullets", [
        'Type a task in the box at the top and press Enter. In the <b>Today</b> view it is due today, in <b>Upcoming</b> tomorrow; typed in a list, it goes into that list.',
        '<b>Today</b> shows the tasks due today or earlier (an overdue date is red), <b>Upcoming</b> those due in the next seven days, and <b>Done</b> the finished ones. Click the box to mark a task as done; click it again to undo.',
        'Click a task to set its note, list, due date (the day and, if you like, the time) and reminder on the right. <b>Important</b> tasks get an exclamation mark and come first among those due at the same time.',
        'Like Calendar’s, the reminders appear even when To-do is not open; click one to open the app.',
        'Create a list with <b>+ New list…</b>. Right-click a list to rename it, delete it, or save it as an .md or .txt file with <b>Save to Documents…</b>.',
    ]),

    ('app', 'Archives', 'Browse and extract the contents of zip files.'),
    ('shot', 'app:archive.png', 'Archives: a folder inside a zip file, with two items selected'),
    ("bullets", [
        'Double-click a zip file in Files to open it, or choose one in the app with <b>Open…</b>. Double-click a folder to go into it; click the folder names at the top to go back.',
        '<b>Extract all:</b> everything goes into a new folder next to the zip file, named after it. <b>Extract selected:</b> only the selected files and folders (Ctrl+click to select several); if you select a single folder, the new folder takes its name.',
        'Extracting never overwrites anything: if a folder of that name already exists, the new one gets “(2)”, “(3)” and so on. The contents of a zip file in the Downloads folder or in the vault go into Documents; before extracting from the vault the app asks, because the files come out unencrypted.',
        'FluxOS leaves out items that would point outside the target folder, as well as symbolic links, and never unpacks an item to more than the size the zip file states (a safeguard against “zip bombs”). At most 2 GB can be extracted at once. <b>Left out</b> lists the items that were skipped.',
        'Only the zip format is supported: password-protected zip files, those over 4 GB (ZIP64), and RAR and 7z archives cannot be opened.',
    ]),

    ('app', 'Music', 'Listen to music from the Documents/Zene folder, with a play queue.'),
    ('shot', 'app:music.png', 'Music: the library on the left, the cover and the queue on the right, the controls at the bottom'),
    ("bullets", [
        'The library is every sound file in the <b>Documents/Zene</b> folder, subfolders included (mp3, m4a, ogg, opus, flac, wav). The app creates the folder the first time it starts: copy your music into it. Title, artist, album and cover come from the tags in the files; without tags, the file name becomes the title.',
        'Double-click a track: the library (filtered by the search) goes into the queue from there on, and starts playing. Right-click and <b>Add to queue</b> puts a track at the end of the queue. A sound file opened with a double-click in Files also joins the queue, even if it is not in the Zene folder.',
        'At the bottom: previous track, play/pause, next track, the slider to move within the track; <b>Shuffle</b>, <b>Repeat</b> (off / all / one) and the volume. The space bar also starts and stops playback.',
        'The music keeps playing when you minimise the window or switch to another browser tab; the keyboard’s media keys and the system’s media panel control it too. Closing the window stops playback. The queue, the track, the position and the volume are remembered: next time it carries on, paused, where you left off.',
        'Tags in M4A and WAV files are not read; their file name is the title. Music from the vault stops when the vault locks.',
    ]),

    ('app', 'Books', 'Read EPUB books, with a bookshelf.'),
    ('shot', 'app:books-shelf.png', 'The bookshelf: the book read last comes first, with how much of it has been read', {'max_h': 7.5}),
    ('shot', 'app:books.png', 'Reading on sepia paper, with the table of contents on the left'),
    ("bullets", [
        'The bookshelf holds the EPUB books in the <b>Documents/Könyvek</b> folder (subfolders included), with their covers. The app creates the folder the first time it starts. Open a book kept elsewhere with <b>Open…</b> or with a double-click in Files; it goes on the shelf too.',
        'Turn forward with the right arrow, Page Down or the space bar, and back with the left arrow or Page Up. With the mouse, click the right two thirds of the page to go forward and the left third to go back, or scroll. At the end of a chapter the next one follows. At the bottom you see the chapter’s title, the page number and how much of the book you have read.',
        '<b>Contents</b>: the book’s table of contents; click a title to go there. <b>+ Bookmark</b> marks the page you are reading, and the <b>Bookmarks</b> list takes you back to it.',
        '<b>Appearance</b>: text size, serif or sans-serif type, line spacing, and light, sepia or dark paper. The settings apply to every book, and when you change them you stay at the same place in the text.',
        'Click a link to a footnote and the note appears in a small window; a link to another part of the book takes you there. Internet addresses are not opened.',
        'Where you stopped is remembered for each book: open it from the shelf and carry on where you left off.',
        'Copy-protected (DRM) books cannot be opened. The book’s own typefaces and formatting (CSS) are not used: the text is shown in a simplified way, in the type you chose. Of the pictures, JPEG and PNG are shown; the others are replaced by their description.',
    ]),

    ('app', 'Passwords', 'Keep your passwords in the encrypted vault, with a password generator.'),
    ('shot', 'app:passwords.png', 'Passwords: folders on the left, entries in the middle, the selected entry’s details on the right'),
    ('shot', 'app:passwords-edit.png', 'While editing: the password generator', {'max_h': 8.5}),
    ("bullets", [
        'The passwords are kept in the <b>vault</b>: no other app sees them, not even Files. For this, Passwords asks for permission the first time it starts. If there is no vault yet, create one in Files (see The vault above); if it is locked, Passwords offers to open it.',
        'When the vault locks (with <b>Lock</b>, the padlock on the taskbar, or by itself after the set time), the passwords disappear from the screen and from memory.',
        '<b>Copy</b>: the password goes onto the clipboard, and FluxOS clears it from there after 30 seconds. Double-clicking an entry also copies its password. The username and the web address are not cleared.',
        '<b>+ New entry</b> and <b>Edit</b>: name, username, password, web address, folder and note. <b>Generate password…</b> makes a random password of the length and kinds of characters you choose; the coloured bar shows the password’s estimated strength.',
        '<b>Import…</b>: a CSV file exported from Chrome, Edge, Firefox, Bitwarden or KeePass; entries already there are not added again. <b>Export…</b>: every password into a CSV file, after a warning. Both CSV files are unencrypted, so delete them after use.',
        'The browser does not let FluxOS fill in websites’ login fields: copy the password across instead.',
    ]),

    ('app', 'News', 'News from RSS and Atom feeds, arranged in folders.'),
    ('shot', 'app:news.png', 'News: the sources and folders on the left, the articles in the middle, the open article on the right'),
    ("bullets", [
        'When you first open it, four Hungarian news sources are listed: Telex, Válasz Online, 24.hu and Hang.hu. You can delete any of them and add new ones with <b>Add…</b>. The website’s address is enough (for example telex.hu): the app finds its feed.',
        'News reaches the internet only through FluxOS. Before the first download from a website, FluxOS asks whether you allow it (<b>Allow</b>, <b>Just this time</b>, <b>No</b>). You can withdraw these permissions on the <b>Internet</b> page of Settings. The websites receive only the request needed for the download, without cookies.',
        'Many news sites do not let a page running from a folder read them directly. The source then has an orange dot beside it, and a warning appears at the top. A <b>proxy</b> helps here: a server of your own that downloads the page asked for and passes it on. Enter its address on the Internet page of Settings; only use one you trust, as it sees every address downloaded.',
        'The news is refreshed when you open the app, then every half hour, and at any time with <b>Refresh</b>. The numbers on the left are the unread articles. <b>Unread only</b> hides those already read; <b>Mark all read</b> marks the articles in the list as read.',
        'Click an article to see its text on the right, if the source provides it. <b>Original article</b> opens it on the website in a new browser tab; links in the text open the same way. <b>Star</b> puts the article on the Starred list (so does the star at the right edge of the article in the list).',
        'Pictures are off by default. Turn them on per source with <b>Pictures for this source</b>; the pictures are then downloaded too, so the website can see that you opened the article. PNG, JPEG, WebP and GIF pictures are shown.',
        'Right-click a source to refresh it, turn its pictures on or off, rename it, put it in a folder or delete it. The <b>OPML</b> menu brings in the list of sources from another news reader, or saves it; an .opml file can also be opened with News from Files.',
        'Articles are kept for 30 days, at most 500 per source; starred ones until you delete the source.',
    ]),
    ('shot', 'app:settings-internet.png', 'Settings › Internet: the websites allowed for News, and the proxy', {'width': 10.5}),

    ("app", "Photo", "View pictures and make simple edits (PNG, JPEG). Pictures are kept in the Documents/Képek folder."),
    ("shot", "app:photo-edited.png", "Photo: cropping; adjustments and size on the right"),
    ("bullets", [
        "Tools: <b>Greyscale</b>, <b>Negative</b>, <b>Rotate</b>, <b>Flip</b>, <b>Crop</b> (drag a rectangle on the picture).",
        "<b>Adjustments:</b> brightness and contrast with sliders and a live preview; <b>Apply</b> or <b>Cancel</b>.",
        "<b>Size:</b> resize in pixels, keeping the proportions.",
        "<b>Save</b> never overwrites the original: the edited picture is saved next to it with a name ending in "
        "<i>-szerk.png</i> (“szerk” is short for “edited” in Hungarian). <b>Save as…</b> writes PNG or JPEG.",
        "Photos taken with a phone are turned the right way up according to their EXIF data.",
    ]),
    ("keys", [
        ("Ctrl+O / Ctrl+S", "Open / save"),
        ("Ctrl+Z", "Undo"),
    ]),

    ("app", "Calculator", "Works out expressions, with a scientific mode and a history."),
    ("pair", ["app:calc-basic.png", "app:calc-sci.png"], "Calculator in basic and scientific mode"),
    ("bullets", [
        f"Type an expression (for example {M('2×cos(60)')}) or use the buttons, and press Enter.",
        f"You see the result while you type. {M('ans')} stands for the previous result.",
        "<b>Scientific</b> mode: trigonometric functions (DEG or RAD), logarithms, roots, powers, π, e, factorials.",
        "The history is kept; click an earlier result to put it back into the input box. <b>Copy</b> puts the result on the "
        "clipboard.",
        "The decimal separator follows the interface language (a point in English), but the Calculator always accepts both a "
        "point and a comma.",
    ]),

    ("app", "Spreadsheet", "A spreadsheet with formulas. Opens .xlsx, .ods and .csv files; saves as .xlsx and .csv."),
    ("shot", "app:sheet.png", "Spreadsheet: formula bar, formatting, and the sheets and the sum of the selection at the bottom"),
    ("bullets", [
        f"<b>Formulas</b> start with an equals sign: {M('=SUM(B2:B4)')}, "
        f"{M('=IF(B2&gt;10000,&quot;expensive&quot;,&quot;cheap&quot;)')}. In English the function names and the comma as "
        "separator are the same as in Excel. About 40 functions are available: SUM, AVERAGE, MIN, MAX, COUNT, COUNTIF, SUMIF, "
        "IF, AND, OR, IFERROR, VLOOKUP, ROUND, LEFT, RIGHT, MID, CONCATENATE, TODAY, NOW, DATE and more.",
        f"A reference to another sheet: {M('=Expenses!B5')}. A circular reference shows #CIRC! in the cell.",
        "<b>Formatting:</b> bold, italic, alignment, fill colour, number formats (number, thousands separator, percentage, "
        "currency in forints, date).",
        "<b>Sort</b> in ascending or descending order. <b>Freeze</b>: the rows above and the columns to the left of the "
        "selected cell stay in place when you scroll.",
        "<b>AutoFill:</b> drag the bottom right corner of the selection to continue a series of numbers, dates or texts such "
        "as “Item 1, Item 2…”.",
        "Sheets: the tabs at the bottom; <b>+</b> adds a new sheet, and right-click to rename or delete one.",
        "The <b>sum, average and count</b> of the selected cells are shown in the status bar.",
        "Phone numbers (+36 30 …) and codes with leading zeros (0042) are kept as text, not turned into numbers.",
        "If the opened file contains something the Spreadsheet does not handle (for example a chart or a macro), a bar warns "
        "you, and the file is saved under a new name so that the original is not damaged.",
    ]),
    ("keys", [
        ("Enter / Tab", "Move down / right (with Shift: back)"),
        ("F2", "Edit the cell"),
        ("Delete", "Clear the selected cells"),
        ("Ctrl+B / Ctrl+I", "Bold / italic"),
        ("Ctrl+D / Ctrl+R", "Fill down / right"),
        ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
        ("Ctrl+Home", "Go to cell A1"),
        ("Ctrl+O / Ctrl+S", "Open / save"),
    ]),

    ("app", "Document", "A word processor with real pages. Opens .docx and .odt files, saves as .docx and makes PDFs."),
    ("shot", "app:writer.png", "Document: styles, a picture, lists, a justified paragraph"),
    ("bullets", [
        "<b>Styles:</b> Normal, Title, Heading 1–3, Bulleted list, Numbered list (Tab indents a list item).",
        "<b>Character formatting:</b> bold, italic, underline, strikethrough, font size, colour; <b>alignment:</b> left, "
        "centre, right, justified.",
        "Insert a <b>table</b> with the number of rows and columns you choose; insert and delete rows and columns.",
        "<b>Image…</b>: insert a PNG or JPEG picture at the cursor.",
        "Real A4 <b>pages</b>; a manual page break is Ctrl+Enter. The status bar shows the page number and the number of words "
        "and characters.",
        "<b>Find</b> and <b>Replace</b> (Ctrl+F, Ctrl+H).",
        "The letters of the Liberation fonts have the same widths as those of Arial, Times New Roman and Courier New, so "
        "documents from Word break their lines in the same places.",
    ]),
    ("keys", [
        ("Ctrl+B / I / U", "Bold / italic / underline"),
        ("Ctrl+L / E / R / J", "Align left / centre / right / justify"),
        ("Ctrl+Alt+1…3, Ctrl+Alt+0", "Heading 1–3, Normal"),
        ("Ctrl+Shift+L", "Bulleted list"),
        ("Shift+Enter", "Line break without a new paragraph"),
        ("Ctrl+Enter", "Page break"),
        ("Ctrl+F / Ctrl+H", "Find / replace"),
        ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
    ]),

    ("app", "Settings", "The FluxOS language, the interface size, notifications, the vault, the internet, backup, and information about FluxOS."),
    ("shot", "app:settings.png", "Settings: the interface language", {"width": 10.5}),
    ("bullets", [
        "<b>Language:</b> Hungarian, English (British), German or French. The change applies at once, even in apps that are "
        "already open.",
        "<b>Interface size:</b> 90–150%, for high- or low-resolution screens.",
        "<b>Notifications:</b> you can have reminders also appear in the computer’s notification area when another browser tab is open (the first time, the browser asks for permission).",
        '<b>Vault:</b> how long the vault may stay unused before it locks itself (5, 10 or 30 minutes).',
        '<b>Internet:</b> which apps may download from which websites (each can be withdrawn), and the address of a proxy of your own (see News).',
        "<b>Backup:</b> back up the whole FluxOS folder to a zip file on the computer, and restore from it (see chapter 6).",
        "<b>About:</b> the version and the licences of the fonts included.",
        "Changing the language does not change the content of your documents or the file formats.",
    ]),
    ("pb",),

    # --- 5. Languages
    ("h1", "5. Languages"),
    ("p", "The language changes not only the labels but also how numbers and dates are shown and typed:"),
    ("keys", [
        ("Hungarian", "2026. december 11. · 2026. 12. 11. · 1 234,5 · =SZUM(A1:A3;2)"),
        ("English (British)", "11 December 2026 · 11/12/2026 · 1,234.5 · =SUM(A1:A3,2)"),
        ("German", "11. Dezember 2026 · 11.12.2026 · 1.234,5 · =SUMME(A1:A3;2)"),
        ("French", "11 décembre 2026 · 11/12/2026 · 1 234,5 · =SOMME(A1:A3;2)"),
    ], (3.6, 13)),
    ("p", "In every language the Spreadsheet uses the function names of Excel in that language, and the English names work "
          "in every language. The file always contains the standard English form, so a workbook made in Hungarian calculates "
          "correctly in German or in another program. You can type a date as YYYY-MM-DD (2026-12-11) in any language."),
    ("note", "In Hungarian, sorting follows the Hungarian alphabet (cs, gy, sz and so on are separate letters, and ö comes "
             "after o); in the other languages, accented letters are sorted together with their base letters. The week starts "
             "on Monday everywhere. The calendar’s Hungarian holidays and the Spreadsheet’s “Ft” currency are the same in "
             "every language."),
    ("cpb", 10),

    # --- 6. PDF, printing, downloading, backup
    ("h1", "6. PDF, printing, downloading, backup"),
    ("h2", "PDFs from Document and Spreadsheet"),
    ("p", "Both apps have a <b>PDF ▾</b> menu on their toolbar:"),
    ("bullets", [
        "<b>Export to PDF…</b>: in the save dialog, give the file a name and choose where it goes in Documents.",
        "<b>Print…</b>: the browser’s print dialog opens straight away (you do not need to save a file first).",
    ]),
    ("p", "A PDF from <b>Document</b> looks exactly as it does on screen: the same pages, line breaks, fonts, pictures and "
          "tables. The fonts are embedded in the file, so the PDF looks the same on every computer, and its text can be "
          "searched and copied."),
    ("p", "The <b>Spreadsheet</b> puts the filled part of the active sheet onto A4 pages:"),
    ("bullets", [
        "in portrait if the columns fit, otherwise in landscape;",
        "if they still do not fit, it shrinks the content to no less than 60%, and the remaining columns go onto further pages;",
        "<b>frozen</b> rows and columns are repeated on every page (so the header is always visible);",
        "with several pages, the sheet name and the page number are printed at the bottom.",
    ]),
    ("h2", "Downloading to the computer and opening in the browser"),
    ("p", "FluxOS keeps its files in the FluxOS folder. If you need a file on the computer as well (for example to attach it "
          "to an email), select it in <b>Files</b> and click <b>Download</b>: the browser downloads it in the usual way "
          "(usually into the computer’s Downloads folder). A folder or several items arrive as a single zip file."),
    ("p", "For a PDF, picture or text file, <b>Open in browser</b> shows the file in a new tab; from there you can print or "
          "save it with the browser’s usual tools."),
    ("note", "For this, the apps ask for permission once (“would like to pass files to the computer”). If the browser blocks "
             "the new tab, FluxOS shows a notification with a link; click it to open the tab."),
    ("h2", "Bringing files in"),
    ("p", "To bring a file in from the computer, drag it from the computer’s file manager into the FluxOS <b>Files</b> window. "
          "You can drag in folders too, with everything in them. Files you have downloaded from the internet can also be "
          "opened or copied from the attached <b>Downloads</b> folder (see Files)."),
    ("cpb", 12),
    ("h2", "Backup and restore"),
    ("p", "A USB stick can get lost or fail, so it is a good idea to make a backup from time to time. On the <b>Backup</b> "
          "page of the <b>Settings</b> app, <b>Back up…</b> saves all your documents (without the bin) and the apps’ data, "
          "such as the calendar’s events, to a single zip file on the computer. FluxOS first explains what will happen, and "
          "then you choose where the file goes in the browser’s dialog; the suggested name is, for example, "
          "<i>FluxOS-backup-2026-12-13.zip</i>."),
    ("shot", "app:settings-backup.png", "Settings: backup and restore", {"width": 12}),
    ("p", "<b>Restore…</b> lets you choose such a zip file. Restoring <b>never overwrites anything</b>:"),
    ("bullets", [
        "the saved documents go into a new folder called <i>Restored &lt;date&gt;</i> in Documents; from there, you decide "
        "what to copy back to its place;",
        "app data is restored only for apps that have no data yet (for example on a new USB stick); FluxOS lists the other "
        "apps and leaves their data untouched.",
    ]),
    ("note", "The first time you make a backup, the Settings app asks for permission (“would like to back up the whole "
             "FluxOS folder”). A backup can be at most 4 GB and hold at most 65,535 files. Apart from the vault, the backup is not encrypted: "
             "anyone with access to the computer can open the zip file. The vault goes into the backup encrypted; when restoring, it comes back only if the drive has no vault yet."),
    ("cpb", 10),

    # --- 7. Tips and questions
    ("h1", "7. Tips and frequently asked questions"),
    ("qa", [
        ("Where are my files?",
         "In the <i>files</i> folder inside the FluxOS folder. You can also reach them without FluxOS, with your computer’s "
         "file manager."),
        ("Can I lose my work if I pull out the USB stick?",
         "FluxOS writes every save to the folder immediately; “Saved” on the taskbar tells you that everything is on the "
         "disk. Before you pull the stick out, close the browser tab and use your computer’s “safely remove” function."),
        ("On another computer, the Continue button does not appear.",
         "The browser remembers the folder separately on each computer. On a new computer, click <b>Open folder</b> and "
         "choose the folder again."),
        ("Why does an app ask for permission?",
         "The apps run in isolation. You give the permission, and FluxOS stores it in the <i>system/grants.json</i> file; "
         "if you delete that file, the apps ask for permission again."),
        ("Can I open Word and Excel files?",
         "Yes: Document opens .docx and .odt files, and Spreadsheet opens .xlsx, .ods and .csv files. If a file contains "
         "something they do not handle (for example a macro, a chart or a footnote), they warn you, and the file is saved "
         "under a new name so that the original is kept."),
        ('What if I forget the vault’s password?',
         'In the locked vault’s <b>Open…</b> window, <b>Forgot password…</b> opens it with the recovery code and lets you set a new password. If the code is lost too, nobody can recover the vault’s contents.'),
        ("Which browser do I need?",
         "Chrome, Edge, Chromium or another Chromium-based browser on a desktop or laptop computer (in Brave only after "
         "turning on a setting). In Firefox and Safari FluxOS runs read-only."),
        ("Do I need the internet?",
         "No. FluxOS loads everything from the folder. Only News uses the internet, and only for the websites you have "
         "allowed: it sends them nothing but the request needed for the download, without cookies."),
    ]),
    ("space", 10),
    ("h2", "Coming next"),
    ("p", "Later, under consideration: two-step verification codes (TOTP) in Passwords."),
]
