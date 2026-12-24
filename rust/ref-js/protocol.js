"use strict";
const crypto = require("crypto");

const APP_VERSION = "2.1.12";
const TOKEN_SECRET = "185Hcomic3PAPP7R";
const DECRYPT_SECRETS = ["185Hcomic3PAPP7R", "18comicAPPContent"];
const HOST_KEY_SEED = "diosfjckwpqpdfjkvnqQjsik";

function md5Hex(input) {
  return crypto.createHash("md5").update(String(input), "utf8").digest("hex");
}

/**
 * Verbatim from main.4bc249e2.js module 4999:
 * tokenparam = ts + "," + "2.1.12"
 */
function buildTokenparam(ts) {
  return String(Math.trunc(ts)) + "," + APP_VERSION;
}

/**
 * Verbatim from main.4bc249e2.js module 4999:
 * token = md5(String(ts) + "185Hcomic3PAPP7R")
 */
function buildToken(ts) {
  return md5Hex(String(Math.trunc(ts)) + TOKEN_SECRET);
}

/**
 * Verbatim from main.4bc249e2.js module 5412 (function x):
 * Computes horizontal strip count for (aid, pageStem).
 */
function sliceCount(aid, pageStem) {
  const aidNum = Math.trunc(aid);
  if (aidNum < 268850) {
    return 10;
  }
  const digest = md5Hex(String(aidNum) + String(pageStem));
  let r = digest.charCodeAt(digest.length - 1);
  if (aidNum >= 268850 && aidNum <= 421925) {
    r = r % 10;
  } else if (aidNum >= 421926) {
    r = r % 8;
  }
  return (r + 1) * 2;
}

/**
 * Verbatim from main.4bc249e2.js (function x):
 * Determines whether image URL requires unscrambling.
 */
function needsUnscramble(imageUrl, aid, scrambleId) {
  const lower = String(imageUrl).toLowerCase();
  if (lower.includes(".gif")) {
    return false;
  }
  return Math.trunc(aid) >= Math.trunc(scrambleId);
}

/**
 * Verbatim from 7522.4bc93c23.chunk.js:
 * Extracts page stem from image URL before image extension.
 */
function extractPageStem(imageUrl, fallbackPage) {
  const withoutQuery = String(imageUrl).split(/[?#]/)[0];
  const parts = withoutQuery.split("/");
  const fileName = parts[parts.length - 1] || "";
  const dotIdx = fileName.lastIndexOf(".");
  if (dotIdx > 0) {
    const stem = fileName.slice(0, dotIdx);
    const ext = fileName.slice(dotIdx + 1).toLowerCase();
    if (ext === "webp" || ext === "jpg" || ext === "jpeg" || ext === "png") {
      return stem;
    }
  }
  return String(fallbackPage);
}

/**
 * Verbatim from main.4bc249e2.js (function x):
 * Returns JSON string of strip mappings [{src_y, dst_y, height}].
 */
function computeStripPlanJson(imgHeight, numSlices) {
  const h = Math.trunc(imgHeight);
  const t = Math.trunc(numSlices);
  if (h <= 0 || t <= 1 || h < t) {
    return JSON.stringify([{ src_y: 0, dst_y: 0, height: Math.max(0, h) }]);
  }
  const rem = h % t;
  const baseH = Math.floor(h / t);
  const out = [];
  for (let i = 0; i < t; i++) {
    let sliceH = baseH;
    let dstY = baseH * i;
    const srcY = h - baseH * (i + 1) - rem;
    if (i === 0) {
      sliceH += rem;
    } else {
      dstY += rem;
    }
    out.push({ src_y: srcY, dst_y: dstY, height: sliceH });
  }
  return JSON.stringify(out);
}

/**
 * Verbatim from main.4bc249e2.js (function E):
 * Decrypts AES-256-ECB Base64 host payload using md5(HOST_KEY_SEED).
 */
function decryptHostPayloadText(ciphertextB64) {
  const key = md5Hex(HOST_KEY_SEED);
  const cleaned = String(ciphertextB64).replace(/\s+/g, "");
  const decipher = crypto.createDecipheriv("aes-256-ecb", Buffer.from(key, "utf8"), null);
  let out = decipher.update(cleaned, "base64", "utf8");
  out += decipher.final("utf8");
  return out;
}

module.exports = {
  buildTokenparam,
  buildToken,
  sliceCount,
  needsUnscramble,
  extractPageStem,
  computeStripPlanJson,
  decryptHostPayloadText,
};
