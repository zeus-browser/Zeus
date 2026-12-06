import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { emitNativeEvent } from "$shared/testing/native-events";
import { tabFixture, revision, spaceFixture } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import { surface } from "$domain/surface";
import Shell from "../Shell.svelte";

const native = vi.hoisted(() => ({
  activate: vi.fn(async (_id: string) => ({ accepted: true, operation_id: null })),
  openUrl: vi.fn(async (_url: string, _newTab: boolean) => ({
    accepted: true,
    operation_id: null,
  })),
  toolsMenu: vi.fn(async (_x: number | null, _y: number | null) => true),
  profileMenu: vi.fn(async (_x: number | null, _y: number | null) => true),
}));

vi.mock("../WorkWorkspace.svelte", async () => await import("./StageStub.svelte"));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    pagePermissionCardHost: async () => {},
    runCommand: async (id) => {
      emitNativeEvent("uiCommand", id);
      return { accepted: true, operation_id: null };
    },
    tabsBootstrap: async () => {},
    tabsActivate: native.activate,
    browserOpenUrl: native.openUrl,
    sidebarSetHidden: async () => {},
    sidebarSetWidth: async () => {},
    toolsMenuPopup: native.toolsMenu,
    profileMenuPopup: native.profileMenu,
  });
});
afterEach(() => {
  surface.dispose();
  tabs.dispose();
  vi.clearAllMocks();
});

test("the permanent top tabstrip selects a native tab without a left sidebar", async () => {
  await page.viewport(900, 640);
  await surface.init();
  await tabs.init();
  const all = ["a", "b", "e1", "e2", "e3", "e4", "e5", "e6"].map((id) =>
    tabFixture({ id, title: `Tab ${id}` }),
  );
  emitNativeEvent("itemsChanged", {
    projection_revision: revision(40),
    profile: null,
    spaces: [],
    active_space_id: null,
    nodes: [],
    tabs: all,
    active: "a",
    split_group: null,
  });
  const screen = await render(Shell);
  await expect
    .poll(() => screen.container.querySelector("aside")?.hasAttribute("data-hidden"))
    .toBe(true);
  const tab = screen.container.querySelector<HTMLButtonElement>(
    '[data-zephium-tab-id="b"] .zeus-top-tab-target',
  );
  expect(tab).not.toBeNull();
  tab!.click();
  await expect.poll(() => native.activate.mock.calls.at(-1)).toEqual(["b"]);
  expect(
    screen.container.querySelectorAll(".zeus-top-tabstrip [data-zephium-tab-id]"),
  ).toHaveLength(all.length);
  // Native has not yet sent a new projection; the DOM must not manufacture one.
  expect(tabs.activeId()).toBe("a");
});

test("Settings takes the whole column and returns to the same web tab", async () => {
  await surface.init();
  await tabs.init();
  const tab = tabFixture();
  const items = {
    projection_revision: revision(41),
    profile: null,
    spaces: [],
    active_space_id: null,
    nodes: [],
    tabs: [tab],
    active: tab.id,
    split_group: null,
  };
  emitNativeEvent("itemsChanged", items);
  const screen = await render(Shell);
  emitNativeEvent("uiCommand", "browser.settings");
  expect(screen.container.querySelector('[data-zephium-surface="settings"]')).not.toBeNull();
  expect(screen.container.querySelector(".settings-sidebar-navigation")).not.toBeNull();
  // Settings owns the auxiliary column, but the top tabstrip never disappears.
  expect(screen.container.querySelector(`[data-zephium-tab-id="${tab.id}"]`)).not.toBeNull();
  expect(screen.container.querySelector("aside")!.style.width).not.toBe("56px");
  emitNativeEvent("browserReturn", { ...items, projection_revision: revision(42) });
  expect(screen.container.querySelector('[data-zephium-surface="browse"]')).not.toBeNull();
  const tabRows = () =>
    screen.container.querySelectorAll(`.zeus-top-tabstrip [data-zephium-tab-id="${tab.id}"]`);
  await expect.poll(() => tabRows().length).toBe(1);
  const rows = tabRows();
  expect(rows[0]?.querySelector("[data-zephium-tab-label]")?.textContent).toBe(tab.title);
  expect(screen.container.querySelector<HTMLInputElement>("[data-zephium-address]")?.value).toBe(
    "example.com",
  );
});

test("Work preserves the top tabstrip, and choosing a tab requests ordinary Browse", async () => {
  await surface.init();
  await tabs.init();
  const tab = tabFixture();
  emitNativeEvent("itemsChanged", {
    projection_revision: revision(43),
    profile: { id: "profile", name: "Personal", kind: "default" },
    spaces: [spaceFixture("space", "Home")],
    active_space_id: "space",
    nodes: [],
    tabs: [tab],
    active: tab.id,
    split_group: null,
  });
  const screen = await render(Shell);
  const column = screen.container.querySelector("aside")!;
  // Browse no longer guarantees a mounted/visible shelf: the top owns its
  // commands and the contextual column is intentionally hidden.
  await expect.poll(() => column.hasAttribute("data-hidden")).toBe(true);

  emitNativeEvent("uiCommand", "browser.work");
  await expect.poll(() => column.style.width).toBe("56px");
  await expect
    .poll(() => screen.container.querySelector('[data-zephium-surface="work"]'))
    .not.toBeNull();
  // Work retains a contextual rail, but its main navigation stays above.
  expect(screen.container.querySelector("aside")).toBe(column);
  // Work deliberately retains its contextual tool shelf, unlike Browse.
  expect(screen.container.querySelector(".shelf")).not.toBeNull();
  const rowSelector = `.zeus-top-tabstrip [data-zephium-tab-id="${tab.id}"] .zeus-top-tab-target`;
  await expect.poll(() => screen.container.querySelector(rowSelector)).not.toBeNull();
  const row = screen.container.querySelector<HTMLElement>(rowSelector)!;
  row.click();
  await expect.poll(() => native.activate.mock.calls.at(-1)).toEqual([tab.id]);
  // The command itself is only admission; do not fake a completed return.
  // The native BrowserChromeRestored callback must commit the surface change.
  expect(surface.currentPage()).toBe("work");
});

test("leaving Work or Settings gives back the column the window had", async () => {
  await surface.init();
  await tabs.init();
  const tab = tabFixture();
  const items = {
    projection_revision: revision(44),
    profile: { id: "profile", name: "Personal", kind: "default" as const },
    spaces: [spaceFixture("space", "Home")],
    active_space_id: "space",
    nodes: [],
    tabs: [tab],
    active: tab.id,
    split_group: null,
  };
  emitNativeEvent("itemsChanged", items);
  const screen = await render(Shell);
  const column = screen.container.querySelector("aside")!;
  const expanded = column.style.width;
  const shown = () => ({
    width: column.style.width,
    resize: !!screen.container.querySelector('[aria-label="Resize sidebar"]'),
    toggle: !!screen.container.querySelector('[aria-label="Toggle sidebar"]'),
    modes: !!screen.container.querySelector('[aria-label="Switch between Browse and Work"]'),
  });
  const browse = shown();
  expect(browse.width).toBe(expanded);
  await expect.poll(() => column.hasAttribute("data-hidden")).toBe(true);

  for (let round = 0; round < 2; round++) {
    emitNativeEvent("uiCommand", "browser.work");
    await expect.poll(() => column.style.width).toBe("56px");
    emitNativeEvent("uiCommand", "browser.return");
    await expect.poll(shown).toEqual(browse);
    await expect.poll(() => column.hasAttribute("data-hidden")).toBe(true);
  }

  emitNativeEvent("uiCommand", "browser.settings");
  await expect
    .poll(() => screen.container.querySelector(".settings-sidebar-navigation"))
    .not.toBeNull();
  emitNativeEvent("browserReturn", { ...items, projection_revision: revision(45) });
  await expect.poll(shown).toEqual(browse);
  await expect.poll(() => column.hasAttribute("data-hidden")).toBe(true);
  expect(screen.container.querySelector(".settings-sidebar-navigation")).toBeNull();
});

test("the New Tab YouTube shortcut requests a new tab only with Ctrl or Cmd", async () => {
  await surface.init();
  await tabs.init();
  const tab = tabFixture({ id: "new-tab", url: null });
  emitNativeEvent("itemsChanged", {
    projection_revision: revision(49),
    profile: null,
    spaces: [],
    active_space_id: null,
    nodes: [],
    tabs: [tab],
    active: tab.id,
    split_group: null,
  });
  const screen = await render(Shell);
  const shortcut = screen.getByRole("button", { name: "YouTube", exact: true });
  await shortcut.click();
  await shortcut.click({ modifiers: ["Control"] });
  await shortcut.click({ modifiers: ["Meta"] });
  expect(native.openUrl.mock.calls).toEqual([
    ["https://www.youtube.com/", false],
    ["https://www.youtube.com/", true],
    ["https://www.youtube.com/", true],
  ]);
});

test("the new tab settings button opens General after another section was selected", async () => {
  await surface.init();
  await tabs.init();
  const { handleNativeSection } = await import("$features/settings");
  handleNativeSection("settings.section.newtab");
  const tab = tabFixture({ id: "new-tab", url: null });
  emitNativeEvent("itemsChanged", {
    projection_revision: revision(50),
    profile: null,
    spaces: [],
    active_space_id: null,
    nodes: [],
    tabs: [tab],
    active: tab.id,
    split_group: null,
  });
  const screen = await render(Shell);
  await screen.getByRole("button", { name: "Zeusの外観設定" }).click();
  await expect.poll(() => surface.currentPage()).toBe("settings");
  await expect.element(screen.getByRole("heading", { name: "General", exact: true })).toBeVisible();
});

test("projected title changes keep tab widths and the new-tab button stable", async () => {
  await page.viewport(1200, 640);
  await surface.init();
  await tabs.init();
  const all = ["a", "b"].map((id) => tabFixture({ id, title: "X" }));
  const items = {
    profile: null,
    spaces: [],
    active_space_id: null,
    nodes: [],
    active: "a",
    split_group: null,
  };
  const project = (rev: number, itemsTabs: typeof all) =>
    emitNativeEvent("itemsChanged", {
      ...items,
      projection_revision: revision(rev),
      tabs: itemsTabs.map((tab) => ({ ...tab, projection_revision: revision(rev) })),
    });
  project(61, all);
  const screen = await render(Shell);
  const strip = screen.container.querySelector(".zeus-top-tabstrip")!;
  const add = strip.nextElementSibling!;
  const widths = () => Array.from(strip.children, (tab) => tab.getBoundingClientRect().width);
  await expect.poll(widths).toEqual([182, 182]);
  const checkTitleChange = async (rev: number, entries: typeof all) => {
    const layout = () => [
      strip.getBoundingClientRect().width,
      add.getBoundingClientRect().left,
      ...widths(),
    ];
    const before = layout();
    const title = "ツイート / X — 長いタイトル";
    project(rev, [{ ...entries[0]!, title }, ...entries.slice(1)]);
    await expect
      .poll(() => strip.querySelector("[data-zephium-tab-label]")?.textContent)
      .toBe(title);
    expect(layout()).toEqual(before);
    expect(
      add.getBoundingClientRect().left - strip.lastElementChild!.getBoundingClientRect().right,
    ).toBeCloseTo(4);
  };
  await checkTitleChange(62, all);

  const many = [...all, ...Array.from({ length: 6 }, (_, i) => tabFixture({ id: `extra-${i}` }))];
  project(63, many);
  await expect
    .poll(() => {
      const values = widths();
      return (
        values.length === many.length &&
        new Set(values).size === 1 &&
        values.every((width) => width >= 84 && width < 182)
      );
    })
    .toBe(true);
  await checkTitleChange(64, many);
});
