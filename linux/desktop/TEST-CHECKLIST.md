# Veynor OS desktop test checklist

Start with the existing Debian 13 amd64 UTM guest. Use a disposable guest for a fresh install, update, and rollback. Use dummy notes and files. Mark each item **Pass**, **Fail**, or **Blocked** and record the build, test environment, and any error or reproduction steps.

| Build | Hardware or VM | Date | Tester |
| --- | --- | --- | --- |
|  |  |  |  |

## Quick smoke test

- [ ] Start the guest, sign in, and restart once. The native Veynor desktop, XFCE menu, dock, and wallpaper appear on both boots.
- [ ] Click the dock’s **V**. Smart Search opens by itself in a resizable window with no address bar. Minimize it, click **V** again, and confirm it restores the same Search window.
- [ ] Open **Smart Search** from XFCE. In the signed-in Debian session, search `notes` under **Apps** and `appearance` under **Settings**. Open Notes and one settings result.
- [ ] Open **Notes**, **Gesture Control**, and **Settings** from XFCE. Confirm each has its own window. Launch **Files**, **Terminal**, and **Software** from the native menu or dock.
- [ ] Launch **Google Chrome (Native)** from the menu and load `https://example.com/`. Repeat after restart. Open Claude Desktop and verify the labeled AI web entries reach their official signed-out screens.

## Notes, gestures, and everyday use

- [ ] Create a dummy note inside an unlocked test vault. Edit it, close and reopen standalone Notes, then restart the guest. Sign in and confirm the edit survives.
- [ ] Lock the Debian session and confirm Notes and Search are inaccessible from the lock screen. Sign in again and confirm the dummy note is searchable. Check that Notes and Search still open with networking disconnected.
- [ ] Open **Gesture Control**. Confirm tracking starts off. With a camera visible to Debian, arm the Search-only bar, pinch to open Search, and verify camera release within one second. Compare recognized pinches with actual Search opens.
- [ ] Use the **Veynor Hand** controls in Gesture Control to test the native desktop pointer. Check one click per held pinch in Files and confirm stopping or locking ends tracking. Mark a live hand test **Blocked** if its camera source is unavailable. Record whether the test uses the guest camera or the authenticated Mac hand tracker. Use [the gesture acceptance steps](gestures/README.md).
- [ ] Use the desktop for an ordinary session. Download, rename, and reopen a dummy file in Files. Switch among Chrome, Notes, and Terminal. Try audio, copy and paste, and a smaller display size. Record slow launches, freezes, unreadable controls, or lost work.

## Software and recovery

- [ ] In Software, install a small free Debian app, open it, use one feature, then uninstall it. Repeat with a free Flathub app and confirm each operation uses the expected source. See [the Software test steps](software/README.md).
- [ ] Open a trusted `.deb` from Downloads. Confirm the recorded source and SHA-256 are visible and an administrator prompt appears before installation. Cancel and confirm the package stayed absent.
- [ ] Provision a clean guest from the checkout. Check that the intended menu entries and branding appear, and that setup finishes without manual file repairs.
- [ ] On the disposable guest, apply a Veynor desktop update with a dummy vault note in place. Confirm the current build loads. Roll back, reopen standalone Notes, and verify the older build and the dummy note. Use [the rollback instructions](workspace/README.md).
- [ ] On the hardware or VM type you intend to support, repeat the boot, Notes, Software, and recovery tests. Record supported hardware and camera requirements. Use [the compatibility table](compatibility/COMPATIBILITY.md) for Windows, Steam, and Mac app claims.

## Before offering it to customers

- [ ] Test the exact image a customer would receive. It opens to first-run setup and contains zero test credentials, personal files, browser sessions, or old vault data.
- [ ] Have someone unfamiliar with Veynor follow the install and recovery instructions without help. Record where they get stuck.
- [ ] Review which packages and assets can ship with the image and which the user downloads from the vendor. Prepare the supported-hardware list, known limitations, and support instructions. Review the sales setup with a trusted adult before taking payments.

Fix any failure that blocks boot, risks data loss, or breaks recovery before offering the image. Keep blocked or untested features out of customer-facing compatibility claims.
