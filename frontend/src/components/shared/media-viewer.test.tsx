import { act, configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { networkError } from "@/lib/api/api-error";
import { saveBlob } from "@/lib/files";
import { seriousAxeViolations } from "@/test/axe";
import { renderWithProviders } from "@/test/render";
import { gate } from "@/test/uploads";

import { MediaViewer, type MediaViewerItem } from "./media-viewer";

vi.mock("@/lib/files", async (original) => ({
  ...(await original<typeof import("@/lib/files")>()),
  saveBlob: vi.fn(),
}));
configure({ asyncUtilTimeout: 5_000 });

type VideoLoad = Extract<MediaViewerItem, { kind: "video" }>["load"];

const PLAY = { name: "Tocar vídeo (12,4 MB)" };
const file = { blob: new Blob(["mp4"], { type: "video/mp4" }), fileName: "2026-10-17-1.mp4" };
const aPhoto = (id: string): MediaViewerItem => ({ id, alt: `Retrato ${id}`, load: async () => new Blob(["jpeg"]) });
const aVideo = (load: VideoLoad = async () => file): MediaViewerItem => ({
  id: "video",
  kind: "video",
  caption: "Ana Souza · 17/10/2026 às 08:33",
  sizeBytes: 13_002_342,
  load,
});

function Viewer({ items }: { items: MediaViewerItem[] }) {
  const [index, setIndex] = useState<number | null>(0);
  return <MediaViewer items={items} index={index} onIndexChange={setIndex} onClose={() => setIndex(null)} />;
}

const viewer = async (name: string) => within(await screen.findByRole("dialog", { name }));
const player = () => document.querySelector("video");

beforeEach(() => {
  vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:media");
  vi.spyOn(URL, "revokeObjectURL").mockReturnValue(undefined);
});

describe("MediaViewer", () => {
  it("shows photos without a kind and moves between them with the buttons and the keyboard", async () => {
    renderWithProviders(<Viewer items={[aPhoto("a"), aPhoto("b")]} />);
    const first = await viewer("Foto 1 de 2");
    expect(await first.findByRole("img", { name: "Retrato a" })).toHaveAttribute("src", "blob:media");
    expect(first.getByRole("button", { name: "Foto anterior" })).toBeDisabled();
    await userEvent.click(first.getByRole("button", { name: "Próxima foto" }));
    expect(await (await viewer("Foto 2 de 2")).findByRole("img", { name: "Retrato b" })).toBeInTheDocument();
    await userEvent.keyboard("{ArrowLeft}");
    expect(await screen.findByRole("dialog", { name: "Foto 1 de 2" })).toBeInTheDocument();
  });

  it("keeps the arrow keys working at both ends, where the button that had the focus is disabled", async () => {
    renderWithProviders(<Viewer items={[aPhoto("a"), aPhoto("b"), aPhoto("c")]} />);
    const dialog = await viewer("Foto 1 de 3");
    const goesTo = async (key: string, name: string) => {
      await userEvent.keyboard(key);
      expect(await screen.findByRole("dialog", { name })).toBeInTheDocument();
    };
    act(() => dialog.getByRole("button", { name: "Próxima foto" }).focus());
    await goesTo("{ArrowRight}", "Foto 2 de 3");
    expect(dialog.getByRole("button", { name: "Próxima foto" })).toHaveFocus();
    await goesTo("{ArrowRight}", "Foto 3 de 3");
    expect(screen.getByRole("dialog")).toHaveFocus();
    await goesTo("{ArrowLeft}", "Foto 2 de 3");

    act(() => dialog.getByRole("button", { name: "Foto anterior" }).focus());
    await goesTo("{ArrowLeft}", "Foto 1 de 3");
    expect(screen.getByRole("dialog")).toHaveFocus();
    await goesTo("{ArrowRight}", "Foto 2 de 3");
  });

  it("leaves the focus on Fechar when the photo changes", async () => {
    renderWithProviders(<Viewer items={[aPhoto("a"), aPhoto("b")]} />);
    const close = (await viewer("Foto 1 de 2")).getByRole("button", { name: "Fechar" });
    act(() => close.focus());
    await userEvent.keyboard("{ArrowRight}");
    expect(await screen.findByRole("dialog", { name: "Foto 2 de 2" })).toBeInTheDocument();
    expect(close).toHaveFocus();
  });

  it("downloads a video only when asked, says how much, plays it and saves it under its name", async () => {
    const held = gate();
    const load = vi.fn<VideoLoad>(async (_, onProgress) => {
      onProgress(42);
      await held.wait;
      return file;
    });
    renderWithProviders(<Viewer items={[aVideo(load)]} />);
    const dialog = await viewer("Vídeo 1 de 1");
    expect(dialog.getByText("Ana Souza · 17/10/2026 às 08:33")).toBeInTheDocument();
    expect(dialog.getByText("O vídeo é baixado inteiro antes de tocar. Se puder, use o Wi-Fi.")).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    expect(load).not.toHaveBeenCalled();

    await userEvent.click(dialog.getByRole("button", PLAY));
    expect(await dialog.findByText("42%")).toBeInTheDocument();
    expect(dialog.getByRole("status")).toHaveTextContent("Baixando o vídeo…");
    expect(player()).toBeNull();
    held.open();
    await waitFor(() => expect(player()).toHaveAttribute("src", "blob:media"));
    expect(player()).toHaveFocus();
    expect(player()).toHaveAccessibleName("Vídeo 1 de 1");
    await userEvent.click(dialog.getByRole("button", { name: "Baixar vídeo (12,4 MB)" }));
    expect(saveBlob).toHaveBeenCalledWith(file.blob, "2026-10-17-1.mp4");
  });

  it("leaves the focus where the person took it while the video was downloading", async () => {
    const held = gate();
    renderWithProviders(
      <Viewer
        items={[
          aVideo(async () => {
            await held.wait;
            return file;
          }),
        ]}
      />,
    );
    const dialog = await viewer("Vídeo 1 de 1");
    await userEvent.click(dialog.getByRole("button", PLAY));
    const close = dialog.getByRole("button", { name: "Fechar" });
    act(() => close.focus());
    held.open();
    await waitFor(() => expect(player()).not.toBeNull());
    expect(close).toHaveFocus();
  });

  it("says why a video didn't download, and downloads it again", async () => {
    let fails = true;
    renderWithProviders(
      <Viewer
        items={[
          aVideo(async () => {
            if (fails) throw networkError();
            return file;
          }),
        ]}
      />,
    );
    const dialog = await viewer("Vídeo 1 de 1");
    await userEvent.click(dialog.getByRole("button", PLAY));
    const alert = await dialog.findByRole("alert");
    expect(alert).toHaveTextContent("Não foi possível baixar o vídeo.");
    expect(alert).toHaveTextContent("Sem conexão com o servidor. Confira a internet e tente de novo.");
    fails = false;
    await userEvent.click(dialog.getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(player()).not.toBeNull());
    expect(dialog.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("offers the file when the browser can't play it", async () => {
    renderWithProviders(<Viewer items={[aVideo()]} />);
    const dialog = await viewer("Vídeo 1 de 1");
    await userEvent.click(dialog.getByRole("button", PLAY));
    await waitFor(() => expect(player()).not.toBeNull());
    fireEvent.error(player() as HTMLVideoElement);
    expect(await dialog.findByRole("alert")).toHaveTextContent("Este navegador não consegue tocar este vídeo.");
    expect(player()).toBeNull();
    expect(dialog.getByRole("button", { name: "Baixar vídeo (12,4 MB)" })).toBeInTheDocument();
  });

  it("counts photos and videos together, names the arrows by what comes next, and leaves the video's own keys to it", async () => {
    renderWithProviders(<Viewer items={[aVideo(), aPhoto("a")]} />);
    const dialog = await viewer("1 de 2 · Vídeo");
    expect(dialog.getByRole("button", { name: "Próxima foto" })).toBeEnabled();
    await userEvent.click(dialog.getByRole("button", PLAY));
    await waitFor(() => expect(player()).not.toBeNull());
    fireEvent.keyDown(player() as HTMLVideoElement, { key: "ArrowRight" });
    expect(screen.getByRole("dialog", { name: "1 de 2 · Vídeo" })).toBeInTheDocument();
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "ArrowRight" });
    expect((await viewer("2 de 2 · Foto")).getByRole("button", { name: "Vídeo anterior" })).toBeEnabled();
  });
});
