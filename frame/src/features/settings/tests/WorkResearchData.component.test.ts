import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import WorkResearchData from "../components/WorkResearchData.svelte";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("$shared/ipc/zeus-observe", () => ({ zeusObserveQa: invoke }));

const stats = { supported: true, total_bytes: 13 * 1024 ** 2, max_db_bytes: 15 * 1024 ** 3 };

test("confirms the global clear and refreshes usage once it settles", async () => {
  invoke.mockReset();
  invoke
    .mockResolvedValueOnce(stats)
    .mockResolvedValueOnce({ ok: true })
    .mockResolvedValueOnce({ ...stats, total_bytes: 192 * 1024 });
  const screen = await render(WorkResearchData);
  await expect.element(screen.getByText(/13 MB \/ 上限 15 GB/)).toBeVisible();
  await screen.getByRole("button", { name: "消去..." }).click();
  await expect.element(screen.getByText(/ピン留めしたデータも消去/)).toBeVisible();
  expect(invoke.mock.calls).toEqual([["zeus_research_db_stats"]]);

  await screen.getByRole("button", { name: "すべて消去" }).click();
  await expect.element(screen.getByRole("status")).toHaveTextContent("調査データを消去しました。");
  await expect.element(screen.getByText(/192 KB \/ 上限 15 GB/)).toBeVisible();
  expect(invoke.mock.calls).toEqual([
    ["zeus_research_db_stats"],
    ["zeus_research_db_clear"],
    ["zeus_research_db_stats"],
  ]);
});

test("keeps confirmation open after a clear fails", async () => {
  invoke.mockReset();
  invoke
    .mockResolvedValueOnce(stats)
    .mockRejectedValueOnce(new Error("Busy"))
    .mockResolvedValue(stats);
  const screen = await render(WorkResearchData);
  await screen.getByRole("button", { name: "消去..." }).click();
  await screen.getByRole("button", { name: "すべて消去" }).click();
  await expect
    .element(screen.getByRole("alert"))
    .toHaveTextContent("調査データを消去できませんでした。");
  await expect.element(screen.getByRole("button", { name: "すべて消去" })).toBeEnabled();
});
