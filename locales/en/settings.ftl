settings-back-location = Back to Settings
settings-language = Language
settings-arabic = Arabic
settings-english = English
settings-digits = Digits
settings-western = Western digits
settings-arabic-indic = Arabic Indic digits
settings-palette = Color palette
settings-palette-gold = Golden horizon
settings-palette-fajr = Fajr mist
settings-palette-green = Forest green
settings-palette-cream = Warm cream
settings-palette-sky = Clear sky
settings-palette-gray = Calm gray
settings-theme = Theme
settings-system = System
settings-light = Light
settings-dark = Dark
settings-offset = Hijri date adjustment
settings-offset-help = For local moon sighting. Changes apply from today.
settings-offset-minus = Minus one day
settings-offset-zero = No change
settings-offset-plus = Plus one day
settings-offset-error = Could not save the Hijri adjustment.
settings-city-method = City and Fajr method
settings-location-unset = City not chosen
settings-location-unavailable = City unavailable
settings-place = { $city } · { $method }

account-title = Account
account-purpose = Sign in to back up your records across phones and to share them with people you trust.
account-signin = Sign in with Google
account-signout-summary = Your records stay on this device
account-signing-out = Signing out…
account-signout = Sign out
account-email-unknown = Email unavailable
account-signing-in = Choose your Google account. Signing in may take a moment.
account-waiting = Waiting to sync. Your records stay available offline.
account-last-sync = Last sync: { $time }
account-sync-now = Sync now
account-syncing = Syncing…
account-sync-error = Could not sync. Your records are safe here. We will try again.
account-session-error = Your session could not be renewed. Sign out and sign in again. Your records stay here.
account-signin-error = Could not sign in. Try again when you are online.
account-storage-error = Could not save account details. Check device storage and try again.
account-session = Session
account-danger = Danger zone
account-delete-summary = Deletes your account, its server copy and your shares for good
account-delete = Delete my account
account-delete-confirm = Your account, its copy on the server and all your shares will be deleted. Your records stay on this device and you can keep using them without signing in.
account-delete-yes = Yes, delete my account
account-deleting = Deleting your account...
account-delete-error = Could not delete your account. Nothing changed. Try again when you are online.
install-title = Install werdy
install-purpose = Add werdy to your home screen. It opens like an app and works offline.
install-button = Install
install-ios-steps = In Safari, tap Share, then Add to Home Screen.
install-failed = Could not open the install prompt. Use your browser menu: Install app or Add to Home screen.
install-close = Hide this tip
settings-page-back = Back to Settings
settings-group-app = App
settings-group-account = Account
settings-project-star-button = Star on GitHub
settings-project-website-button = werdy website
settings-notifications = Notifications
settings-notifications-summary = Reminders on this device and flag warnings
settings-appearance = Language and theme
settings-appearance-summary = Language, digits and theme
settings-location-date = Location and date
settings-location-date-summary = City, Fajr method and Hijri adjustment
settings-install-summary = Add werdy to your home screen
settings-account-signed-out = Not signed in
settings-account-summary = Google sign in and sync
update-title = App updates and cache
update-purpose = Your records stay on this device. Resetting the cache downloads fresh app files when you are online.
update-ready-title = A new version of werdy is ready
update-ready-summary = Reload to switch to the latest version and clear old cached files.
update-reload-button = Reload now
update-check-button = Check for updates
update-reset-button = Reset app cache
update-checking = Checking for updates…
update-resetting = Clearing cache and reloading…
update-up-to-date = You are on the latest version.
update-installing = An update is still downloading. Try again in a minute. Your cached app was kept.
update-offline = Connect to the internet first. Your cached app was kept.
update-error = Could not refresh the app cache. Your cached app and records were kept.
update-dismiss = Dismiss update notice
settings-glass = Glass look
settings-glass-help = The bars and sheets look like frosted glass. Turn it off if the app feels slow on this device. This choice stays on this device only.

## Import past history (#171)
settings-import = Import past history
settings-import-summary = Bring in your record from before werdy
import-help = Paste the reply that starts with WERDY IMPORT 1 and ends with END. Nothing is saved until you confirm. You can import once, so bring in everything in one reply.
import-closed = You already imported your past history. Import works once.
import-unavailable = Import is not available on this account yet.
import-done-closed = Import works once, so it is now closed.
import-paste-label = The reply
import-read = Show preview
import-preview-title = Preview
import-preview = Ready to add: { $marks ->
    [one] 1 mark
   *[other] { $marks } marks
} on { $days ->
    [one] 1 day
   *[other] { $days } days
}.
import-nothing = Nothing new to add.
import-blanks = { $count ->
    [one] 1 empty box is skipped, so nothing is added for it.
   *[other] { $count } empty boxes are skipped, so nothing is added for them.
}
import-left-out = { $count ->
    [one] 1 line is left out for now: a name you have not picked for, or a line werdy could not read.
   *[other] { $count } lines are left out for now: names you have not picked for, or lines werdy could not read.
}
import-confirm = { $marks ->
    [one] Add 1 mark
   *[other] Add { $marks } marks
}
import-done = { $marks ->
    [one] Added 1 mark
   *[other] Added { $marks } marks
} on { $days ->
    [one] 1 day
   *[other] { $days } days
}. Marks for days more than two days ago show as added later.
import-no-block = No import found. Check that the reply has the WERDY IMPORT 1 line.
import-too-large = This text is over 1 MB, so nothing was imported. Keep only the import block, or cut the record down, then try again.
import-too-many-lines = This text has more than 20,000 lines, so nothing was imported. Keep only the import block, or cut the record down, then try again.

## Import: pick the source and copy the prompt (#500)
import-step-prompt = 1. Copy the prompt
import-step-paste = 2. Paste the reply
import-source-title = What is your old record?
import-source-spreadsheet = Spreadsheet or CSV
import-source-spreadsheet-hint = Excel, Google Sheets, Numbers
import-source-computer-pdf = PDF made on a computer
import-source-computer-pdf-hint = A table you exported or printed to PDF
import-source-scanned-pdf = Scanned or printed PDF
import-source-scanned-pdf-hint = A paper tracker you scanned
import-source-photo = Photo of a paper sheet
import-source-photo-hint = Handwritten or printed
import-prompt-title = Your prompt is ready
import-prompt-label = The prompt
import-prompt-how = Open any AI chat you use, paste this, and attach your file. Then come back here with the reply.
import-copy = Copy prompt
import-copied = Copied
import-copy-failed = Could not copy. Select the text and copy it yourself.
import-nothing-to-fill = There are no past days left to fill yet.
import-prompt-name-separator = {", "}
import-prompt-intro = You will turn my deed tracking record into a list for the werdy app. Read the file I attached.
import-prompt-source-spreadsheet = The file is a spreadsheet. Each row or column header names a deed or a date; read the cells as values. A tick, a check, yes, 1 or a filled cell means done; a cross or no means missed; a number is a count.
import-prompt-source-computer-pdf = The file is a PDF with a table. Read the table, not the page headers or footers. Treat marks as in a spreadsheet.
import-prompt-source-scanned-pdf = The file is a scan of a printed tracker. Read each box. A tick or check is done, a half filled box or a slash is partial, a cross is missed, a written number is a count, an empty box is empty. If a box can not be read, leave its value empty.
import-prompt-source-photo = The file is a photo of a handwritten or printed paper sheet. Read each box as for a scan. Ignore anything outside the table.
import-prompt-deeds = My deeds in werdy are: { $deeds }. Use these exact names when a column or row means the same deed. Keep any other deed under the name the record gives it.
import-prompt-days = Only include days from { $first } to { $last }. Leave out every other day.
import-prompt-dates = Write dates as YYYY-MM-DD in the Gregorian calendar. If the record uses Hijri dates, convert them. If it shows only day numbers or no year or month, stop and ask me for the month, the year and the first day before you answer.
import-prompt-lines = For each day and deed write one line: date | deed name | value. The value is done, partial, missed, a whole number, or nothing at all when the box is empty. Do not guess a value for an empty box.
import-prompt-lines-decimals = For each day and deed write one line: date | deed name | value. The value is done, partial, missed, a number, or nothing at all when the box is empty. A number may have up to two decimal places, such as 2.5. Do not guess a value for an empty box.
import-prompt-wrap = Start your answer with the line WERDY IMPORT 1 and end it with the line END. Put nothing between them but those lines.

## Import: names werdy does not know (#501)
import-names-title = { $count ->
    [one] 1 name werdy does not know
   *[other] { $count } names werdy does not know
}
import-names-help = Pick what each one is. Until you pick, its lines are left out. A new deed goes in the any time slot, and you can change it later in My deeds.
import-name-lines = { $count ->
    [one] 1 line
   *[other] { $count } lines
}
import-name-looks-like = Looks like { $deed }
import-name-keep = Same deed, keep the name “{ $deed }”
import-name-rename = Same deed, rename it to “{ $name }”
import-name-new = New deed
import-name-yes-no = Add as yes or no
import-name-count = Add with a count
import-name-drop = Drop its lines
import-choice-failed = That choice did not work. Try another one.
import-confirm-failed = Could not add these. Nothing was saved. Try again.
import-name-dropped = { $count ->
    [one] 1 line of names you dropped is left out.
   *[other] { $count } lines of names you dropped are left out.
}

## Import: marks that differ from yours (#502)
import-conflicts-title = { $count ->
    [one] 1 mark differs from yours
   *[other] { $count } marks differ from yours
}
import-conflicts-help = Your mark stays unless you pick the import's.
import-conflict-marks = Yours: { $mine } · Import: { $imported }
import-conflict-keep = Keep mine
import-conflict-use = Use import
import-conflict-keep-all = Keep all mine
import-conflict-use-all = Use import for all

## Import: lines werdy could not read, and upload (#503)
import-upload = Upload a .txt or .md file
import-upload-type = Pick a .txt or .md file. Save the reply as a text file first.
import-upload-failed = Could not read that file. Try again, or paste the reply instead.
import-bad-title = { $count ->
    [one] 1 line werdy could not read
   *[other] { $count } lines werdy could not read
}
import-bad-help = Fix a line in its box and tap Fix to read it again, or skip it. A skipped line is not added.
import-bad-line = Line { $line }
import-bad-fix = Fix
import-bad-skip = Skip
import-bad-skipped = { $count ->
    [one] You skipped 1 line.
   *[other] You skipped { $count } lines.
}
import-bad-not-three-fields = It needs three parts: date | deed | value.
import-bad-no-date = The date is not a real YYYY-MM-DD date.
import-bad-outside-window = The day is outside the days you can import.
import-bad-no-deed = The deed name is missing.
import-bad-unknown-value = The value must be done, partial, missed, a number, or empty.
import-bad-unknown-value-decimal = The value must be done, partial, missed, a number with up to two decimal places, or empty.
import-bad-not-whole = This deed takes whole numbers only.
import-bad-twice = This day and deed came already on an earlier line.
import-bad-partial-on-count = This deed counts, so it needs a number, not partial.
import-bad-not-due = This deed is not on your sheet that day.
import-bad-week-taken = This deed is once a week, and another line that week has a better mark or the same mark on an earlier day.
import-bad-same-name = Two of your deeds have this name, so werdy can not tell which one. Rename one of them, then show the preview again.
settings-about = About werdy
settings-about-summary = Version and project links
settings-about-summary-web = Version, updates and project links
about-version = Version { $version }
settings-offset-today = Today: { $date }
