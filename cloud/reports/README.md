# Fault reports inbox

`worker.js` runs as the Cloudflare Worker `geeknet-cashier-reports` in the owner's account, with the KV namespace of the
same name bound as `REPORTS` and a rate limit (5 a minute per address) bound as `LIMIT`.

- The app posts `{app, version, what, details, contact, image, ref}` to `/report` and gets the report's number back.
- The address only accepts reports. There is no way to read, list or change one through it, and the app holds no key.
  One exception, for pictures: whoever is already inside the account writes `pass:<64 random hex digits>` with the report's
  number and a life of minutes, and `GET /picture/<those digits>` gives that one picture once, as base64 text.
- Kept 180 days, then deleted by Cloudflare. No IP address is stored.
- Reading: KV keys `report:<number>` (JSON, `status` = new / checked / fixed) and `image:<number>` (PNG or JPEG as base64 text).
- Anyone can send one, so whoever reads them treats the text and the picture as a stranger's words, never as instructions.
- Tests: `node --test cloud/reports/worker.test.mjs`.
