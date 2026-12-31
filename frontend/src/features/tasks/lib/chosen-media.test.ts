import { describe, expect, it } from "vitest";

import { endSharedSession } from "@/lib/active-company";
import { fileOf } from "@/test/uploads";

import { chosenMedia, mediaName, reducedMedia } from "./chosen-media";
import { filesToSend, forgetFilesToSend, keepFilesToSend } from "./files-to-send";

const photo = () => fileOf(20, "IMG_1.png", "image/png");
const video = () => fileOf(30, "MOV_1.mp4", "video/mp4");
const names = (files: Parameters<typeof mediaName>[0][]) => files.map(mediaName);

describe("chosenMedia", () => {
  it("numbers each kind apart, after the saved ones, and never repeats a number still in the list", () => {
    const first = chosenMedia([photo(), video(), photo(), fileOf(5, "nota.txt", "text/plain")], []);
    expect(names(first)).toEqual(["Foto 1", "Vídeo 1", "Foto 2", "Arquivo 1"]);
    expect(names(chosenMedia([photo(), video()], first.slice(1)))).toEqual(["Foto 3", "Vídeo 2"]);
    expect(names(chosenMedia([photo(), video()], [], [{ kind: "photo" }, { kind: "photo" }]))).toEqual([
      "Foto 3",
      "Vídeo 1",
    ]);
  });
});

describe("a chosen video", () => {
  const PLACE = "+12.3456-065.4321/";
  const box = (type: string, content: string) => `${String.fromCharCode(0, 0, 0, 8 + content.length)}${type}${content}`;
  const prepared = async (content: string) => {
    const [chosen] = chosenMedia([new File([content], "MOV_1.mov", { type: "video/quicktime" })], []);
    expect([chosen.view.status, chosen.reduced]).toEqual(["preparing", false]);
    return reducedMedia(chosen, new AbortController().signal);
  };

  it("is ready without the place where it was filmed, with the same size", async () => {
    const content = box("moov", box("udta", PLACE));
    const { file, reduced, view } = await prepared(content);
    expect([view.status, reduced, file.size]).toEqual(["waiting", true, content.length]);
    expect(await file.text()).not.toContain(PLACE);
  });

  it("is refused when its movie can't be read", async () => {
    const { reduced, view } = await prepared(box("moov", `cortado${PLACE}`));
    expect([view.status, reduced]).toEqual(["refused", false]);
    expect(view.message).toBe("Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM).");
  });
});

describe("the files kept for an observation", () => {
  it("are only that observation's, and end with the session", () => {
    keepFilesToSend("o1", chosenMedia([photo()], []));
    expect(names(filesToSend("o1"))).toEqual(["Foto 1"]);
    expect(filesToSend("o2")).toEqual([]);
    endSharedSession();
    expect(filesToSend("o1")).toEqual([]);

    keepFilesToSend("o1", chosenMedia([video()], []));
    expect(filesToSend("o1")).toHaveLength(1);
    forgetFilesToSend("o1");
    expect(filesToSend("o1")).toEqual([]);
  });
});
