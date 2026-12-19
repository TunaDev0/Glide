import type { GlideApi } from "../lib/ipc";
import type { Snapshot } from "../lib/types";
import { missingPermissionKeys } from "../lib/types";

export interface ViewProps {
  snapshot: Snapshot;
  actions: GlideApi;
  onOpenSettings: (section?: "permissions") => void;
}
