# Veynor interface direction

This pass follows the workspace's standing DESIGN-SYSTEM.md, BetterMade's
neutral backgrounds/grouped content, and CARSPOTZ's high-contrast cards and
restrained red accent. Actual references were `bettermade-android/src/theme.ts`,
`carspotz-universal/src/ui.tsx`, and the saved CARSPOTZ profile preview. No changes
were made to those projects. New Veynor application work remains in `.vey`.

Apple references: [Design principles](https://developer.apple.com/design/human-interface-guidelines/design-principles),
[Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility),
and [Materials](https://developer.apple.com/design/human-interface-guidelines/materials).
Their practical application here is hierarchy, predictable navigation, readable
text, controls with feedback, and meaningful use of surfaces. Veynor keeps its
own identity; this web implementation does not claim native Apple materials.

## Changes

The desktop now has a home destination: greeting, search, clock, and apps grouped
into Everyday, Your library, and Personal & tools. Cards use the existing app names
with short descriptions. Everything shown opens a real app; there are no invented
weather, account, activity, or recent-item values. Phone/tablet keep the existing
home layouts and folders, with a greeting, quieter wallpaper, and readable search.

Settings separates Appearance, Sound & apps, Privacy & security, Display & power,
Storage, Connected services, and About. Search targets choose the relevant
category before rendering. Other categories stay mounted and hidden to retain
form state. Existing tool tabs, permissions and saved-data identities remain.
Settings categories become horizontally scrollable in narrow app containers.

The shared type hierarchy, cards, buttons, fields, selected tabs, keyboard focus,
and shell surfaces use common rules. The default accent is brand red; saved
custom accents, icon tints and appearance choices continue to apply. Automatic
appearance already follows the device. Dark secondary text is #aaaab4 on neutral
surfaces; light secondary text is #62626d. Tests verify those combinations meet
4.5:1 contrast. Motion honors both Veynor's controls and the device's reduced-motion
preference. E-ink keeps monochrome controls. Window starting sizes provide more
room for content on desktop and use the available viewport height.

## Verification and open preferences

99 tests pass, including Settings search/category rendering and palette contrast.
Production build/type checks and lint are checked for this pass. Visual interaction
in the built-in browser remains unverified: its existing local-URL policy block
must not be bypassed using another browser or headless tooling. Server serving
checks confirm delivery only.

The user has been asked whether to blend BetterMade/CARSPOTZ or emphasize one,
whether appearance should follow the device or stay light/dark, and whether the
desktop should be simple, a dashboard, or traditional. Pending those answers,
this implementation blends the references, preserves existing appearance choices,
and uses apps/search/clock instead of introducing dashboard data services.
