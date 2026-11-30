import { describe, expect, it } from "vitest";

import { aCamera, publishUrlsFor, CAMERA_ID, SECRET } from "../test/factories";
import { cameraFormValues, cameraSchema, registerInputOf, updateBodyOf } from "../schemas/camera-schema";
import { lockedCodes, shownAsChecked } from "./permission-lock";
import { splitPublishUrl } from "./publish-url";

describe("splitPublishUrl", () => {
  it("splits the query form into server and stream key", () => {
    expect(splitPublishUrl(publishUrlsFor().url, CAMERA_ID)).toEqual({
      server: "rtmp://media.exemplo.com.br:1935/in",
      key: `${CAMERA_ID}?user=scvc&pass=${SECRET}`,
    });
  });

  it("gives nothing when the URL does not hold the camera id", () => {
    expect(splitPublishUrl("rtmp://media.exemplo.com.br/live/abc", CAMERA_ID)).toBeNull();
  });
});

describe("cameraSchema", () => {
  it("trims and validates the name and the location", () => {
    expect(cameraSchema.safeParse({ name: "  Portaria ", location: " " }).data).toEqual({ name: "Portaria", location: "" });
    const errors = (input: { name: string; location: string }) =>
      cameraSchema.safeParse(input).error?.issues.map((issue) => issue.message);
    expect(errors({ name: "   ", location: "" })).toEqual(["Informe o nome da câmera."]);
    expect(errors({ name: "a".repeat(101), location: "" })).toEqual(["O nome pode ter até 100 caracteres."]);
    expect(errors({ name: "Porta\u0007ria", location: "" })).toEqual(["O nome tem caracteres inválidos."]);
    expect(errors({ name: "Portaria", location: "b".repeat(101) })).toEqual(["O local pode ter até 100 caracteres."]);
  });

  it("builds the register and update bodies", () => {
    expect(registerInputOf({ name: "Portaria", location: "" })).toEqual({ name: "Portaria" });
    expect(registerInputOf({ name: "Portaria", location: "Silo" })).toEqual({ name: "Portaria", location: "Silo" });
    const shown = cameraFormValues(aCamera());
    expect(updateBodyOf({ name: "Portaria", location: "Entrada da fazenda" }, shown)).toEqual({});
    expect(updateBodyOf({ name: "Portão", location: "" }, shown)).toEqual({ name: "Portão", location: null });
  });
});

describe("lockedCodes", () => {
  const implied = { "camera:watch": ["camera:read"] };

  it("locks the implied code while its source is selected, without changing the selection", () => {
    const locks = lockedCodes(implied, ["camera:watch"]);
    expect(locks.get("camera:read")).toBe("camera:watch");
    expect(shownAsChecked("camera:read", ["camera:watch"], locks)).toBe(true);
    expect(lockedCodes(implied, ["camera:read"]).size).toBe(0);
    expect(lockedCodes({}, ["camera:watch"]).size).toBe(0);
  });
});
