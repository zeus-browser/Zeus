import "$styles/global.css";
import { beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import ZeusObserveReadiness from "../ZeusObserveReadiness.svelte";

const native = vi.hoisted(() => ({
  invoke: vi.fn(async (command: string): Promise<unknown> => {
    if (command === "zeus_observe_qa_supported") return true;
    if (command === "zeus_observe_qa_arm") return "armed_no_collection";
    if (command === "zeus_observe_qa_snapshot") {
      return {
        status: "partial",
        dom: { nodes: 92, max_reported: 1024 },
        console: { status: "sample_window", warnings: 0, errors: 0 },
        network: { status: "sample_window", requests: 4, failed_or_cancelled: 0 },
        sample_window_ms: 1800,
        disclosed_to_model: false,
      };
    }
    if (command === "zeus_observe_qa_stop") return true;
    throw new Error(`Unexpected QA command: ${command}`);
  }),
}));

vi.mock("$shared/ipc/zeus-observe", () => ({ zeusObserveQa: native.invoke }));

beforeEach(() => {
  native.invoke.mockReset();
  native.invoke.mockImplementation(async (command: string): Promise<unknown> => {
    if (command === "zeus_observe_qa_supported") return true;
    if (command === "zeus_observe_qa_arm") return "armed_no_collection";
    if (command === "zeus_observe_qa_snapshot") {
      return {
        status: "partial",
        dom: { nodes: 92, max_reported: 1024 },
        console: { status: "sample_window", warnings: 0, errors: 0 },
        network: { status: "sample_window", requests: 4, failed_or_cancelled: 0 },
        sample_window_ms: 1800,
        disclosed_to_model: false,
      };
    }
    if (command === "zeus_observe_qa_stop") return true;
    throw new Error(`Unexpected QA command: ${command}`);
  });
});

test("one plain-language action gets native consent, sample and automatic revocation", async () => {
  await page.viewport(1024, 768);
  const screen = await render(ZeusObserveReadiness);
  await expect.element(screen.getByRole("button", { name: "このページを診断" })).toBeVisible();
  expect(screen.container.querySelectorAll("button")).toHaveLength(1);
  expect(screen.container.textContent).not.toContain("30秒の権限");
  expect(screen.container.textContent).not.toContain("対象タブを確認");

  await screen.getByRole("button", { name: "このページを診断" }).click();
  await expect.element(screen.getByText("ページの確認が終わりました")).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "詳細を見る" })).toBeVisible();
  expect(native.invoke.mock.calls.map(([name]) => name)).toEqual([
    "zeus_observe_qa_supported",
    "zeus_observe_qa_arm",
    "zeus_observe_qa_snapshot",
    "zeus_observe_qa_stop",
  ]);
  expect(screen.container.textContent).not.toContain("DOMノード数");
  await screen.getByRole("button", { name: "詳細を見る" }).click();
  await expect.element(screen.getByText("92ノード")).toBeVisible();
  await expect.element(screen.getByText("4件")).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "詳細を閉じる" })).toBeVisible();
});

test("declining OS permission never samples the page", async () => {
  native.invoke.mockImplementation(async (command: string) => {
    if (command === "zeus_observe_qa_supported") return true;
    if (command === "zeus_observe_qa_arm") return "cancelled";
    throw new Error(`Unexpected command after permission refusal: ${command}`);
  });
  const screen = await render(ZeusObserveReadiness);
  await screen.getByRole("button", { name: "このページを診断" }).click();
  await expect
    .element(screen.getByText("ページ診断をキャンセルしました。", { exact: false }))
    .toBeVisible();
  expect(native.invoke.mock.calls.map(([name]) => name)).toEqual([
    "zeus_observe_qa_supported",
    "zeus_observe_qa_arm",
  ]);
});

test("no selected regular website explains recovery without exposing QA technical steps", async () => {
  native.invoke.mockImplementation(async (command: string) => {
    if (command === "zeus_observe_qa_supported") return true;
    if (command === "zeus_observe_qa_arm") return "no_eligible_tab";
    throw new Error(`Unexpected command: ${command}`);
  });
  const screen = await render(ZeusObserveReadiness);
  await screen.getByRole("button", { name: "このページを診断" }).click();
  await expect
    .element(screen.getByText("診断できるページがありません。", { exact: false }))
    .toBeVisible();
  expect(screen.container.textContent).not.toContain("preflight");
  expect(screen.container.textContent).not.toContain("lease");
});

test("cancelling an in-flight sample never stops a newer diagnostic when the old reply arrives", async () => {
  let finishFirstSample: (value: unknown) => void = () => {};
  const stalledSample = new Promise<unknown>((resolve) => {
    finishFirstSample = resolve;
  });
  let sampleCalls = 0;
  native.invoke.mockImplementation(async (command: string): Promise<unknown> => {
    if (command === "zeus_observe_qa_supported") return true;
    if (command === "zeus_observe_qa_arm") return "armed_no_collection";
    if (command === "zeus_observe_qa_snapshot") {
      if (++sampleCalls === 1) return stalledSample;
      return {
        status: "partial",
        dom: { nodes: 19, max_reported: 1024 },
        console: { status: "sample_window", warnings: 0, errors: 0 },
        network: { status: "sample_window", requests: 0, failed_or_cancelled: 0 },
        sample_window_ms: 1800,
        disclosed_to_model: false,
      };
    }
    if (command === "zeus_observe_qa_stop") return true;
    throw new Error(`Unexpected QA command: ${command}`);
  });
  const screen = await render(ZeusObserveReadiness);
  await screen.getByRole("button", { name: "このページを診断" }).click();
  await expect.element(screen.getByRole("button", { name: "キャンセル" })).toBeVisible();
  await screen.getByRole("button", { name: "キャンセル" }).click();
  await expect
    .element(screen.getByText("ページ診断をキャンセルしました。", { exact: false }))
    .toBeVisible();
  expect(screen.container.textContent).not.toContain("診断結果");
  await screen.getByRole("button", { name: "このページを診断" }).click();
  await expect.element(screen.getByText("ページの確認が終わりました")).toBeVisible();
  finishFirstSample({ status: "partial", disclosed_to_model: false });
  await new Promise((resolve) => setTimeout(resolve, 25));
  expect(native.invoke.mock.calls.filter(([name]) => name === "zeus_observe_qa_stop")).toHaveLength(
    2,
  );
  await expect.element(screen.getByText("ページの確認が終わりました")).toBeVisible();
});

test("a late consent result after Cancel must not revoke a replacement diagnostic", async () => {
  let finishFirstArm: (value: string) => void = () => {};
  const stalledArm = new Promise<string>((resolve) => {
    finishFirstArm = resolve;
  });
  let armCalls = 0;
  native.invoke.mockImplementation(async (command: string): Promise<unknown> => {
    if (command === "zeus_observe_qa_supported") return true;
    if (command === "zeus_observe_qa_arm")
      return ++armCalls === 1 ? stalledArm : "armed_no_collection";
    if (command === "zeus_observe_qa_snapshot")
      return {
        status: "partial",
        dom: { nodes: 19, max_reported: 1024 },
        console: { status: "sample_window", warnings: 0, errors: 0 },
        network: { status: "sample_window", requests: 0, failed_or_cancelled: 0 },
        sample_window_ms: 1800,
        disclosed_to_model: false,
      };
    if (command === "zeus_observe_qa_stop") return true;
    throw new Error(`Unexpected QA command: ${command}`);
  });
  const screen = await render(ZeusObserveReadiness);
  await screen.getByRole("button", { name: "このページを診断" }).click();
  await expect.element(screen.getByRole("button", { name: "キャンセル" })).toBeVisible();
  await screen.getByRole("button", { name: "キャンセル" }).click();
  await expect
    .element(screen.getByText("ページ診断をキャンセルしました。", { exact: false }))
    .toBeVisible();
  await screen.getByRole("button", { name: "このページを診断" }).click();
  await expect.element(screen.getByText("ページの確認が終わりました")).toBeVisible();
  finishFirstArm("armed_no_collection");
  await new Promise((resolve) => setTimeout(resolve, 25));
  expect(native.invoke.mock.calls.filter(([name]) => name === "zeus_observe_qa_stop")).toHaveLength(
    2,
  );
});
