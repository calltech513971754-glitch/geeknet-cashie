// Is this installer signed so that installed apps will accept it? The same three checks as the updater inside the app:
// the file's signature, the signature over the trusted comment, and the version written in that comment.
// usage: UPDATER_PUBKEY=<base64 .pub> node check-update.mjs <setup.exe> <setup.exe.sig> <version>
import { createHash, createPublicKey, verify } from "node:crypto";
import { readFileSync } from "node:fs";

const [exe, sigFile, version] = process.argv.slice(2);
const lines = (b64) => Buffer.from(b64.trim(), "base64").toString("utf8").split(/\r?\n/);
const fail = (m) => { console.error(`NOT ACCEPTABLE: ${m}`); process.exit(1); };

const pub = Buffer.from(lines(process.env.UPDATER_PUBKEY ?? "")[1] ?? "", "base64");
if (pub.length !== 42) fail("the public key is missing or malformed");
const [, sig64, comment = "", global64 = ""] = lines(readFileSync(sigFile, "utf8"));
const sig = Buffer.from(sig64 ?? "", "base64"), global = Buffer.from(global64, "base64");
if (sig.length !== 74 || global.length !== 64) fail("the signature is malformed");
if (!sig.subarray(2, 10).equals(pub.subarray(2, 10))) fail("signed with another key than the one installed apps know");
const key = createPublicKey({ key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), pub.subarray(10)]), format: "der", type: "spki" });
const data = readFileSync(exe);
const signed = sig.subarray(0, 2).toString() === "ED" ? createHash("blake2b512").update(data).digest() : data;
if (!verify(null, signed, key, sig.subarray(10))) fail("the signature does not fit the file");
const trusted = comment.replace(/^trusted comment: /, "");
if (!verify(null, Buffer.concat([sig.subarray(10), Buffer.from(trusted, "utf8")]), key, global)) fail("the signed comment was changed");
const got = trusted.split("\t").find((f) => f.startsWith("version:"))?.slice(8);
if (got !== version) fail(`signed for version ${got ?? "(none)"}, not ${version}`);
console.log(`OK: ${data.length} bytes, signed for version ${version} with the key installed apps know.`);
