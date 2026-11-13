// Zeus-owned *product* UI labels only. Never rewrite Zephium's account,
// hosted AI, plan, billing, server, licensing or upstream attribution names:
// those refer to a real external provider or to the source project.
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { resolve, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const messages = join(root, "frame/messages");
const check = process.argv.includes("--check");

const productOwnedKeys = new Set([
  "panel_time_hint",
  "menu_quit",
  "settings_general_desc",
  "settings_about",
  "settings_default_browser_desc",
  "keymap_reset_all_help",
  "settings_sleeping_tabs_desc",
  "about_logs_help",
  "about_reset_done",
  "pref_general_default_help",
  "pref_downloads_clear_option_1",
  "pref_focus_track_help",
  "pref_about_reset_help",
  "general_default_title",
  "general_default_done_title",
  "general_default_unavailable",
  "language_interface_help",
  "privacy_on_exit",
  "launcher_destinations",
  "onb_label",
  "onb_launcher_browser_try",
  "onb_import_permission",
  "general_login_title",
  "general_login_help",
  "general_login_approval",
  "general_login_failed",
  "tabs_external_help",
  "settings_skills_help",
  "settings_skills_builtin_help",
  "settings_skills_fault_text",
  "settings_skills_fault_full",
  "section_features_description",
  "feature_work_off",
  "feature_confirm_body",
  "native_quit_zephium",
  "native_zephium",
  "native_about_zephium",
  "native_hide_zephium",
  "native_ask_zephium",
  "webext_empty_help",
  "webext_recommended",
  "webext_blocker_note",
  "webext_review_limits",
  "webext_store_install",
  "webext_store_remove",
  "navigation_error_insecure",
  "navigation_error_restart_required_title",
  "navigation_error_restart_required",
  "navigation_error_restart",
  "navigation_error_restart_failed",
  "navigation_error_certificate_unsafe",
  "navigation_blocked_title",
  "download_error_permission",
  "page_permission_unverified_store",
  "page_permission_apply_failed",
  "page_permission_still_applying",
  "page_permission_unverified",
  "assist_styles_site_empty",
  "assist_reply_label",
  "assist_paused_help",
  "assist_style_failed",
  "assist_fault_unreadable",
  "assist_fault_page_changed",
  "assist_fault_busy",
  "assist_refusal_off",
  "assist_refusal_off_help",
  "assist_refusal_private_help",
  "assist_refusal_sensitive",
  "assist_refusal_not_page_help",
  "assist_unavailable",
  "assist_styles_help",
  "work_intervention_unsupported_interaction",
  "work_line_interrupted",
  "work_line_unknown",
  "work_local_approval_boundary",
  "ai_switch_off",
  "ai_switch_confirm_body",
]);

let changedFiles = 0;
let rewrittenLabels = 0;
for (const filename of readdirSync(messages).filter((name) => name.endsWith(".json"))) {
  const path = join(messages, filename);
  const original = readFileSync(path, "utf8");
  const edited = original.replace(
    /^(\s*"([^"]+)"\s*:\s*")((?:\\.|[^"\\])*)(".*)$/gm,
    (line, start, key, value, end) => {
      if (!productOwnedKeys.has(key) || !value.includes("Zephium")) return line;
      rewrittenLabels++;
      return start + value.replaceAll("Zephium", "Zeus") + end;
    },
  );
  // Be strict about malformed translations and about accidentally touching
  // real account/provider identifiers instead of only display labels.
  const parsed = JSON.parse(edited);
  const prior = JSON.parse(original);
  for (const key of Object.keys(prior)) {
    if (!productOwnedKeys.has(key) && parsed[key] !== prior[key]) {
      throw new Error(`Unexpected non-product label modification: ${filename} ${key}`);
    }
  }
  if (edited !== original) {
    changedFiles++;
    if (!check) writeFileSync(path, edited, "utf8");
  }
}
console.log(`${check ? "Unapplied" : "Updated"} Zeus product labels: ${rewrittenLabels} across ${changedFiles} locales`);
if (check && changedFiles > 0) process.exitCode = 1;
