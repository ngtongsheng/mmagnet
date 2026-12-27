// The gallery section of every part, under the name `design/` exports it with. A test fails for a part left out.

import type { ComponentType } from "react";
import { DropAreaStates, FileListStates, PanelStates, StatusLineStates } from "./boxes.tsx";
import { FilterCardStates } from "./controls.tsx";
import { PickRowStates, ReviewRowStates, TickRowStates } from "./fields.tsx";
import { CheckpointStates, JobRowStates, SpeedCurveStates, StateIconStates, TransferRowStates } from "./jobs.tsx";

export const PARTS = {
  StateIcon: StateIconStates,
  FilterCard: FilterCardStates,
  JobRow: JobRowStates,
  SpeedCurve: SpeedCurveStates,
  Checkpoint: CheckpointStates,
  FileList: FileListStates,
  StatusLine: StatusLineStates,
  DropArea: DropAreaStates,
  PickRow: PickRowStates,
  TickRow: TickRowStates,
  ReviewRow: ReviewRowStates,
  Panel: PanelStates,
  TransferRow: TransferRowStates,
} satisfies Record<string, ComponentType>;
