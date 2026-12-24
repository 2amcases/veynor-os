VEYNOR OS — install on a Debian or Ubuntu PC
=============================================

Works on: Debian 12 or 13, Ubuntu 22.04 or newer, 64-bit Intel/AMD PC, 3 GB free disk.
Veynor installs NEXT TO your current desktop. It never erases your disk or files.

1. Check first (changes nothing):
     bash veynor-install.sh --check

2. Install (asks for your password once, for system packages):
     bash veynor-install.sh

3. Try it: log out, pick "Xfce Session" on the login screen, log in.
   Try Wi-Fi and Bluetooth (Settings > Connected services), apps, the dock.

4. Test it from Veynor's terminal:
     veynor-selftest
   It checks the internet (DNS and HTTPS), Wi-Fi, Bluetooth, sound, the Veynor apps, and that
   a way back exists. Every MUST line has to pass.

5. Only then, if you want Veynor every time you log in:
     veynor-make-default
   It refuses until step 4 passed and you have logged into Veynor at least once.

WORKFLOW AI (optional, free)
  Assistant > Workflows turns a goal into steps you check before they run. Clear requests work
  without AI. For the rest, the installer or Settings > Connected services can add a small model. It runs
  only on this computer. Setup is a free 0.8 GB download. While it thinks it uses about 1 GB of
  memory (never more than 2 GB), then none.
  Add it:  bash veynor-install.sh --ai      Remove it:  ~/.local/share/veynor-linux/veynor-ai remove

UPDATES
  Settings > About tells you when a newer version is on GitHub. It asks GitHub only for the
  newest version number, and you can turn that off there. Nothing installs by itself: close your
  Veynor windows, download the new version, unpack it and run  bash veynor-install.sh  again.

THE WAY BACK
  • Back to your old login desktop:   veynor-make-default --undo
  • Screen broken? Press Ctrl+Alt+F3, log in with your username and password, type:
        sh ~/veynor-rescue.sh
    then:  sudo reboot
  • Your old desktop also stays on the login screen's session menu the whole time.
  • Remove Veynor completely:  bash veynor-install.sh --uninstall
  Everything Veynor replaces is backed up in ~/veynor-backups first.

Webcam hand tracking (optional): bash veynor-install.sh --webcam
The camera stays off until you turn on Gesture Control. Video never leaves your computer.

LICENSE AND SOURCE CODE
Veynor OS is free software under the GNU GPL, version 3 (see LICENSE). It comes with no warranty.
The full source code: https://github.com/2amcases/veynor-os
Parts made by other people, and their licenses: THIRD_PARTY_NOTICES.txt
