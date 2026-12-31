import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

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
});
