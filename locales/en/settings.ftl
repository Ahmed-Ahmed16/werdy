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
import-title = Import marks
import-summary = Bring in marks from Excel, Google Sheets or a CSV file
import-intro = Logged your deeds in a spreadsheet before werdy? Bring those marks in.
import-step-template = Download the template. It has your deeds as columns and the last week as rows.
import-step-fill = Fill it in Excel or Google Sheets: one row per day, with the date as 2026-12-06. Write done, partial or missed in each square, or a number for a deed with a target.
import-step-pick = In Excel or Google Sheets, save or download it as an Excel workbook (.xlsx), and pick the file here. A CSV works too while its dates stay like 2026-12-06. werdy shows what it will add before it adds anything.
import-download = Download the template
import-pick = Pick a file
import-rules = A square that already has a mark keeps it. Imported marks show as added later.
import-date-column = date
import-reading = Reading the file…
import-preview-title = Before importing
import-will-add = { $count ->
    [one] 1 new mark
   *[other] { $count } new marks
}
import-kept = { $count ->
    [one] 1 square already has a mark and keeps it
   *[other] { $count } squares already have a mark and keep it
}
import-not-on-sheet = { $count ->
    [one] 1 mark is for a day the deed was not on your sheet, so it is skipped
   *[other] { $count } marks are for days the deed was not on your sheet, so they are skipped
}
import-unknown-columns = Columns that match none of your deeds, skipped: { $names }
import-problems = { $count ->
    [one] 1 entry is skipped:
   *[other] { $count } entries are skipped:
}
import-problem-date = Row { $row }: the date is not like 2026-12-06. If Excel changed the dates when saving as CSV, save as an Excel workbook (.xlsx) instead.
import-problem-mark = { $cell }: werdy can not read this mark for this deed. Write done or missed; partial for a deed without a target, except congregation prayers; or a number for a deed with a target.
import-problem-future = { $cell }: this day has not come yet
import-confirm = { $count ->
    [one] Add 1 mark
   *[other] Add { $count } marks
}
import-cancel = Cancel
import-done = { $count ->
    [one] Added 1 mark.
   *[other] Added { $count } marks.
}
import-error-large = This file is larger than 2 MB. Pick a smaller one.
import-error-unreadable = werdy can not read this file. Save it as Excel (.xlsx) or CSV and try again.
import-error-empty = This file has no days to import: no rows with dates under the header row.
import-error-no-deeds = No column matches one of your deeds. Name each column exactly as the deed is named in werdy, or start from the template.
import-repeated-columns = Columns for a deed an earlier column already has, skipped: { $names }
import-list-separator = {", "}
import-error-not-saved = Nothing was added: werdy could not save just now. Reload it and try again.
import-problem-repeated = { $cell }: an earlier row already has this deed on this day, so this one is skipped
import-changed-since = { $count ->
    [one] 1 was left out: the deed, its square or its rule changed since the preview.
   *[other] { $count } were left out: the deed, its square or its rule changed since the preview.
}
import-error-complex = This file is too big to read on a phone. Copy just the table into a new sheet, save it, and try again.
import-error-read-only = Nothing was added: this view can not change your records.
import-left-open = { $count ->
    [one] 1 missed mark for a once a week deed in this week is left open, so it can still be done this week
   *[other] { $count } missed marks for once a week deeds in this week are left open, so they can still be done this week
}
import-done-later = { $count ->
    [one] 1 missed mark for a once a week deed is left out: the file says it was done later that week
   *[other] { $count } missed marks for once a week deeds are left out: the file says they were done later that week
}
