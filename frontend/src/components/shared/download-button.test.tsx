import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "sonner";

import { ApiError } from "@/lib/api/api-error";
import { API_URL } from "@/test/msw/http";

import { DownloadButton, FileDownloadLink } from "./download-button";

afterEach(() => {
  vi.restoreAllMocks();
});

describe("DownloadButton", () => {
  it("downloads through the client, saves the file with its name, and says it was saved", async () => {
    const createObjectURL = vi.fn(() => "blob:nota");
    const revokeObjectURL = vi.fn();
    Object.assign(URL, { createObjectURL, revokeObjectURL });
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => undefined);
    let finish: (value: { blob: Blob; fileName: string }) => void = () => undefined;
    const fetchFile = vi.fn(
      () =>
        new Promise<{ blob: Blob; fileName: string }>((resolve) => {
          finish = resolve;
        }),
    );
    render(<DownloadButton fetchFile={fetchFile}>Baixar XML</DownloadButton>);

    await userEvent.click(screen.getByRole("button", { name: "Baixar XML" }));

    expect(screen.getByRole("button", { name: "Baixando…" })).toBeDisabled();
    finish({ blob: new Blob(["<nfe/>"]), fileName: "nota-123.xml" });

    expect(await screen.findByRole("button", { name: "Baixar XML" })).toBeEnabled();
    expect(click).toHaveBeenCalledOnce();
    expect(click.mock.instances[0]).toHaveProperty("download", "nota-123.xml");
    expect(screen.getByRole("status")).toHaveTextContent("Arquivo baixado.");
  });

  it("shows the API's message in a toast when it fails", async () => {
    render(
      <>
        <DownloadButton
          fetchFile={() =>
            Promise.reject(new ApiError({ status: 404, code: "not_found", message: "Nota não encontrada." }))
          }
        >
          Baixar PDF
        </DownloadButton>
        <Toaster />
      </>,
    );

    await userEvent.click(screen.getByRole("button", { name: "Baixar PDF" }));

    expect(await screen.findByText("Nota não encontrada.")).toBeInTheDocument();
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });
});

describe("DownloadButton inside a bar that sizes its children", () => {
  it("is one element, so the bar sizes the button and not its hidden status", () => {
    const { container } = render(
      <div className="max-sm:*:w-full">
        <DownloadButton fetchFile={vi.fn()} className="max-sm:h-11">
          Baixar XML
        </DownloadButton>
      </div>,
    );

    const bar = container.firstElementChild;
    expect(bar?.children).toHaveLength(1);
    const wrapper = bar?.firstElementChild;
    expect(wrapper).toContainElement(screen.getByRole("button", { name: "Baixar XML" }));
    expect(wrapper).toContainElement(screen.getByRole("status"));
    expect(screen.getByRole("button", { name: "Baixar XML" })).toHaveClass("grow", "max-sm:h-11");
  });
});

describe("FileDownloadLink", () => {
  it("is a plain link to the API, styled as a button", () => {
    render(<FileDownloadLink path="/company-exports/e1/download">Baixar .zip</FileDownloadLink>);

    expect(screen.getByRole("link", { name: "Baixar .zip" })).toHaveAttribute(
      "href",
      `${API_URL}/company-exports/e1/download`,
    );
  });
});
