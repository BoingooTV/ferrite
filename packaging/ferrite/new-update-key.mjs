#!/usr/bin/env node
// Makes Ferrite's update signing key, once. Run it yourself:
//
//   node packaging/ferrite/new-update-key.mjs
//
// It writes the public half to assets/update-public-key.hex (commit that),
// stores the private half as the GitHub secret FERRITE_UPDATE_SIGNING_KEY
// through `gh secret set` (piped, never printed), and keeps a backup copy in
// ~/.ferrite/update-signing-key.txt. Lose the key and installed copies can
// no longer update; leak it and anyone can ship them an update.

import { generateKeyPairSync } from "node:crypto";
import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync, existsSync } from "node:fs";
import { homedir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const backup = join(homedir(), ".ferrite", "update-signing-key.txt");
if (existsSync(backup) && !process.argv.includes("--replace")) {
  console.error(`A key already exists at ${backup}. Pass --replace to make a new one;`);
  console.error("copies that trust the old key will then refuse updates signed by the new one.");
  process.exit(1);
}

const { publicKey, privateKey } = generateKeyPairSync("ed25519");
// The raw 32-byte public key is the last 32 bytes of its SPKI encoding.
const raw = publicKey.export({ format: "der", type: "spki" }).subarray(-32);
const secret = privateKey.export({ format: "der", type: "pkcs8" }).toString("base64");

writeFileSync(join(root, "assets", "update-public-key.hex"), raw.toString("hex") + "\n");
mkdirSync(dirname(backup), { recursive: true });
writeFileSync(backup, secret + "\n", { mode: 0o600 });
console.log("Public key written to assets/update-public-key.hex");
console.log(`Private key backed up to ${backup}`);

try {
  execFileSync("gh", ["secret", "set", "FERRITE_UPDATE_SIGNING_KEY", "--repo", "BoingooTV/ferrite"], { input: secret, stdio: ["pipe", "inherit", "inherit"], cwd: root });
  console.log("Stored as the GitHub secret FERRITE_UPDATE_SIGNING_KEY");
} catch {
  console.error("Could not run `gh secret set`. Set FERRITE_UPDATE_SIGNING_KEY by hand from the backup file.");
}
