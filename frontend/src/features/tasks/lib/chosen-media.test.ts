import { describe, expect, it } from "vitest";

import { endSharedSession } from "@/lib/active-company";
import { fileOf } from "@/test/uploads";

import { chosenMedia, mediaName } from "./chosen-media";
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
