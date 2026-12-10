import { describe, expect, it } from "vitest";
import { router } from "./index";

describe("application routes", () => {
  it("uses Vue Router for current and future navigation", () => {
    const routes = router.getRoutes();
    expect(routes.map((route) => route.name)).toEqual(
      expect.arrayContaining(["tools", "engines", "runs", "confirm", "settings", "skills", "usage"]),
    );
    expect(routes.find((route) => route.name === "tools")?.path).toBe("/tools");
    expect(router.resolve("/llama").name).toBe("engines");
  });
});
