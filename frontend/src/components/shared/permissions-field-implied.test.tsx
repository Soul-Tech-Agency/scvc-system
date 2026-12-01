import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { renderWithProviders } from "@/test/render";

import { PermissionsField } from "./permissions-field";

const CATALOG = ["partner:read", "camera:read", "camera:create", "camera:update", "camera:delete", "camera:watch"];
const IMPLIED = { "camera:watch": ["camera:read"] };
const CAMERA_CODES = CATALOG.filter((code) => code.startsWith("camera:"));

function Harness({
  initial = [],
  onChange = vi.fn(),
  implied = IMPLIED,
  notConfigured = [],
  grantable = "all",
  exclude,
}: {
  initial?: string[];
  onChange?: (value: string[]) => void;
  implied?: Record<string, string[]>;
  notConfigured?: string[];
  grantable?: string[] | "all";
  exclude?: string[];
}) {
  const [value, setValue] = useState(initial);
  return (
    <PermissionsField
      catalog={CATALOG}
      implied={implied}
      notConfigured={notConfigured}
      grantable={grantable}
      excludeResources={exclude}
      value={value}
      onChange={(next) => {
        setValue(next);
        onChange(next);
      }}
    />
  );
}

const watch = () => screen.getByRole("checkbox", { name: "Assistir às câmeras ao vivo" });
const viewCameras = () => screen.getByRole("checkbox", { name: "Ver Câmeras" });

describe("PermissionsField with implied permissions", () => {
  it("locks Ver while Assistir is checked, from the implied map, and sends only the checked codes", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithProviders(<Harness onChange={onChange} />);

    expect(viewCameras()).not.toBeChecked();
    await user.click(watch());
    expect(onChange).toHaveBeenLastCalledWith(["camera:watch"]);
    expect(viewCameras()).toBeChecked();
    expect(viewCameras()).toHaveAttribute("aria-disabled", "true");
    expect(watch()).toHaveAccessibleDescription(/Com Assistir marcado, Ver em Câmeras fica marcado e não pode ser desmarcado\./);

    await user.hover(viewCameras());
    expect(await screen.findByRole("tooltip")).toHaveTextContent("Incluído em «Assistir às câmeras ao vivo».");

    await user.click(viewCameras());
    expect(onChange).toHaveBeenLastCalledWith(["camera:watch"]);

    await user.click(watch());
    expect(onChange).toHaveBeenLastCalledWith([]);
    expect(viewCameras()).not.toBeChecked();
    expect(viewCameras()).not.toHaveAttribute("aria-disabled");
  });

  it("shows Ver with its own value again when Assistir is unchecked", async () => {
    const user = userEvent.setup();
    renderWithProviders(<Harness initial={["camera:read", "camera:watch"]} />);

    await user.click(watch());
    expect(viewCameras()).toBeChecked();
    expect(viewCameras()).not.toHaveAttribute("aria-disabled");
  });

  it("does not lock without an implied map", async () => {
    const user = userEvent.setup();
    renderWithProviders(<Harness implied={{}} />);

    await user.click(watch());
    expect(viewCameras()).not.toBeChecked();
  });

  it("marks and clears the row of Câmeras with Assistir included", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithProviders(<Harness onChange={onChange} />);

    await user.click(screen.getByRole("checkbox", { name: "Marcar linha Câmeras" }));
    expect(onChange).toHaveBeenLastCalledWith(CAMERA_CODES.filter((code) => code !== "camera:read"));
    expect(viewCameras()).toBeChecked();
    await user.click(screen.getByRole("button", { name: "Limpar" }));
    expect(onChange).toHaveBeenLastCalledWith([]);
  });

  it("clears a row shown fully checked through the lock, without adding the implied code", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithProviders(
      <Harness initial={["camera:create", "camera:update", "camera:delete", "camera:watch"]} onChange={onChange} />,
    );

    const row = screen.getByRole("checkbox", { name: "Marcar linha Câmeras" });
    expect(row).toBeChecked();
    await user.click(row);
    expect(onChange).toHaveBeenLastCalledWith([]);
    expect(viewCameras()).not.toBeChecked();
  });

  it("decides the column Ver with the locked cell and never adds the implied code", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    const { unmount } = renderWithProviders(<Harness initial={["partner:read", "camera:watch"]} onChange={onChange} />);

    await user.click(screen.getByRole("button", { name: "Marcar coluna Ver" }));
    expect(onChange).toHaveBeenLastCalledWith(["camera:watch"]);
    unmount();

    renderWithProviders(<Harness initial={["camera:watch"]} onChange={onChange} />);
    await user.click(screen.getByRole("button", { name: "Marcar coluna Ver" }));
    expect(onChange).toHaveBeenLastCalledWith(["partner:read", "camera:watch"]);
  });

  it("shows the badge only for the codes in not_configured", () => {
    const { unmount } = renderWithProviders(<Harness notConfigured={CAMERA_CODES} />);
    expect(screen.getAllByText("Ainda não ligadas")).toHaveLength(2);
    expect(screen.getAllByText(/O servidor de vídeo ainda não foi configurado\./)).toHaveLength(2);
    unmount();

    renderWithProviders(<Harness />);
    expect(screen.queryByText("Ainda não ligadas")).not.toBeInTheDocument();
  });

  it("does not let an editor grant Assistir without holding it", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithProviders(<Harness grantable={["camera:read"]} onChange={onChange} />);

    expect(watch()).toHaveAttribute("aria-disabled", "true");
    await user.click(watch());
    expect(onChange).not.toHaveBeenCalled();
  });

  it("never shows the cameras nor Assistir when the resource is excluded", () => {
    renderWithProviders(<Harness exclude={["camera"]} />);

    expect(screen.queryByRole("checkbox", { name: "Assistir às câmeras ao vivo" })).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Ver Câmeras" })).not.toBeInTheDocument();
  });

  it("puts Assistir under the one separator, above the footer's owner-granted fields", () => {
    const { container } = renderWithProviders(
      <PermissionsField catalog={CATALOG} value={[]} onChange={vi.fn()} footer={<p>Usar conta de outra companhia</p>} />,
    );

    const separators = container.querySelectorAll("[data-slot='separator']");
    expect(separators).toHaveLength(1);
    const footer = screen.getByText("Usar conta de outra companhia");
    expect(separators[0].compareDocumentPosition(watch()) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(watch().compareDocumentPosition(footer) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });
});
