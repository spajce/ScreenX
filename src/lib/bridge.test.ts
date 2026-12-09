import { describe, expect, it } from "vitest";
import { AppError, call, inTauri } from "./bridge";

describe("bridge outside Tauri", () => {
  it("reports preview mode", () => {
    expect(inTauri()).toBe(false);
  });

  it("serves mock data for known commands", async () => {
    const info = await call<{ version: string }>("app_info");
    expect(info.version).toBe("0.1.0");

    const monitors = await call<Array<{ id: number }>>("monitors_list");
    expect(monitors.length).toBeGreaterThan(0);
  });

  it("filters mock history", async () => {
    const all = await call<Array<{ kind: string }>>("history_list", { query: {} });
    const videos = await call<Array<{ kind: string }>>("history_list", {
      query: { kind: "video" },
    });
    expect(videos.length).toBeGreaterThan(0);
    expect(videos.every((item) => item.kind === "video")).toBe(true);
    expect(videos.length).toBeLessThan(all.length);
  });

  it("wraps unknown commands in AppError", async () => {
    await expect(call("not_a_command")).rejects.toBeInstanceOf(AppError);
    await expect(call("not_a_command")).rejects.toMatchObject({ code: "UNKNOWN_COMMAND" });
  });
});
