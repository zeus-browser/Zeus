import { invoke } from "@tauri-apps/api/core";

/** QA-only diagnostic command names. This transport wrapper does not issue
 * consent or widen native Tauri caller policy; Rust is the authority. */
type ZeusObserveQaCommand =
  | "zeus_observe_qa_supported"
  | "zeus_observe_qa_prepare"
  | "zeus_observe_qa_arm"
  | "zeus_observe_qa_status"
  | "zeus_observe_qa_snapshot"
  | "zeus_observe_qa_stop"
  | "zeus_research_db_stats"
  | "zeus_research_db_clear";

export const zeusObserveQa = <T>(command: ZeusObserveQaCommand): Promise<T> => invoke<T>(command);
