import { readFileSync } from "node:fs";

// The Cursor SDK accepts base64 image bytes, not a local filename.
export function plannerMessage(prompt, imagePath) {
  return imagePath
    ? { text: prompt, images: [{ data: readFileSync(imagePath).toString("base64"), mimeType: "image/jpeg" }] }
    : prompt;
}
