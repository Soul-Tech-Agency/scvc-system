import { describe, expect, it, vi } from "vitest";

import { withoutPlace } from "./video-place";

type Make = (type: string, ...content: Buffer[]) => Buffer;

const bytes = (text: string) => Buffer.from(text, "latin1");

const box: Make = (type, ...content) => {
  const header = Buffer.alloc(8);
  header.writeUInt32BE(8 + Buffer.concat(content).length);
  header.write(type, 4, "latin1");
  return Buffer.concat([header, ...content]);
};

const longBox: Make = (type, ...content) => {
  const header = Buffer.alloc(16);
  header.writeUInt32BE(1);
  header.write(type, 4, "latin1");
  header.writeBigUInt64BE(BigInt(16 + Buffer.concat(content).length), 8);
  return Buffer.concat([header, ...content]);
};

const upToTheEnd = (last: Buffer) => {
  last.writeUInt32BE(0);
  return last;
};

const PLACE = box("\xa9xyz", bytes("+12.3456-065.4321/"));
const START = box("ftyp", bytes("isom"));
const PICTURES = box("mdat", bytes(`moov udta meta ${"x".repeat(2_000)}`));

const place = (type: string, isErased: boolean, make: Make = box) =>
  isErased ? make("free", Buffer.alloc(PLACE.length)) : make(type, PLACE);

const movie = (isErased: boolean, make: Make = box) =>
  make(
    "moov",
    box("mvhd", bytes("udta")),
    place("udta", isErased, make),
    box("trak", box("tkhd", bytes("meta")), place("udta", isErased), place("meta", isErased, make), box("mdia")),
    place("meta", isErased),
  );

const fileOf = (...parts: Buffer[]) => new File([Buffer.concat(parts)], "IMG_1.MOV", { type: "video/quicktime" });
const contentOf = async (file: File) => Buffer.from(await file.arrayBuffer()).toString("latin1");

describe("withoutPlace", () => {
  it.each<[string, (isErased: boolean) => Buffer[]]>([
    ["before the pictures", (isErased) => [START, movie(isErased), PICTURES]],
    ["after the pictures", (isErased) => [START, box("wide"), PICTURES, movie(isErased)]],
    ["last, up to the end of the file", (isErased) => [START, PICTURES, upToTheEnd(movie(isErased))]],
    ["written with 64-bit sizes", (isErased) => [START, longBox("mdat", PICTURES), movie(isErased, longBox)]],
    ["not the only one with a place", (isErased) => [START, movie(isErased), PICTURES, place("meta", isErased)]],
  ])("erases the place when the movie is %s, and changes no other byte", async (_, video) => {
    const file = fileOf(...video(false));
    const sent = await withoutPlace(file);
    expect([sent.name, sent.type, sent.size]).toEqual([file.name, file.type, file.size]);
    expect(await contentOf(sent)).toBe(Buffer.concat(video(true)).toString("latin1"));
  });

  it("reads only the headers and the movie, never the pictures", async () => {
    const read = vi.spyOn(Blob.prototype, "arrayBuffer");
    await withoutPlace(fileOf(START, PICTURES, movie(false)));
    expect(read.mock.contexts.map((each) => (each as Blob).size)).toEqual([16, 16, 16, movie(false).length]);
  });

  it.each([
    ["with no movie", [START, PICTURES]],
    ["cut before the movie", [START, PICTURES.subarray(0, 40)]],
    ["of another format", [Buffer.from("1a45dfa3a34286810142f7810142f281", "hex"), bytes("LOCATION")]],
    ["smaller than a box", [bytes("moov")]],
  ])("keeps as it is a file %s", async (_, parts) => {
    const file = fileOf(...parts);
    expect(await withoutPlace(file)).toBe(file);
  });

  it.each([
    ["is cut", movie(false).subarray(0, 60)],
    ["has a box larger than itself", box("moov", box("udta", PLACE).subarray(0, 20))],
    ["has a box smaller than its header", box("moov", Buffer.from("00000004", "hex"), bytes("udta"), PLACE)],
    ["has a 64-bit box with no size", box("moov", longBox("udta", PLACE).subarray(0, 12))],
  ])("refuses a video whose movie %s", async (_, broken) => {
    await expect(withoutPlace(fileOf(START, broken))).rejects.toThrow("unreadable video");
  });
});
