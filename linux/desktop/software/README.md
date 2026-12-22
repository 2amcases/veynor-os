# Software on the Veynor Debian desktop

Run `bash setup.sh` here in the guest's XFCE Terminal. Enter the Linux administrator password in the guest when prompted. The script installs GNOME Software's Debian and Flatpak plug-ins, refreshes Debian's AppStream catalogue, enables Flathub for this user, and registers the Files action for Debian packages. If Software was running during setup, finish any active package operation, quit Software, then reopen it. The next login also picks up Flatpak's exported desktop entries. If NetworkManager reports disconnected while a kernel default route exists, setup configures GNOME Software and PackageKit to monitor the route through netlink. [PackageKit issue](https://github.com/PackageKit/PackageKit/issues/979)

## Acceptance test in the guest

1. Run `./verify.sh setup`. This checks installed packages, the Files association, the user Flathub configuration, and an actual catalogue lookup on Flathub.
2. Run `./verify.sh before`. Use a fresh test guest or a different previously absent application if Calculator was already installed. Preserve existing applications.
3. Open **Software** from the Veynor menu or dock. Search for **Calculator** by GNOME, select the Debian package in its source selector and click **Install**. Complete the normal authorization prompt locally.
4. Click **Open** in Software. Enter `6 × 7` and check for `42`. With the window visible, run `./verify.sh running` in Terminal. It checks the installed Debian package and the executable that owns the window.
5. Quit Calculator, remove it through Software, then run `./verify.sh removed`. Record the source, package version, visible result and final state. A successful setup check alone only establishes that the components are present and the repository responds.

## A trusted package in Downloads

Double-click the downloaded `.deb` in Files. **Review Debian Package** displays the local path, source URL if the downloader recorded it, and SHA-256. Check these against the publisher's details. Select **Review in GDebi**, inspect the package and dependencies, and choose **Install Package** to get Debian's administrator confirmation. Cancelling the review or authentication leaves installation unapproved. The recorded URL is a hint from the downloader. The signed APT repository remains the source of trust for packages installed through Software.

Run `./download-deb-fixture.sh` to place a Debian package with a verified digest and recorded source in Downloads. During acceptance, use this file or another trusted Debian file in Downloads, inspect the displayed source and digest, then cancel at the authorization dialog unless the installation is intended. Record which dialogs actually appeared.

Debian documents the package-manager plug-in and local installer. [GNOME Software Debian plug-in](https://packages.debian.org/trixie/gnome-software-plugin-deb) · [GDebi](https://packages.debian.org/trixie/gdebi) · [Flathub's Debian setup](https://flathub.org/en/setup/Debian)
