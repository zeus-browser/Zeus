import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");

test("QA arm asks a native OS confirmation between trusted before/after document checks", () => {
  const desktop = read("desktop/src/lib.rs");
  const start = desktop.indexOf("async fn zeus_observe_qa_arm(");
  const end = desktop.indexOf("async fn zeus_observe_qa_status(", start);
  assert.ok(start > 0 && end > start);
  const arm = desktop.slice(start, end);
  const before = arm.indexOf("work.developer_observe_preflight(&shell).await");
  const dialog = arm.indexOf(".show(move |confirmed|");
  const after = arm.indexOf("work.developer_observe_arm(&shell, &consent, before).await");
  assert.ok(before > 0 && dialog > before && after > dialog, "the native dialog must be between two trusted document checks");
  assert.match(arm, /work\.developer_observe\.begin_native_consent\(\)/);
  assert.match(arm, /MessageDialogButtons::OkCancelCustom/);
  assert.match(arm, /tokio::time::timeout\(std::time::Duration::from_secs\(120\), receive\)/);
  assert.match(arm, /if !confirmed\s*\|\| !consent\.current\(\)/);
  assert.match(arm, /caller\.set_focus\(\)/);
  assert.match(arm, /Ok\("cancelled"\.into\(\)\)/);
  assert.doesNotMatch(arm, /\.eval\(|Runtime\.callFunctionOn|\.cookies\(|console\.log|fetch\(/);
});

test("native consent and status are revision-bound: old replies cannot revoke or restart a newer lease", () => {
  const owner = read("desktop/src/zeus_work_observe.rs");
  const work = read("desktop/src/work_product.rs");
  assert.match(owner, /pub\(crate\) fn begin_native_consent\(&self\)/);
  assert.match(owner, /struct NativeConsentGuard/);
  assert.match(owner, /state\.consent_dialog_pending = false;/);
  assert.match(owner, /if guard\.revision != consent\.revision/);
  assert.match(owner, /if candidate != pre_dialog_document/);
  assert.match(owner, /if lease\.receipt != expected\.receipt/);
  assert.match(owner, /fn stale_status_failure_cannot_revoke_new_lease_after_stop_and_restart/);
  assert.match(owner, /fn native_dialog_consent_is_single_use_and_stop_invalidates_late_confirmation/);
  assert.match(owner, /fn dialog_native_focus_loss_is_not_a_stop_but_real_active_lease_focus_loss_is/);
  assert.match(owner, /fn stopped_native_dialog_does_not_clear_newer_consent_gate/);
  assert.match(work, /\.arm_selected\(\s*shell,\s*&self\.native_observe_engine,\s*consent,\s*pre_dialog_document,?\s*\)/);
  const blurred = read("desktop/src/lib.rs").slice(read("desktop/src/lib.rs").indexOf("tauri::WindowEvent::Focused(false) => {"));
  assert.ok(blurred.indexOf("stop_on_window_focus_loss()") >= 0);
  assert.ok(blurred.indexOf("stop_on_window_focus_loss()") < blurred.indexOf("Command::SetWindowFocused(false)"));
});

test("native consent is QA-only, reveals no document and is not collector/provider admission", () => {
  const desktop = read("desktop/src/lib.rs");
  const arm = desktop.slice(desktop.indexOf("async fn zeus_observe_qa_arm("), desktop.indexOf("async fn zeus_observe_qa_status("));
  assert.match(arm, /feature = "zeus-native-qa"/);
  assert.match(arm, /cfg\(not\(all\(target_os = "windows", feature = "zeus-native-qa"\)\)\)/);
  assert.match(arm, /Ok\("unavailable"\.into\(\)\)/);
  const product = JSON.parse(read("zeus/product.json"));
  assert.equal(product.developerAgentGoal.status, "windows-qa-selected-tab-numeric-diagnostics-not-product-accepted");
  assert.equal(product.developerAgentGoal.nativeConsentStatus, "qa-numeric-only-ask-or-always-with-native-document-recheck");
  assert.equal(product.releaseEnabled, false);
});

test("native 30-second timer revokes its exact receipt independently of UI status polling", () => {
  const desktop = read("desktop/src/lib.rs");
  const owner = read("desktop/src/zeus_work_observe.rs");
  const work = read("desktop/src/work_product.rs");
  const arm = desktop.slice(desktop.indexOf("async fn zeus_observe_qa_arm("), desktop.indexOf("async fn zeus_observe_qa_status("));
  assert.match(arm, /if let Some\(expiry\) = work\.developer_observe_arm\(&shell, &consent, before\)\.await/);
  assert.match(arm, /tokio::spawn\(async move/);
  assert.match(arm, /sleep_until\(tokio::time::Instant::from_std\(expiry\.deadline\(\)\)\)/);
  assert.match(arm, /\.expire_if_matching\(expiry, std::time::Instant::now\(\)\)/);
  assert.match(owner, /pub\(crate\) struct LocalLeaseExpiry/);
  assert.match(owner, /receipt: ObserveReceipt/);
  assert.match(owner, /pub\(crate\) fn expire_if_matching\(&self, ticket: LocalLeaseExpiry, now: Instant\) -> bool/);
  assert.match(owner, /lease\.receipt == ticket\.receipt\s*&& lease\.expires_at == ticket\.deadline\s*&& now >= ticket\.deadline/);
  for (const name of [
    "native_expiry_timer_revokes_without_any_ui_status_polling",
    "expired_old_timer_cannot_revoke_a_new_grant_with_identical_deadline",
    "cancelled_expiry_worker_cannot_reopen_a_stopped_lease",
  ]) assert.ok(owner.includes(name), `missing timed lease regression: ${name}`);
  assert.match(work, /Option<super::zeus_work_observe::LocalLeaseExpiry>/);
  assert.doesNotMatch(arm, /\.eval\(|Runtime\.callFunctionOn|\.cookies\(|console\.log|fetch\(/);
});
