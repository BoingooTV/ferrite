#!/usr/bin/env node
// Signs a release's checksums.txt the way fastframe-update verifies it: a
// raw 64-byte Ed25519 signature over the file's exact bytes, published as
// checksums.txt.sig. Then checks it against assets/update-public-key.hex.
//
//   FERRITE_UPDATE_SIGNING_KEY=<base64 pkcs8> node packaging/ferrite/sign-checksums.mjs dist/checksums.txt

import { createPrivateKey, createPublicKey, sign, verify } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";

const [file] = process.argv.slice(2);
const encoded = process.env.FERRITE_UPDATE_SIGNING_KEY;
if (!file || !encoded) {
  console.error("usage: FERRITE_UPDATE_SIGNING_KEY=... sign-checksums.mjs <checksums.txt>");
  process.exit(2);
}
const manifest = readFileSync(file);
const key = createPrivateKey({ key: Buffer.from(encoded.trim(), "base64"), format: "der", type: "pkcs8" });
const signature = sign(null, manifest, key);
writeFileSync(`${file}.sig`, signature);

// The public key the app embeds, wrapped back into SPKI to verify with.
const hex = readFileSync(new URL("../../assets/update-public-key.hex", import.meta.url), "utf8").trim();
const spki = Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), Buffer.from(hex, "hex")]);
const embedded = createPublicKey({ key: spki, format: "der", type: "spki" });
if (signature.length !== 64 || !verify(null, manifest, embedded, signature)) {
  console.error("The signature does not verify against assets/update-public-key.hex: the secret and the committed key differ.");
  process.exit(1);
}
console.log(`Signed ${file}`);
