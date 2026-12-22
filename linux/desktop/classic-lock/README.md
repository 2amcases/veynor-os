# Classic Veynor Lock

Native LightDM sign-in plus Debian Light Locker for screen locking, using the Universal Veynor Aurora palette and prominent date/time indicator. Linux still owns authentication. This does not import the browser app's simulated numeric passcode, SOS or music controls, replace PAM, or change the user password.

1. In the Debian VM as the desktop user, run `bash install.sh`. Enter the **guest** sudo password locally. Never send it in chat.
2. Save work and then sign out and back in. Run `bash verify.sh` before trying to lock. From Terminal, `light-locker-command --lock` should reveal the actual LightDM prompt. Confirm the old desktop isn't accessible, then unlock yourself with the guest password. Do not reboot until work is saved.
3. Remove just the visual theme with `sudo rm -- /etc/lightdm/lightdm-gtk-greeter.conf.d/90-veynor-classic.conf`. The removal won't remove locking or change the password.

Sources: https://github.com/Xubuntu/lightdm-gtk-greeter/blob/master/data/lightdm-gtk-greeter.conf and https://packages.debian.org/trixie/light-locker.

