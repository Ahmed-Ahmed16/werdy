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
import-help = Paste the reply that starts with WERDY IMPORT 1 and ends with END. Nothing is saved until you confirm.
import-closed = Import is open for 90 days after you sign up, and that time has passed on this device.
import-paste-label = The reply
import-read = Show preview
import-preview-title = Preview
import-preview = { $marks ->
    [one] 1 mark
   *[other] { $marks } marks
} on { $days ->
    [one] 1 day
   *[other] { $days } days
} are ready to add.
import-nothing = Nothing new to add.
import-blanks = { $count ->
    [one] 1 empty box is skipped, so nothing is added for it.
   *[other] { $count } empty boxes are skipped, so nothing is added for them.
}
import-left-out = { $count ->
    [one] 1 line is left out for now: a name werdy does not know, a mark that differs from yours, or a line it could not read.
   *[other] { $count } lines are left out for now: names werdy does not know, marks that differ from yours, or lines it could not read.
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
import-too-large = This text is over 1 MB. Split it into smaller parts.
import-too-many-lines = This text has more than 20,000 lines. Split it into smaller parts.
