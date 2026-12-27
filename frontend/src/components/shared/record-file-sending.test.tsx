import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { RecordFileSending } from "./record-file-sending";

const { heicTo, loadHeicTo } = vi.hoisted(() => ({ heicTo: vi.fn(), loadHeicTo: vi.fn() }));
vi.mock("@/lib/heic-loader", () => ({ loadHeicTo }));

const close = vi.fn();
const drawImage = vi.fn();
const bitmap = { width: 800, height: 600, close };

function renderSending() {
  const sendFile = vi.fn(async (file: File) => ({ alreadyThere: file.size === 0 }));
  const onSent = vi.fn();
  const onLeft = vi.fn();
  render(
    <ul>
      <RecordFileSending
        purpose="tasks_task_file"
        sendFile={sendFile}
        file={new File(["\0\0\0\x18ftypheic\0\0\0\0"], "IMG_1.HEIC", { type: "image/heic" })}
        turn
        savedIds={[]}
        wasSaved={async () => false}
        onUnfinished={() => undefined}
        onSent={onSent}
        onStopped={() => undefined}
        onLeft={onLeft}
      />
    </ul>,
  );
  return { sendFile, onSent, onLeft };
}

describe("a HEIC photo, from the file to the sending (#119)", () => {
  beforeEach(() => {
    heicTo.mockReset().mockResolvedValue(bitmap);
    loadHeicTo.mockReset().mockResolvedValue(heicTo);
    close.mockReset();
    drawImage.mockReset();
    vi.stubGlobal("createImageBitmap", vi.fn(async () => Promise.reject(new Error("the browser cannot read it"))));
    const canvas = {
      width: 0,
      height: 0,
      getContext: () => ({ fillStyle: "", fillRect: vi.fn(), drawImage }),
      toBlob: (callback: (blob: Blob | null) => void, type: string) => callback(new Blob(["jpeg"], { type })),
    };
    const create = document.createElement.bind(document);
    vi.spyOn(document, "createElement").mockImplementation((tag: string) =>
      tag === "canvas" ? (canvas as unknown as HTMLCanvasElement) : create(tag),
    );
  });

  it("offers Tentar de novo when the converter could not be downloaded, and then sends the JPEG", async () => {
    loadHeicTo.mockRejectedValueOnce(new Error("offline"));
    const { sendFile, onSent } = renderSending();

    const retry = await screen.findByRole("button", { name: "Tentar de novo o envio de IMG_1.HEIC" });
    expect(
      screen.getAllByText(
        "Não enviado. A internet está fraca e a foto não foi preparada. Tente de novo. Se não der, recarregue a página.",
      ),
    ).not.toHaveLength(0);
    expect(sendFile).not.toHaveBeenCalled();
    await userEvent.click(retry);

    await waitFor(() => expect(onSent).toHaveBeenCalledWith(false));
    expect(sendFile.mock.calls[0][0].name).toBe("IMG_1.jpg");
    expect(sendFile.mock.calls[0][0].type).toBe("image/jpeg");
  });

  it("drops the conversion when it is canceled", async () => {
    let finish: (value: typeof bitmap) => void = () => undefined;
    heicTo.mockReturnValueOnce(new Promise<typeof bitmap>((resolve) => (finish = resolve)));
    const { sendFile, onLeft } = renderSending();
    await waitFor(() => expect(heicTo).toHaveBeenCalledOnce());

    await userEvent.click(screen.getByRole("button", { name: "Cancelar envio de IMG_1.HEIC" }));
    await waitFor(() => expect(onLeft).toHaveBeenCalledWith(false));
    finish(bitmap);

    await waitFor(() => expect(close).toHaveBeenCalledOnce());
    expect(drawImage).not.toHaveBeenCalled();
    expect(sendFile).not.toHaveBeenCalled();
  });
});
