# Gesture Control for the Linux desktop

This optional Debian package adds **Gesture Control** to the Veynor applications menu under **Accessories**. The app uses the existing Vey hand model, smoothing, and pinch timing. Its small GTK window stays above the desktop while tracking. The pointer works across native X11 windows. Closing or minimizing the window, choosing **Stop**, or locking the desktop ends the camera session. It starts with the camera off and pinch clicks disabled.

## Build and install

With the checkout's Node dependencies installed, build the package from the repository root.

```sh
bash linux/desktop/gestures/build.sh /tmp/veynor-gestures_0.1.0_all.deb
```

Copy the resulting package into the Debian guest. Open it in Files through **Review Debian Package** or install it from the guest's Terminal.

```sh
sudo apt install --no-install-recommends ./veynor-gestures_0.1.0_all.deb
```

Open **Gesture Control**, choose **Start camera**, and approve the camera dialog. The camera needs to be visible to Debian. UTM's QEMU USB sharing supports compatible USB cameras and excludes built-in Apple webcams. The app needs an X11 session with XTEST and a running Freedesktop or XFCE screen locker. If the session has no supported locker, install `xfce4-screensaver` from Debian and start it as the desktop user or start a new XFCE session. Keep the control window open to continue tracking. [UTM USB device sharing](https://docs.getutm.app/guest-support/sharing/usb/)

The Vey interface and hand model run inside an ephemeral WebKitGTK view. Camera frames stay in the view. The Linux adapter accepts pointer coordinates and left-click intent from that view, uses the signed-in user's X11 session, and keeps camera access off until the user approves it. The loopback server only serves packaged assets.

## Guest acceptance

1. Launch from the Veynor menu. Check **Camera off** and the disabled clicks checkbox.
2. Choose **Start camera** and cancel the permission dialog. Confirm the camera stays off and the pointer follows the physical mouse. Start again, grant approval, and confirm the camera reports on.
3. Use an open hand to move the actual pointer from the gesture window to a native Files window. Pinch with clicks off, then enable clicks and pinch-hold over a folder. Verify the folder receives one single click per held pinch.
4. Choose **Stop** and check that the camera light goes out and the pointer stops following your hand. Repeat for minimizing, closing, locking the screen, and disconnecting the camera. Reopening the app should begin with the camera off.

## Veynor UTM result

Gesture Control 0.1.0 installed in the Debian 13 guest and launched from XFCE Application Finder. It opened with the camera and pinch clicks off. The guest had no supported screen locker, so XFCE Screensaver was installed and started. The second launch passed that gate and reached WebKit's video capture request, which found zero devices. Debian had no `/dev/video*`. The attempt stayed on the starting screen during observation and the window was closed. Live hand movement and pinch clicks remain unverified.
