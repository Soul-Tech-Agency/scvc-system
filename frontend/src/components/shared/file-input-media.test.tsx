import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { setCoarsePointer } from "@/test/match-media";

import { FileInput, chooseMedia, type MultipleFileInputProps } from "./file-input";

const MESSAGES = {
  photoLimit: "Esta observação já tem 10 fotos.",
  videoLimit: "Esta observação já tem 3 vídeos.",
  photoOverflow: "Só cabem 10 fotos por observação. As primeiras foram adicionadas.",
  videoOverflow: "Só cabem 3 vídeos por observação. Os primeiros foram adicionados.",
};

function photo(name: string) {
  return new File(["p"], name, { type: "image/jpeg" });
}

function video(name: string) {
  return new File(["v"], name, { type: "video/mp4" });
}

function renderMedia(props: Partial<MultipleFileInputProps> = {}) {
  const onFiles = vi.fn();
  render(
    <FileInput
      multiple
      maxPhotos={10}
      maxVideos={3}
      existing={{ photos: 0, videos: 0 }}
      onFiles={onFiles}
      messages={MESSAGES}
      {...props}
    />,
  );
  return onFiles;
}

describe("FileInput, the multiple variant (6.17)", () => {
  it("offers one button on a computer, without the camera", async () => {
    const onFiles = renderMedia();

    const group = screen.getByRole("group", { name: "Adicionar fotos e vídeos" });
    const input = within(group).getByLabelText("Escolher arquivos");
    expect(input).toHaveAttribute("multiple");
    expect(input).not.toHaveAttribute("capture");
    expect(input.getAttribute("accept")).toBe(
      "image/jpeg,image/png,image/webp,image/heic,image/heif,.heic,.heif,video/mp4,video/quicktime,video/webm",
    );

    await userEvent.upload(input, [photo("a.jpg"), video("b.mp4")]);

    expect(onFiles).toHaveBeenCalledWith([expect.any(File), expect.any(File)]);
    expect(screen.getByRole("status")).toHaveTextContent("2 arquivos adicionados.");
  });

  it("offers the camera, the video, and the gallery on a phone, through the system picker", () => {
    setCoarsePointer(true);
    renderMedia();

    const take = screen.getByLabelText("Tirar foto");
    expect(take).toHaveAttribute("accept", "image/*");
    expect(take).toHaveAttribute("capture", "environment");
    expect(take).not.toHaveAttribute("multiple");
    const record = screen.getByLabelText("Gravar vídeo");
    expect(record).toHaveAttribute("accept", "video/*");
    expect(record).toHaveAttribute("capture", "environment");
    const gallery = screen.getByLabelText("Escolher da galeria");
    expect(gallery).toHaveAttribute("accept", "image/*,video/*");
    expect(gallery).toHaveAttribute("multiple");
    expect(gallery).not.toHaveAttribute("capture");
  });

  it("disables the kind that reached its limit and says why", () => {
    setCoarsePointer(true);
    renderMedia({ existing: { photos: 10, videos: 1 } });

    expect(screen.getByLabelText("Tirar foto")).toBeDisabled();
    expect(screen.getByLabelText("Gravar vídeo")).toBeEnabled();
    expect(screen.getByLabelText("Escolher da galeria")).toHaveAttribute("accept", "video/*");
    expect(screen.getByText("Esta observação já tem 10 fotos.")).toBeInTheDocument();
    expect(screen.queryByText("Esta observação já tem 3 vídeos.")).not.toBeInTheDocument();
  });

  it("keeps the first files that fit and says so", async () => {
    const onFiles = renderMedia({ existing: { photos: 9, videos: 0 } });

    await userEvent.upload(screen.getByLabelText("Escolher arquivos"), [photo("a.jpg"), photo("b.jpg")]);

    expect(onFiles).toHaveBeenCalledWith([expect.objectContaining({ name: "a.jpg" })]);
    expect(screen.getByText(MESSAGES.photoOverflow)).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("1 arquivo adicionado.");
  });

  it("disables everything when nothing fits", () => {
    renderMedia({ existing: { photos: 10, videos: 3 } });

    expect(screen.getByLabelText("Escolher arquivos")).toBeDisabled();
    expect(screen.getByText(MESSAGES.photoLimit)).toBeInTheDocument();
    expect(screen.getByText(MESSAGES.videoLimit)).toBeInTheDocument();
  });

  it("hands up a file of another type so the screen can refuse it", () => {
    const result = chooseMedia([new File(["x"], "a.gif", { type: "image/gif" }), video("v.mp4")], {
      photos: 0,
      videos: 1,
    });

    expect(result.kept.map((file) => file.name)).toEqual(["a.gif", "v.mp4"]);
    expect(result).toMatchObject({ photoOverflow: false, videoOverflow: false });
  });
});
