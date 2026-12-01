import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { EXTRA_PERMISSIONS } from "@/lib/permissions";

import { ExtraPermissionField } from "./extra-permission-field";

const WATCH = EXTRA_PERMISSIONS[0];

describe("ExtraPermissionField", () => {
  it("grants Assistir and explains the lock on Ver while checked", async () => {
    const onChange = vi.fn();
    const user = userEvent.setup();
    const { rerender } = render(<ExtraPermissionField permission={WATCH} checked={false} onChange={onChange} canGrant notConfigured={false} />);
    await user.click(screen.getByRole("checkbox", { name: "Assistir às câmeras ao vivo" }));
    expect(onChange).toHaveBeenCalledWith(true);
    expect(screen.queryByText(/fica marcado e não pode ser desmarcado/)).not.toBeInTheDocument();
    rerender(<ExtraPermissionField permission={WATCH} checked onChange={onChange} canGrant notConfigured={false} />);
    expect(screen.getByRole("checkbox", { name: "Assistir às câmeras ao vivo" })).toHaveAccessibleDescription(
      /Com Assistir marcado, Ver em Câmeras fica marcado e não pode ser desmarcado\./,
    );
  });

  it("shows the badge only when the video server is not configured", () => {
    const { rerender } = render(<ExtraPermissionField permission={WATCH} checked={false} onChange={() => undefined} canGrant notConfigured />);
    expect(screen.getByText("Ainda não ligadas")).toBeInTheDocument();
    expect(screen.getByText(/O servidor de vídeo ainda não foi configurado\. Você já pode dar estas permissões/)).toBeInTheDocument();
    rerender(<ExtraPermissionField permission={WATCH} checked={false} onChange={() => undefined} canGrant notConfigured={false} />);
    expect(screen.queryByText("Ainda não ligadas")).not.toBeInTheDocument();
  });

  it("cannot be granted by an editor who does not hold it", async () => {
    const onChange = vi.fn();
    const user = userEvent.setup();
    render(<ExtraPermissionField permission={WATCH} checked={false} onChange={onChange} canGrant={false} notConfigured={false} />);
    const box = screen.getByRole("checkbox", { name: "Assistir às câmeras ao vivo" });
    expect(box).toHaveAttribute("aria-disabled", "true");
    await user.click(box);
    expect(onChange).not.toHaveBeenCalled();
    expect(screen.getByText("Você só pode liberar permissões que você mesmo tem.")).toBeInTheDocument();
  });
});
