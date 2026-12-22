# Veynor OS

A Linux desktop for Debian and Ubuntu PCs, made by Mambru Inc. The desktop is
a React app written in **Vey** (our own language that compiles to TypeScript;
see `LANGUAGE.md` and `VEY_GUIDE.md`), with a Linux installer that puts it
next to your current desktop without erasing anything.

## Try it in a browser (developers)

You need Node.js 24 or newer.

```bash
npm install
npm run dev        # opens http://localhost:5173
npm test           # Vey + TypeScript tests
npm run build      # type-check, then build into dist/
```

To try the build on a phone or tablet on the same Wi-Fi, run `npm run phone-test` after building and open the
address it prints. The on-screen keyboard is described in `KEYBOARD.md`.

Optional local helpers:

```bash
npm run assistant  # Assistant server, needs your own ANTHROPIC_API_KEY in the environment
npm run home-cloud # Home Cloud test server
```

Online features (analytics, the assistant relay) point at Mambru's backend by
default. Set `VITE_NIGHT_BACKEND_URL` to use your own, or turn them off in
Settings.

## Install on a PC (Debian 12/13, Ubuntu 22.04+, 64-bit)

```bash
cd linux/install
bash veynor-install.sh --check   # changes nothing
bash veynor-install.sh           # installs next to your current desktop
veynor-selftest                  # every MUST line has to pass
veynor-make-default              # optional: log into Veynor every time
```

The way back: `veynor-make-default --undo`, or remove it all with
`bash veynor-install.sh --uninstall`. Everything Veynor replaces is backed up
in `~/veynor-backups` first. Full steps: `linux/install/README.txt`.

Webcam hand tracking (optional): `bash veynor-install.sh --webcam`. The
camera stays off until you turn on Gesture Control, and video never leaves
your computer.

## Download

Veynor OS is free. Get the ready-to-install build at mambru.online/veynor-os
or from this repo's Releases page.

## Licence

GPL-3.0 (see `LICENSE`). You can use, change and share Veynor OS; if you share
a changed version, you must share its source under GPL-3.0 too. The Veynor and
Mambru names and logos are trademarks and are not covered by the licence.

## Contributing

See `CONTRIBUTING.md`. Third-party licences: `THIRD_PARTY_LICENSES.md`.
