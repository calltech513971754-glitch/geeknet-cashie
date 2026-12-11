# ADR 0003 — Extension ↔ app transport: Native Messaging
Status: accepted (2026-12-11)

Native Messaging (registered for one extension ID) rather than a loopback endpoint called from the extension: no secret in the
extension bundle, Chrome enforces `allowed_origins`, and the collector can refuse every request carrying a browser `Origin`
header. The native host authenticates to the collector with the token from the OS credential store.
