# Contributing to Veynor OS

Thanks for helping. Veynor OS is run by a small team, so short, focused pull
requests get reviewed fastest.

## Before you start

- Open an issue first for anything bigger than a bug fix, so we can agree on it
  before you spend time.
- Be kind. Harassment or hateful content gets you removed from the project.

## Set up

```bash
npm install
npm run dev
```

## Rules for a pull request

1. **Tests are the spec.** Add or update a test in `test/` (`*.test.vey`) for
   what you change. `npm test` and `npm run build` must both pass.
2. Write app code in Vey (`.vey`), not raw TypeScript. React only: no Kotlin,
   no other UI frameworks.
3. Linux scripts must be safe: never erase a disk, always back up what you
   replace, and keep a way back (`--undo` / `--uninstall`).
4. Privacy first: the camera, microphone and files stay on the device unless
   the user turns a feature on.
5. **Never commit secrets** — no API keys, `.env` files, tokens, passwords or
   real customer data. Use environment variables and placeholders like
   `sk-ant-...`.
6. Only add dependencies or assets whose licence lets us ship them (MIT,
   BSD, Apache-2.0, ISC and similar). Say the licence in your PR, and add new
   ones to `THIRD_PARTY_LICENSES.md`.

## Licence of your contribution

By sending a pull request you agree your contribution is released under the
same licence as the project (see `LICENSE`).

## Security problems

Don't open a public issue for a security hole. Email the address in
`SECURITY.md` *(to be added with a project-only email, not a personal one)*.
