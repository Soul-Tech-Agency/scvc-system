import { HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { OBSERVATION_ID, anAttachment } from "../test/factories";
import { fetchVideo } from "./attachments";

const video = anAttachment({ kind: "video", content_type: "video/mp4", size_bytes: 8 });
const { signal } = new AbortController();

function serveVideo(body: ReadableStream | string) {
  server.use(
    http.get("/observations/{id}/attachments/{attachment_id}", ({ response }) =>
      response.untyped(
        new HttpResponse(body, {
          headers: { "Content-Type": "video/mp4", "Content-Disposition": 'inline; filename="2026-10-17-1.mp4"' },
        }),
      ),
    ),
  );
}

describe("fetchVideo", () => {
  it("brings the whole file with its name, telling how much has arrived", async () => {
    serveVideo("12345678");
    const onProgress = vi.fn();
    const { blob, fileName } = await fetchVideo(OBSERVATION_ID, video, signal, onProgress);
    expect([blob.size, blob.type, fileName]).toEqual([8, "video/mp4", "2026-10-17-1.mp4"]);
    expect(onProgress).toHaveBeenLastCalledWith(100);
  });

  it("says that the connection was lost when the file stops halfway", async () => {
    const half = new ReadableStream({
      start: (controller) => controller.enqueue(new TextEncoder().encode("1234")),
      pull: (controller) => controller.error(new Error("cut")),
    });
    serveVideo(half);
    await expect(fetchVideo(OBSERVATION_ID, video, signal, () => undefined)).rejects.toMatchObject({
      message: "Sem conexão com o servidor. Confira a internet e tente de novo.",
    });
  });
});
