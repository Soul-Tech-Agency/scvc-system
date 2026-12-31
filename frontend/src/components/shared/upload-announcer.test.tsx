import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { plainView, type UploadRowStatus } from "@/lib/upload-view";

import { UploadAnnouncer } from "./upload-announcer";

const uploads = (...statuses: UploadRowStatus[]) =>
  statuses.map((status, key) => ({ key, name: `nota-${key}.pdf`, view: plainView(status, 10) }));

describe("UploadAnnouncer", () => {
  it.each([
    ["1 de 1 arquivo enviado.", uploads("sending"), uploads("done")],
    ["1 de 2 arquivos enviados.", uploads("sending", "sending"), uploads("done", "sending")],
  ])("says %s", (spoken, before, after) => {
    const { rerender } = render(<UploadAnnouncer uploads={before} />);
    rerender(<UploadAnnouncer uploads={after} />);

    expect(screen.getByRole("status")).toHaveTextContent(spoken);
  });

  it("says once that the list waits after too many files, however often it asks again", () => {
    const asking = uploads("checking");
    const waiting = { ...plainView("waiting", 10, UPLOAD_TEXTS.tooManyOpens), retryFrom: 60_000 };
    const held = [{ ...asking[0], view: waiting }];
    const { rerender } = render(<UploadAnnouncer uploads={asking} />);
    expect(screen.getByRole("status")).toBeEmptyDOMElement();

    for (const now of [held, asking, held]) {
      rerender(<UploadAnnouncer uploads={now} />);
      expect(screen.getByRole("status")).toHaveTextContent(UPLOAD_TEXTS.tooManyOpens);
    }
    expect(screen.getByRole("alert")).toBeEmptyDOMElement();
  });
});
