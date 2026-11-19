import { expect, test, vi } from "vitest";

const native = vi.hoisted(() => ({
  width: vi.fn(async (_width: number | null, _travel: boolean, _revision: number | null) => {}),
  hidden: vi.fn(async (_hidden: boolean) => {}),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    sidebarSetWidth: native.width,
    sidebarSetHidden: native.hidden,
    settingSet: vi.fn(async () => ({ operation_id: null, accepted: true })),
    settingGet: vi.fn(async () => null),
  });
});

const sidebar = await import("../sidebar-mode.svelte");

test("Zeus defaults to top-only browsing but keeps settings, Work and explicit tool panels reachable", () => {
  sidebar.enableZeusPersistentRail();
  expect(sidebar.zeusTopOnly()).toBe(true);
  expect(sidebar.sidebarMode()).toBe("hidden");
  expect(sidebar.isHidden()).toBe(true);
  expect(native.hidden).toHaveBeenLastCalledWith(true);

  // The same native sidebar is shown only while an explicitly opened tool
  // occupies its panel. Closing it restores the page's horizontal space.
  sidebar.setPanelExtent(336);
  expect(sidebar.sidebarMode()).toBe("compact");
  expect(sidebar.isHidden()).toBe(false);
  expect(native.hidden).toHaveBeenLastCalledWith(false);
  sidebar.setPanelExtent(0);
  expect(sidebar.sidebarMode()).toBe("hidden");
  expect(sidebar.isHidden()).toBe(true);

  // Internal Settings needs its existing labeled sections for now.
  sidebar.setZeusSettingsExpanded(true);
  expect(sidebar.sidebarMode()).toBe("default");
  expect(sidebar.isHidden()).toBe(false);
  sidebar.setZeusSettingsExpanded(false);
  expect(sidebar.sidebarMode()).toBe("hidden");

  // Work holds its own compact contextual rail without edge-hover navigation.
  sidebar.holdShown(true);
  expect(sidebar.isHidden()).toBe(false);
  sidebar.holdShown(false);
  expect(sidebar.isHidden()).toBe(true);

  sidebar.toggleMode();
  expect(sidebar.sidebarMode()).toBe("hidden");
});
