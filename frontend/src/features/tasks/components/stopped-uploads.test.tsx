import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { LiveUploads } from "@/lib/api/upload-paths";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { plainView } from "@/lib/upload-view";
import { PART_SIZE, aLiveUpload } from "@/test/msw/uploads";
import { fileOf } from "@/test/uploads";

import { chosenMedia, type ChosenMedia } from "../lib/chosen-media";
import { StoppedUploads } from "./stopped-uploads";

const MB = PART_SIZE;
const NOTHING = "Não há envio parado para cancelar. O espaço volta em alguns minutos.";
const [chosen, other] = chosenMedia([fileOf(20, "a.jpg", "image/jpeg"), fileOf(20, "b.jpg", "image/jpeg")], []);
const refused: ChosenMedia = {
  ...chosen,
  view: { ...plainView("failed", 20 * MB, "Sem espaço."), hint: UPLOAD_TEXTS.budgetHint },
};
const own: ChosenMedia = { ...other, view: { ...plainView("interrupted", 60 * MB), uploadId: "own" } };

function show(data: LiveUploads["data"], elsewhere: number, items = [refused]) {
  const held_bytes = data.reduce((sum, { size_bytes }) => sum + size_bytes, 0);
  const live = { data, meta: { held_bytes, held_elsewhere_bytes: elsewhere, limit_bytes: 100 * MB } };
  const onCancel = vi.fn(async () => undefined);
  render(<StoppedUploads items={items} live={live} onCancel={onCancel} onCanceled={() => undefined} />);
  return onCancel;
}

describe("StoppedUploads", () => {
  it("cancels the only one that stopped, in the singular", async () => {
    const onCancel = show([aLiveUpload(), aLiveUpload({ id: "attaching", state: "claimed", size_bytes: MB })], 0);
    expect(screen.getByText("1 envio que não terminou ocupa 60,0 MB dos seus 100 MB.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar o envio parado" }));
    const question = await screen.findByRole("alertdialog", { name: "Cancelar o envio parado?" });
    expect(question).toHaveAccessibleDescription(/^O que já foi enviado dele será descartado e o arquivo não será anexado\./);
    await userEvent.click(screen.getByRole("button", { name: "Cancelar o envio" }));
    expect(onCancel).toHaveBeenCalledExactlyOnceWith(["left-1"]);
  });

  it.each<[string, LiveUploads["data"], number, ChosenMedia[], string | null]>([
    ["that the room comes back when nothing is listed", [], 0, [refused], NOTHING],
    ["nothing when the room is in another company", [], 100 * MB, [refused], null],
    ["nothing when canceling here wouldn't be enough", [aLiveUpload({ size_bytes: 10 * MB })], 90 * MB, [refused], null],
    ["nothing when the only one is being attached", [aLiveUpload({ state: "claimed" })], 0, [refused], null],
    ["nothing when the only one is of this page", [aLiveUpload({ id: "own" })], 0, [refused, own], null],
    ["nothing when no file was refused for lack of room", [aLiveUpload()], 0, [own], null],
  ])("says %s", (_, data, elsewhere, items, text) => {
    show(data, elsewhere, items);
    if (text) expect(screen.getByRole("alert")).toHaveTextContent(text);
    else expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
});
