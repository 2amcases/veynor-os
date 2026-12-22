# Veynor app support for Debian 13 amd64

Run the setup in a signed-in XFCE session on an existing Veynor Debian guest. From the checkout root inside the guest, run:

```sh
bash linux/desktop/setup.sh
```

Setup installs Google Chrome Stable from Google's signed repository, the Debian and Flatpak backends for Software, the user Flathub remote, the Files action for local Debian packages, Anthropic's official Claude Desktop Linux beta, and four app-menu entries for official AI websites. Use `--web-only` to defer the Claude Desktop package. Enter any sudo password directly in the guest Terminal. Repeat individual steps with `chrome/install.sh`, `software/setup.sh`, or `ai/install.sh` from this directory.

The native menu, dock, Terminal, and Files are XFCE components. Dock V opens Smart Search. Notes and Gesture Control open in their own windows using the existing Vey sources. App setup runs alongside that desktop. Chrome and the AI sites use dedicated guest profiles and open in ordinary windows.

## Guest acceptance

1. From the Veynor app menu, open **Google Chrome (Native)** under **Internet**. Visit `https://example.com/` and check the HTTPS connection in Chrome's site information panel. Visit `chrome://sandbox` in a second tab to inspect the active browser sandbox, then return to Example Domain.
2. Follow [the Software acceptance checks](software/README.md) for a Calculator install, launch, and removal, a Flathub catalogue query, and the trusted Downloads package review. The Software setup installs the checks' desktop utilities.
3. Run `bash linux/desktop/chrome/verify.sh before-restart` with Chrome still open on Example Domain. Restart the guest normally once package operations finish. Relaunch Chrome from the menu, load the HTTPS page again, and run `bash linux/desktop/chrome/verify.sh after-restart`.
4. Launch **Claude Desktop (Native)** and **Claude (Web)**, **ChatGPT (Web)**, **Grok (Web)**, and **Gemini (Web)** from the menu. Record which signed-out screens appear in their own windows. Chrome can also register a site-specific window via **Cast, save, and share → Install page as app** when that menu item is available. The included **Web** entries offer a preconfigured app window with its own profile.
5. Check the native Terminal, Files, and Software entries and open standalone Notes and Smart Search, and check that gestures start disabled in a fresh user session.

The [compatibility table and opt-in Wine pilot](compatibility/COMPATIBILITY.md) cover Windows, Steam, and Mac-only apps. Wine is outside the base setup.

The [optional Gesture Control package](gestures/README.md) adds hand pointing and pinch clicks across the native XFCE desktop.

[Google package signing](https://www.google.com/linuxrepositories/) · [Anthropic desktop installation](https://support.claude.com/en/articles/10065433-install-claude-desktop)

## December 11, 2026 UTM result

The before and after restart Chrome checks passed on distinct boot IDs. XFCE returned to the branded desktop after login. The Calculator checks passed before installation, while its window was running, and after removal. Flathub returned live AppStream data and the Calculator remote record. The Downloads review displayed the official Debian source and SHA-256 for `sl_5.02-1+b1_amd64.deb`. GDebi displayed an administrator prompt. The test cancelled there and the package remained absent.

The compatibility table records the signed-out AI results and the successful optional PuTTY pilot under Wine. The Looker has a Valve Deck report and is untested in Veynor. Earlier Firefox shortcuts are still visible alongside the labeled AI menu entries. Grok opened but did not load its styling. Flathub was queried successfully. No Flatpak app was installed during acceptance.

Veynor Workspace opened in its own window with the native dock accessible. Notes opened and the gesture controls showed the camera and tracking off with an explicit **Enable camera** action. The default-off state was checked without camera access. Smart Search opened with **Ctrl+K**, but the guest build returned zero results for built-in apps. The checkout fixes this in `src/shell/SmartSearch.vey`. An unlocked desktop can find apps and settings while private results still require an open vault. The fixed build still needs a guest retest because desktop access timed out.


## December 13, 2026 UTM result

The unified desktop build installed 48 menu entries and loaded its index. Dock V opened Smart
Search as its own window. The Notes entry opened standalone Notes. Both the deployed build and
the previous build rendered an empty Notes list when checked against the guest profile. Debian
reported no video device, so the physical pinch and camera-release check is blocked.

Chrome Stable opened Example Domain and reported a secure connection. Claude Desktop opened
its signed-out Linux welcome screen. GNOME Software opened with both Debian and Flatpak plugins
installed. The Flathub Calculator catalogue query passed, and the Veynor Downloads handler is
still registered for local Debian packages. The Grok Web launcher rendered its styled signed-out
page in a separate Chrome window. The Calculator install and removal cycle was last verified on
December 11. A Flatpak install, launch, and removal cycle is still pending.
