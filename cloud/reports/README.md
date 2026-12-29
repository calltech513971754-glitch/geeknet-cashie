# Fault reports inbox

`worker.js` runs as the Cloudflare Worker `geeknet-cashier-reports` in the owner's account, with the KV namespace of the
same name bound as `REPORTS` and a rate limit (5 a minute per address) bound as `LIMIT`.

- The app posts `{app, version, what, details, contact, image, ref}` to `/report` and gets the report's number back.
- The address only accepts reports. There is no way to read, list or change one through it, and the app holds no key.
- Kept 180 days, then deleted by Cloudflare. No IP address is stored.
- Reading: KV keys `report:<number>` (JSON, `status` = new / checked / fixed) and `image:<number>` (PNG or JPEG bytes).
